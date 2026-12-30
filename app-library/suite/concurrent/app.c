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

static size_t fmt_i64(int64_t v, char *buf) {
    char tmp[32]; size_t k = 0, out = 0;
    uint64_t u = v < 0 ? (uint64_t)(-(v + 1)) + 1u : (uint64_t)v;
    if (v < 0) buf[out++] = '-';
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

typedef struct pending { double call_id; double req_id; struct pending *next; } pending_t;
typedef struct { uint8_t *out; pending_t *wait; double next_req; } state_t;

static void *app_open(const exact_host *host) { (void)host; return calloc(1, sizeof(state_t)); }

static void drop_call(state_t *st, double call_id) {
    for (pending_t **p = &st->wait; *p; ) {
        if ((*p)->call_id == call_id) { pending_t *d = *p; *p = d->next; free(d); }
        else p = &(*p)->next;
    }
}

static pending_t *take_req(state_t *st, double req_id) {
    for (pending_t **p = &st->wait; *p; p = &(*p)->next) {
        if ((*p)->req_id == req_id) { pending_t *hit = *p; *p = hit->next; return hit; }
    }
    return NULL;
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
        if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL; uint32_t slen = 0; uint32_t argc = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc)) { free(w.buf); return 1; }
            if (slen == 8 && memcmp(src, "fastCall", 8) == 0) {
                double n = 0;
                if (argc != 1 || !r_num(&r, &n) || !r_skip(&r)) { free(w.buf); return 1; }
                char msg[40]; memcpy(msg, "fast:", 5);
                size_t mlen = 5 + fmt_i64((int64_t)n, msg + 5);
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id); w_str(&w, msg, (uint32_t)mlen);
                emitted++;
            } else if (slen == 8 && memcmp(src, "slowCall", 8) == 0) {
                const char *arg = NULL; uint32_t alen = 0;
                if (argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
                if (alen == 3 && memcmp(arg, "bad", 3) == 0) {
                    w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, id);
                    w_cstr(&w, "E_REFUSED"); w_cstr(&w, "bad call");
                    emitted++;
                } else {
                    pending_t *p = (pending_t *)malloc(sizeof(pending_t));
                    p->call_id = id; p->req_id = ++st->next_req; p->next = st->wait; st->wait = p;
                    w_list(&w, 7); w_num(&w, EXACT_SEND); w_num(&w, id); w_num(&w, p->req_id);
                    w_cstr(&w, "GET"); w_cstr(&w, "https://api.example.test/slow");
                    w_list(&w, 0); w_u8(&w, EXACT_NONE);
                    emitted++;
                }
            } else {
                for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
                if (!r_skip(&r)) { free(w.buf); return 1; }
            }
        } else if ((int)kind == EXACT_DROPPED && fields == 2) {
            double id = 0;
            if (!r_num(&r, &id)) { free(w.buf); return 1; }
            drop_call(st, id);
        } else if ((int)kind == EXACT_REPLY && fields == 5) {
            double req = 0, status = 0, place = 0;
            if (!r_num(&r, &req) || !r_num(&r, &status) || !r_skip(&r) || !r_num(&r, &place)) { free(w.buf); return 1; }
            pending_t *p = take_req(st, req);
            if (p) {
                size_t idx = (size_t)place;
                if (idx >= events->view_count) { free(p); free(w.buf); return 1; }
                size_t blen = events->views[idx].bytes.length;
                uint8_t *body = blen ? (uint8_t *)malloc(blen) : NULL;
                if (blen && !exact_view_read(&events->views[idx], 0, blen, body)) { free(body); free(p); free(w.buf); return 1; }
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, p->call_id);
                w_str(&w, body ? (const char *)body : "", (uint32_t)blen);
                free(body); free(p); emitted++;
            }
        } else if ((int)kind == EXACT_REPLY_FAILED && fields == 3) {
            double req = 0; const char *why = NULL; uint32_t wlen = 0;
            if (!r_num(&r, &req) || !r_str(&r, &why, &wlen)) { free(w.buf); return 1; }
            pending_t *p = take_req(st, req);
            if (p) {
                w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, p->call_id);
                w_cstr(&w, "E_NETWORK"); w_str(&w, why, wlen);
                free(p); emitted++;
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
static void app_close(void *raw) {
    state_t *st = (state_t *)raw;
    while (st->wait) { pending_t *n = st->wait->next; free(st->wait); st->wait = n; }
    app_release(raw);
    free(raw);
}

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "fastCall", "slowCall");
