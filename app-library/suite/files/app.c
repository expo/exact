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

static const uint8_t PAYLOAD[] = "from-files";

typedef struct { uint8_t *out; exact_view view; double next_req; double wait_call; double wait_req; int wait_op; } state_t;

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
            double id = 0; const char *src = NULL, *arg = NULL; uint32_t slen = 0, argc = 0, alen = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc) || argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
            st->wait_call = id; st->wait_req = ++st->next_req;
            if (alen == 5 && memcmp(arg, "write", 5) == 0) {
                st->wait_op = 1;
                st->view.handle = 0; st->view.bytes.data = PAYLOAD; st->view.bytes.length = 10; has_view = true;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_WRITE); w_cstr(&w, "notes/hello.txt"); w_u8(&w, EXACT_SOME); w_num(&w, 0); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (alen == 4 && memcmp(arg, "read", 4) == 0) {
                st->wait_op = 2;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_READ); w_cstr(&w, "notes/hello.txt"); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (alen == 4 && memcmp(arg, "list", 4) == 0) {
                st->wait_op = 3;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_LIST); w_cstr(&w, "notes"); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else {
                st->wait_op = 4;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_REMOVE); w_cstr(&w, "notes/hello.txt"); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_UNIT);
                emitted++;
            }
        } else if ((int)kind == EXACT_FILE_RESULT && fields == 7) {
            double req = 0; bool ok = false;
            if (!r_num(&r, &req) || !r_bool(&r, &ok)) { free(w.buf); return 1; }
            bool has_data = false; double place = 0;
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_data = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            if (!ok) {
                if (!r_skip(&r)) { free(w.buf); return 1; }
                const char *code = NULL, *msg = NULL; uint32_t clen = 0, mlen = 0;
                if (!r_str(&r, &code, &clen) || !r_str(&r, &msg, &mlen)) { free(w.buf); return 1; }
                if (req == st->wait_req && st->wait_call) {
                    w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_str(&w, code, clen); w_str(&w, msg, mlen);
                    emitted++; st->wait_call = 0;
                }
            } else if (req == st->wait_req && st->wait_call) {
                if (st->wait_op == 1) {
                    if (!r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "wrote");
                    emitted++;
                } else if (st->wait_op == 2) {
                    bool found = false;
                    if (!r_bool(&r, &found) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                    if (!found || !has_data) {
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "missing");
                    } else {
                        size_t idx = (size_t)place;
                        size_t blen = events->views[idx].bytes.length;
                        uint8_t *buf = blen ? (uint8_t *)malloc(blen) : NULL;
                        if (blen && !exact_view_read(&events->views[idx], 0, blen, buf)) { free(buf); free(w.buf); return 1; }
                        w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, buf ? (const char *)buf : "", (uint32_t)blen);
                        free(buf);
                    }
                    emitted++;
                } else if (st->wait_op == 3) {
                    uint32_t n = 0;
                    if (!r_list(&r, &n)) { free(w.buf); return 1; }
                    const char *first = ""; uint32_t flen = 0;
                    for (uint32_t k = 0; k < n; k++) {
                        const char *s = NULL; uint32_t sl = 0;
                        if (!r_str(&r, &s, &sl)) { free(w.buf); return 1; }
                        if (k == 0) { first = s; flen = sl; }
                    }
                    if (!r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, first, flen);
                    emitted++;
                } else {
                    if (!r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "removed");
                    emitted++;
                }
                st->wait_call = 0;
            } else {
                if (!r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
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

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "fileOp");
