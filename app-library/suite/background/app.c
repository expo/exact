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
static void w_bool(wbuf *w, bool v) { w_u8(w, EXACT_BOOL); w_u8(w, v ? 1 : 0); }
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

static const uint8_t BG_DONE[] = "bg-done";

typedef struct {
    uint8_t *out;
    exact_view view;
    double next_req;
    double call_id;
    double req_id;
    int step; /* 1=avail, 2=register, 3=read, 4=unregister, 5=bg_write */
    char lifetime[32];
    size_t lifetime_len;
} state_t;

static void *app_open(const exact_host *host) { (void)host; return calloc(1, sizeof(state_t)); }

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
            double id = 0; const char *src = NULL; uint32_t slen = 0, argc = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc)) { free(w.buf); return 1; }
            for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
            if (!r_skip(&r)) { free(w.buf); return 1; }
            st->call_id = id;
            st->req_id = ++st->next_req;
            if (slen == 12 && memcmp(src, "scheduleWork", 12) == 0) {
                st->step = 1;
                w_list(&w, 6); w_num(&w, EXACT_BG); w_num(&w, id); w_num(&w, st->req_id);
                w_num(&w, EXACT_BG_AVAILABILITY); w_cstr(&w, ""); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (slen == 8 && memcmp(src, "readWork", 8) == 0) {
                st->step = 3;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->req_id);
                w_num(&w, EXACT_FILE_PRIVATE_READ); w_cstr(&w, "bg-status.txt"); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (slen == 10 && memcmp(src, "cancelWork", 10) == 0) {
                st->step = 4;
                w_list(&w, 6); w_num(&w, EXACT_BG); w_num(&w, id); w_num(&w, st->req_id);
                w_num(&w, EXACT_BG_UNREGISTER); w_cstr(&w, "sync"); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (slen == 6 && memcmp(src, "bgTick", 6) == 0) {
                st->step = 5;
                st->view.handle = 0; st->view.bytes.data = BG_DONE; st->view.bytes.length = 7; has_view = true;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->req_id);
                w_num(&w, EXACT_FILE_PRIVATE_WRITE); w_cstr(&w, "bg-status.txt"); w_u8(&w, EXACT_SOME); w_num(&w, 0); w_u8(&w, EXACT_UNIT);
                emitted++;
            }
        } else if ((int)kind == EXACT_BG_RESULT && fields == 6) {
            double req = 0; bool ok = false;
            if (!r_num(&r, &req) || !r_bool(&r, &ok)) { free(w.buf); return 1; }
            if (req == st->req_id && st->call_id && ok && st->step == 1) {
                uint32_t n = 0; const char *lt = NULL; uint32_t ltlen = 0;
                if (!r_list(&r, &n) || n != 2 || !r_str(&r, &lt, &ltlen) || !r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                st->lifetime_len = ltlen < sizeof(st->lifetime) ? ltlen : sizeof(st->lifetime) - 1;
                memcpy(st->lifetime, lt, st->lifetime_len);
                st->step = 2;
                st->req_id = ++st->next_req;
                w_list(&w, 6); w_num(&w, EXACT_BG); w_num(&w, st->call_id); w_num(&w, st->req_id);
                w_num(&w, EXACT_BG_REGISTER); w_cstr(&w, "sync");
                w_list(&w, 5); w_cstr(&w, "refresh"); w_cstr(&w, "bgTick"); w_u8(&w, EXACT_SOME); w_num(&w, 5000); w_bool(&w, true); w_bool(&w, false);
                emitted++;
            } else {
                if (!r_skip(&r)) { free(w.buf); return 1; }
                const char *code = NULL, *msg = NULL; uint32_t clen = 0, mlen = 0;
                if (!r_str(&r, &code, &clen) || !r_str(&r, &msg, &mlen)) { free(w.buf); return 1; }
                if (req == st->req_id && st->call_id) {
                    if (!ok) {
                        w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->call_id); w_str(&w, code, clen); w_str(&w, msg, mlen);
                    } else if (st->step == 2) {
                        char out[64]; memcpy(out, "scheduled:", 10); memcpy(out + 10, st->lifetime, st->lifetime_len);
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_str(&w, out, (uint32_t)(10 + st->lifetime_len));
                    } else {
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "cancelled");
                    }
                    emitted++; st->call_id = 0;
                }
            }
        } else if ((int)kind == EXACT_FILE_RESULT && fields == 7) {
            double req = 0; bool ok = false;
            if (!r_num(&r, &req) || !r_bool(&r, &ok)) { free(w.buf); return 1; }
            bool has_data = false; double place = 0;
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_data = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            size_t meta_pos = r.at;
            if (!r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
            if (req == st->req_id && st->call_id) {
                if (st->step == 3) {
                    bool found = ok && (meta_pos + 1 < r.len && r.p[meta_pos] == EXACT_BOOL && r.p[meta_pos + 1] != 0);
                    if (found && has_data) {
                        size_t idx = (size_t)place;
                        size_t blen = events->views[idx].bytes.length;
                        uint8_t *buf = blen ? (uint8_t *)malloc(blen) : NULL;
                        if (blen && !exact_view_read(&events->views[idx], 0, blen, buf)) { free(buf); free(w.buf); return 1; }
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_str(&w, buf ? (const char *)buf : "", (uint32_t)blen);
                        free(buf);
                    } else {
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "pending");
                    }
                    emitted++; st->call_id = 0;
                } else if (st->step == 5) {
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->call_id); w_cstr(&w, "done");
                    emitted++; st->call_id = 0;
                }
            }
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
static void app_close(void *raw) { app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "scheduleWork", "readWork", "cancelWork", "bgTick");
