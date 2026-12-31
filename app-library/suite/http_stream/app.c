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
    uint8_t t = r->p[r->at++]; uint32_t n = 0;
    if (t == EXACT_NUMBER) { if (r->at + 8 > r->len) return false; r->at += 8; return true; }
    if (t == EXACT_BOOL) { if (r->at + 1 > r->len) return false; r->at += 1; return true; }
    if (t == EXACT_TEXT) { if (!r_u32(r, &n) || r->at + n > r->len) return false; r->at += n; return true; }
    if (t == EXACT_UNIT || t == EXACT_NONE) return true;
    if (t == EXACT_SOME) return r_skip(r);
    if (t == EXACT_LIST || t == EXACT_RECORD) { if (!r_u32(r, &n)) return false; for (uint32_t i = 0; i < n; i++) if (!r_skip(r)) return false; return true; }
    return false;
}
static bool eq_ci(const char *a, uint32_t alen, const char *b) {
    size_t blen = strlen(b); if (alen != blen) return false;
    for (size_t i = 0; i < blen; i++) { char c = a[i]; if (c >= 'A' && c <= 'Z') c += 32; if (c != b[i]) return false; }
    return true;
}
static size_t fmt_u32(uint32_t u, char *buf) {
    char tmp[16]; size_t k = 0, out = 0;
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

typedef struct {
    uint8_t *out;
    double next_req;
    double stream_req;
    double wait_call;
    int wait_op; /* 1=open, 2=next, 3=rest, 4=whole */
    uint32_t head_status;
    char mode[64];
    uint32_t mode_len;
    uint8_t *acc;
    size_t acc_len;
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
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 0; double kind = 0;
        if (!r_list(&r, &fields) || fields < 1 || !r_num(&r, &kind)) { free(w.buf); return 1; }
        if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL, *arg = NULL; uint32_t slen = 0, argc = 0, alen = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc) || argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
            st->wait_call = id;
            if (alen == 4 && memcmp(arg, "open", 4) == 0) {
                st->wait_op = 1;
                st->stream_req = ++st->next_req;
                st->head_status = 0; st->mode_len = 0;
                w_list(&w, 9); w_num(&w, EXACT_HTTP_OPEN); w_num(&w, EXACT_SESSION); w_num(&w, st->stream_req);
                w_cstr(&w, "GET"); w_cstr(&w, "https://api.example.test/stream");
                w_list(&w, 0);
                w_list(&w, 1); w_num(&w, EXACT_HTTP_BODY_NONE);
                w_list(&w, 1); w_num(&w, EXACT_HTTP_RESPONSE_STREAM);
                w_u8(&w, EXACT_NONE);
                emitted++;
            } else if (alen == 4 && memcmp(arg, "next", 4) == 0) {
                st->wait_op = 2;
                w_list(&w, 2); w_num(&w, EXACT_HTTP_READ); w_num(&w, st->stream_req);
                emitted++;
            } else if (alen == 4 && memcmp(arg, "rest", 4) == 0) {
                st->wait_op = 3;
                free(st->acc); st->acc = NULL; st->acc_len = 0;
                w_list(&w, 2); w_num(&w, EXACT_HTTP_READ); w_num(&w, st->stream_req);
                emitted++;
            } else {
                st->wait_op = 4;
                double req = ++st->next_req;
                w_list(&w, 8); w_num(&w, EXACT_SEND); w_num(&w, id); w_num(&w, req);
                w_cstr(&w, "GET"); w_cstr(&w, "https://api.example.test/stream");
                w_list(&w, 0); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_NONE);
                emitted++;
            }
        } else if ((int)kind == EXACT_HTTP_HEAD && fields == 4) {
            double req = 0, status = 0; uint32_t hcount = 0;
            if (!r_num(&r, &req) || !r_num(&r, &status) || !r_list(&r, &hcount)) { free(w.buf); return 1; }
            st->head_status = (uint32_t)status;
            st->mode_len = 0;
            for (uint32_t h = 0; h < hcount; h++) {
                uint32_t pair = 0; const char *hn = NULL, *hv = NULL; uint32_t hnl = 0, hvl = 0;
                if (!r_list(&r, &pair) || pair != 2 || !r_str(&r, &hn, &hnl) || !r_str(&r, &hv, &hvl)) { free(w.buf); return 1; }
                if (eq_ci(hn, hnl, "x-mode") && hvl < sizeof(st->mode)) {
                    memcpy(st->mode, hv, hvl); st->mode_len = hvl;
                }
            }
        } else if ((int)kind == EXACT_HTTP_CHUNK && fields == 4) {
            double req = 0, place = 0; bool has_bytes = false, done = false;
            if (!r_num(&r, &req)) { free(w.buf); return 1; }
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_bytes = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            if (!r_bool(&r, &done)) { free(w.buf); return 1; }
            size_t blen = 0; uint8_t *bytes = NULL;
            if (has_bytes) {
                size_t idx = (size_t)place;
                blen = events->views[idx].bytes.length;
                if (blen) {
                    bytes = (uint8_t *)malloc(blen);
                    if (!exact_view_read(&events->views[idx], 0, blen, bytes)) { free(bytes); free(w.buf); return 1; }
                }
            }
            if (st->wait_op == 1 && st->wait_call) {
                char num[16]; size_t nlen = fmt_u32(st->head_status, num);
                size_t total = nlen + 1 + st->mode_len + 1 + blen;
                char *msg = (char *)malloc(total); size_t at = 0;
                memcpy(msg + at, num, nlen); at += nlen; msg[at++] = ':';
                if (st->mode_len) { memcpy(msg + at, st->mode, st->mode_len); at += st->mode_len; }
                msg[at++] = ':';
                if (blen) { memcpy(msg + at, bytes, blen); at += blen; }
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)at);
                free(msg); st->wait_call = 0; emitted++;
            } else if (st->wait_op == 2 && st->wait_call) {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call);
                w_str(&w, bytes ? (const char *)bytes : "", (uint32_t)blen);
                st->wait_call = 0; emitted++;
            } else if (st->wait_op == 3 && st->wait_call) {
                if (blen) {
                    st->acc = (uint8_t *)realloc(st->acc, st->acc_len + blen);
                    memcpy(st->acc + st->acc_len, bytes, blen);
                    st->acc_len += blen;
                }
                if (done) {
                    size_t total = st->acc_len + 4;
                    char *msg = (char *)malloc(total);
                    if (st->acc_len) memcpy(msg, st->acc, st->acc_len);
                    memcpy(msg + st->acc_len, ":eof", 4);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)total);
                    free(msg); free(st->acc); st->acc = NULL; st->acc_len = 0;
                    st->wait_call = 0; emitted++;
                } else {
                    w_list(&w, 2); w_num(&w, EXACT_HTTP_READ); w_num(&w, req);
                    emitted++;
                }
            }
            free(bytes);
        } else if ((int)kind == EXACT_REPLY && fields == 5) {
            double req = 0, status = 0, place = 0;
            if (!r_num(&r, &req) || !r_num(&r, &status) || !r_skip(&r) || !r_num(&r, &place)) { free(w.buf); return 1; }
            if (st->wait_op == 4 && st->wait_call) {
                size_t idx = (size_t)place;
                size_t blen = events->views[idx].bytes.length;
                uint8_t *body = blen ? (uint8_t *)malloc(blen) : NULL;
                if (blen && !exact_view_read(&events->views[idx], 0, blen, body)) { free(body); free(w.buf); return 1; }
                char num[16]; size_t nlen = fmt_u32((uint32_t)status, num);
                char *msg = (char *)malloc(nlen + 1 + blen);
                memcpy(msg, num, nlen); msg[nlen] = ':';
                if (blen) memcpy(msg + nlen + 1, body, blen);
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)(nlen + 1 + blen));
                free(msg); free(body); st->wait_call = 0; emitted++;
            }
        } else if (((int)kind == EXACT_HTTP_FAILED || (int)kind == EXACT_REPLY_FAILED) && fields == 3) {
            double req = 0; const char *why = NULL; uint32_t wlen = 0;
            if (!r_num(&r, &req) || !r_str(&r, &why, &wlen)) { free(w.buf); return 1; }
            if (st->wait_call) {
                w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_cstr(&w, "E_NETWORK"); w_str(&w, why, wlen);
                st->wait_call = 0; emitted++;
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
static void app_close(void *raw) { state_t *st = (state_t *)raw; free(st->acc); app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "streamOp");
