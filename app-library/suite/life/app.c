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

typedef struct { uint8_t *out; int life_state; double next_req; double wait_call; double wait_req; } state_t;

static void *app_open(const exact_host *host) {
    (void)host;
    state_t *st = (state_t *)calloc(1, sizeof(state_t));
    if (st) st->life_state = EXACT_LIFE_FOREGROUND;
    return st;
}

static int32_t app_turn(void *raw, const exact_batch *events, exact_batch *work) {
    state_t *st = (state_t *)raw;
    rbuf r = { events->records.data, 0, events->records.length };
    uint32_t count = 0;
    if (!r_list(&r, &count)) return 0;
    wbuf w = {0};
    w_list(&w, 0);
    uint32_t emitted = 0;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 0; double kind = 0;
        if (!r_list(&r, &fields) || fields < 1 || !r_num(&r, &kind)) { free(w.buf); return 1; }
        if ((int)kind == EXACT_LIFE && fields == 3) {
            double lk = 0, tid = 0;
            if (!r_num(&r, &lk) || !r_num(&r, &tid)) { free(w.buf); return 1; }
            if ((int)lk == EXACT_LIFE_FOREGROUND || (int)lk == EXACT_LIFE_BACKGROUND) st->life_state = (int)lk;
        } else if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL; uint32_t slen = 0, argc = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc)) { free(w.buf); return 1; }
            for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
            if (!r_skip(&r)) { free(w.buf); return 1; }
            if (slen == 10 && memcmp(src, "lifeStatus", 10) == 0) {
                const char *txt = st->life_state == EXACT_LIFE_BACKGROUND ? "background" : "foreground";
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id); w_cstr(&w, txt);
                emitted++;
            } else if (slen == 11 && memcmp(src, "probeBgTask", 11) == 0) {
                st->wait_call = id; st->wait_req = ++st->next_req;
                w_list(&w, 4); w_num(&w, EXACT_LIFE_BEGIN_TASK); w_num(&w, id); w_num(&w, st->wait_req); w_cstr(&w, "flush");
                emitted++;
            }
        } else if ((int)kind == EXACT_LIFE_TASK_RESULT && fields == 7) {
            double req = 0, tid = 0; bool ok = false; const char *code = NULL, *msg = NULL; uint32_t clen = 0, mlen = 0;
            if (!r_num(&r, &req) || !r_bool(&r, &ok) || !r_num(&r, &tid) || !r_skip(&r) || !r_str(&r, &code, &clen) || !r_str(&r, &msg, &mlen)) { free(w.buf); return 1; }
            if (req == st->wait_req && st->wait_call != 0) {
                if (ok && tid > 0) {
                    w_list(&w, 2); w_num(&w, EXACT_LIFE_END_TASK); w_num(&w, tid);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "life-ok");
                    emitted += 2;
                } else if (!ok && clen == 13 && memcmp(code, "E_UNSUPPORTED", 13) == 0) {
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "life-ok");
                    emitted++;
                } else {
                    w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_str(&w, code, clen); w_str(&w, msg, mlen);
                    emitted++;
                }
                st->wait_call = 0;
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
    } else {
        free(w.buf);
    }
    return 0;
}

static void app_release(void *raw) { state_t *st = (state_t *)raw; free(st->out); st->out = NULL; }
static void app_close(void *raw) { app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "lifeStatus", "probeBgTask");
