#include "exact_app.h"

typedef struct { uint8_t *buf; size_t len, cap; } wbuf;
static void w_grow(wbuf *w, size_t n) {
    if (w->len + n <= w->cap) return;
    size_t c = w->cap ? w->cap : 64;
    while (c < w->len + n) c *= 2;
    w->buf = (uint8_t *)realloc(w->buf, c);
    if (!w->buf) abort();
    w->cap = c;
}
static void w_u8(wbuf *w, uint8_t v) { w_grow(w, 1); w->buf[w->len++] = v; }
static void w_u32(wbuf *w, uint32_t v) { w_grow(w, 4); memcpy(w->buf + w->len, &v, 4); w->len += 4; }
static void w_f64(wbuf *w, double v) { w_grow(w, 8); memcpy(w->buf + w->len, &v, 8); w->len += 8; }
static void w_list(wbuf *w, uint32_t n) { w_u8(w, EXACT_LIST); w_u32(w, n); }
static void w_num(wbuf *w, double v) { w_u8(w, EXACT_NUMBER); w_f64(w, v); }
static void w_str(wbuf *w, const char *s, uint32_t n) {
    w_u8(w, EXACT_TEXT); w_u32(w, n); w_grow(w, n); if (n) memcpy(w->buf + w->len, s, n); w->len += n;
}
static void w_cstr(wbuf *w, const char *s) { w_str(w, s, (uint32_t)strlen(s)); }

typedef struct { const uint8_t *p; size_t at, len; } rbuf;
static bool r_u32(rbuf *r, uint32_t *v) { if (r->at + 4 > r->len) return false; memcpy(v, r->p + r->at, 4); r->at += 4; return true; }
static bool r_f64(rbuf *r, double *v) { if (r->at + 8 > r->len) return false; memcpy(v, r->p + r->at, 8); r->at += 8; return true; }
static bool r_tag(rbuf *r, uint8_t t) { if (r->at >= r->len || r->p[r->at] != t) return false; r->at++; return true; }
static bool r_list(rbuf *r, uint32_t *n) { return r_tag(r, EXACT_LIST) && r_u32(r, n); }
static bool r_num(rbuf *r, double *v) { return r_tag(r, EXACT_NUMBER) && r_f64(r, v); }
static bool r_bool(rbuf *r, bool *v) { if (!r_tag(r, EXACT_BOOL) || r->at >= r->len) return false; *v = r->p[r->at++] != 0; return true; }
static bool r_str(rbuf *r, const char **s, uint32_t *n) {
    if (!r_tag(r, EXACT_TEXT) || !r_u32(r, n) || r->at + *n > r->len) return false;
    *s = (const char *)(r->p + r->at); r->at += *n; return true;
}
static bool r_skip(rbuf *r) {
    if (r->at >= r->len) return false;
    uint8_t t = r->p[r->at++];
    uint32_t n = 0;
    if (t == EXACT_NUMBER) { if (r->at + 8 > r->len) return false; r->at += 8; return true; }
    if (t == EXACT_BOOL) { if (r->at + 1 > r->len) return false; r->at += 1; return true; }
    if (t == EXACT_TEXT) { if (!r_u32(r, &n) || r->at + n > r->len) return false; r->at += n; return true; }
    if (t == EXACT_UNIT || t == EXACT_NONE) return true;
    if (t == EXACT_SOME) return r_skip(r);
    if (t == EXACT_LIST || t == EXACT_RECORD) { if (!r_u32(r, &n)) return false; for (uint32_t i = 0; i < n; i++) if (!r_skip(r)) return false; return true; }
    return false;
}
static size_t fmt_u64(uint64_t u, char *buf) {
    char tmp[24]; size_t k = 0, out = 0;
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

/* States for sequential steps in one call:
 * 1=read, 2=big_write, 3=big_read, 4=denied, 5=save, 6=delete,
 * 10=key_make1, 11=key_make2, 12=key_sign, 13=key_agree1, 14=key_agree2, 15=key_del, 16=key_pub_gone */
typedef struct {
    uint8_t *out;
    uint8_t *view_buf;
    exact_view view;
    double next_req;
    double call_id;
    double req_id;
    int step;
    uint8_t pub1[65], pub2[65], shared1[32];
    size_t pub1_len, pub2_len, shared1_len;
} state_t;

static void *app_open(const exact_host *host) { (void)host; return calloc(1, sizeof(state_t)); }

static void emit_secret(wbuf *w, state_t *st, int action, const char *key, const uint8_t *data, size_t dlen, bool *has_view) {
    st->req_id = ++st->next_req;
    w_list(w, 7);
    w_num(w, EXACT_SECRET);
    w_num(w, st->call_id);
    w_num(w, st->req_id);
    w_num(w, action);
    w_cstr(w, key);
    if (data) {
        free(st->view_buf);
        st->view_buf = (uint8_t *)malloc(dlen ? dlen : 1);
        if (dlen) memcpy(st->view_buf, data, dlen);
        st->view.handle = 0;
        st->view.bytes.data = st->view_buf;
        st->view.bytes.length = dlen;
        *has_view = true;
        w_u8(w, EXACT_SOME); w_num(w, 0);
    } else {
        w_u8(w, EXACT_NONE);
    }
    w_list(w, 0);
}

static int32_t app_turn(void *raw, const exact_batch *events, exact_batch *work) {
    state_t *st = (state_t *)raw;
    rbuf r = { events->records.data, 0, events->records.length };
    uint32_t count = 0;
    if (!r_list(&r, &count)) return 0;
    wbuf w = {0};
    w_list(&w, 0);
    uint32_t emitted = 0;
    bool has_view = false;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 0; double kind = 0;
        if (!r_list(&r, &fields) || fields < 1 || !r_num(&r, &kind)) { free(w.buf); return 1; }
        if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL, *arg = NULL; uint32_t slen = 0, argc = 0, alen = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc) || argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
            st->call_id = id;
            if (alen == 4 && memcmp(arg, "read", 4) == 0) {
                st->step = 1; emit_secret(&w, st, EXACT_SECRET_READ, "token", NULL, 0, &has_view); emitted++;
            } else if (alen == 3 && memcmp(arg, "big", 3) == 0) {
                st->step = 2;
                size_t blen = 72 * 1024;
                uint8_t *big = (uint8_t *)malloc(blen); memset(big, 'K', blen);
                emit_secret(&w, st, EXACT_SECRET_WRITE, "token", big, blen, &has_view);
                free(big); emitted++;
            } else if (alen == 6 && memcmp(arg, "denied", 6) == 0) {
                st->step = 4; emit_secret(&w, st, EXACT_SECRET_READ, "ungranted", NULL, 0, &has_view); emitted++;
            } else if (alen == 4 && memcmp(arg, "save", 4) == 0) {
                st->step = 5; emit_secret(&w, st, EXACT_SECRET_WRITE, "token", (const uint8_t *)"after-reload", 12, &has_view); emitted++;
            } else if (alen == 6 && memcmp(arg, "delete", 6) == 0) {
                st->step = 6; emit_secret(&w, st, EXACT_SECRET_DELETE, "token", NULL, 0, &has_view); emitted++;
            } else if (alen == 4 && memcmp(arg, "keys", 4) == 0) {
                st->step = 10; emit_secret(&w, st, EXACT_SECRET_KEY_MAKE, "hw_key", NULL, 0, &has_view); emitted++;
            }
        } else if ((int)kind == EXACT_SECRET_RESULT && fields == 7) {
            double req = 0; bool ok = false;
            if (!r_num(&r, &req) || !r_bool(&r, &ok)) { free(w.buf); return 1; }
            bool has_data = false; double place = 0;
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_data = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            size_t meta_pos = r.at;
            if (!r_skip(&r)) { free(w.buf); return 1; }
            const char *code = NULL, *msg = NULL; uint32_t clen = 0, mlen = 0;
            if (!r_str(&r, &code, &clen) || !r_str(&r, &msg, &mlen)) { free(w.buf); return 1; }
            if (req != st->req_id || !st->call_id) continue;

            if (st->step == 4) {
                bool denied = !ok && clen == 8 && memcmp(code, "E_DENIED", 8) == 0;
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, denied ? "denied" : "unexpected");
                emitted++; st->call_id = 0; continue;
            }
            if (!ok) {
                w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->call_id); w_str(&w, code, clen); w_str(&w, msg, mlen);
                emitted++; st->call_id = 0; continue;
            }
            size_t dlen = has_data ? events->views[(size_t)place].bytes.length : 0;
            uint8_t *dbuf = dlen ? (uint8_t *)malloc(dlen) : NULL;
            if (dlen && !exact_view_read(&events->views[(size_t)place], 0, dlen, dbuf)) { free(dbuf); free(w.buf); return 1; }

            if (st->step == 1) {
                bool found = (meta_pos + 1 < r.len && r.p[meta_pos] == EXACT_BOOL && r.p[meta_pos + 1] != 0);
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id);
                if (found) w_str(&w, dbuf ? (const char *)dbuf : "", (uint32_t)dlen);
                else w_cstr(&w, "missing");
                emitted++; st->call_id = 0;
            } else if (st->step == 2) {
                st->step = 3; emit_secret(&w, st, EXACT_SECRET_READ, "token", NULL, 0, &has_view); emitted++;
            } else if (st->step == 3) {
                char out[40]; memcpy(out, "big:", 4); size_t n = fmt_u64(dlen, out + 4);
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_str(&w, out, (uint32_t)(4 + n));
                emitted++; st->call_id = 0;
            } else if (st->step == 5) {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "saved");
                emitted++; st->call_id = 0;
            } else if (st->step == 6) {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "deleted");
                emitted++; st->call_id = 0;
            } else if (st->step == 10) {
                st->pub1_len = dlen <= 65 ? dlen : 0; if (st->pub1_len) memcpy(st->pub1, dbuf, st->pub1_len);
                st->step = 11; emit_secret(&w, st, EXACT_SECRET_KEY_MAKE, "hw_peer", NULL, 0, &has_view); emitted++;
            } else if (st->step == 11) {
                st->pub2_len = dlen <= 65 ? dlen : 0; if (st->pub2_len) memcpy(st->pub2, dbuf, st->pub2_len);
                st->step = 12; emit_secret(&w, st, EXACT_SECRET_KEY_SIGN, "hw_key", (const uint8_t *)"challenge", 9, &has_view); emitted++;
            } else if (st->step == 12) {
                st->step = 13; emit_secret(&w, st, EXACT_SECRET_KEY_AGREE, "hw_key", st->pub2, st->pub2_len, &has_view); emitted++;
            } else if (st->step == 13) {
                st->shared1_len = dlen <= 32 ? dlen : 0; if (st->shared1_len) memcpy(st->shared1, dbuf, st->shared1_len);
                st->step = 14; emit_secret(&w, st, EXACT_SECRET_KEY_AGREE, "hw_peer", st->pub1, st->pub1_len, &has_view); emitted++;
            } else if (st->step == 14) {
                bool match = st->pub1_len == 65 && st->shared1_len == 32 && dlen == 32 && memcmp(st->shared1, dbuf, 32) == 0;
                st->step = match ? 15 : 99;
                emit_secret(&w, st, EXACT_SECRET_KEY_DELETE, "hw_key", NULL, 0, &has_view); emitted++;
            } else if (st->step == 15) {
                st->step = 16; emit_secret(&w, st, EXACT_SECRET_KEY_PUBLIC, "hw_key", NULL, 0, &has_view); emitted++;
            } else if (st->step == 16) {
                bool gone = r.p[meta_pos] == EXACT_NONE;
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, gone ? "keys-ok" : "keys-bad");
                emitted++; st->call_id = 0;
            } else {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "keys-bad");
                emitted++; st->call_id = 0;
            }
            free(dbuf);
        } else {
            for (uint32_t f = 1; f < fields; f++) if (!r_skip(&r)) { free(w.buf); return 1; }
        }
    }
    if (emitted) {
        memcpy(w.buf + 1, &emitted, 4);
        st->out = w.buf;
        work->records.data = w.buf;
        work->records.length = w.len;
        if (has_view) { work->views = &st->view; work->view_count = 1; }
    } else {
        free(w.buf);
    }
    return 0;
}

static void app_release(void *raw) { state_t *st = (state_t *)raw; free(st->out); st->out = NULL; }
static void app_close(void *raw) { state_t *st = (state_t *)raw; free(st->view_buf); app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "secretOp");
