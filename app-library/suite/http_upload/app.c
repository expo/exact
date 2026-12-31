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
    uint8_t t = r->p[r->at++]; uint32_t n = 0;
    if (t == EXACT_NUMBER) { if (r->at + 8 > r->len) return false; r->at += 8; return true; }
    if (t == EXACT_BOOL) { if (r->at + 1 > r->len) return false; r->at += 1; return true; }
    if (t == EXACT_TEXT) { if (!r_u32(r, &n) || r->at + n > r->len) return false; r->at += n; return true; }
    if (t == EXACT_UNIT || t == EXACT_NONE) return true;
    if (t == EXACT_SOME) return r_skip(r);
    if (t == EXACT_LIST || t == EXACT_RECORD) { if (!r_u32(r, &n)) return false; for (uint32_t i = 0; i < n; i++) if (!r_skip(r)) return false; return true; }
    return false;
}
static size_t fmt_u32(uint32_t u, char *buf) {
    char tmp[16]; size_t k = 0, out = 0;
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

static const uint8_t PART_A[] = "{\"part\":\"A-";
static const uint8_t PART_B[] = "B\"}";
static const uint8_t FILE_DATA[] = "{\"v\":123456}";

typedef struct {
    uint8_t *out;
    exact_view view;
    double next_req;
    double wait_call;
    double wait_req;
    int op; /* 1=stream, 2=file-write, 3=file-put, 4=range, 5=dl, 6=dl-read */
    int stream_step;
    uint32_t status;
    uint32_t dl_written;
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
    bool has_view = false;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 0; double kind = 0;
        if (!r_list(&r, &fields) || fields < 1 || !r_num(&r, &kind)) { free(w.buf); return 1; }
        if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL, *arg = NULL; uint32_t slen = 0, argc = 0, alen = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc) || argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
            st->wait_call = id; st->wait_req = ++st->next_req;
            free(st->acc); st->acc = NULL; st->acc_len = 0;
            if (alen == 6 && memcmp(arg, "stream", 6) == 0) {
                st->op = 1; st->stream_step = 0;
                w_list(&w, 9); w_num(&w, EXACT_HTTP_OPEN); w_num(&w, id); w_num(&w, st->wait_req);
                w_cstr(&w, "POST"); w_cstr(&w, "https://api.example.test/stream-up");
                w_list(&w, 0);
                w_list(&w, 2); w_num(&w, EXACT_HTTP_BODY_STREAM); w_u8(&w, EXACT_NONE);
                w_list(&w, 1); w_num(&w, EXACT_HTTP_RESPONSE_STREAM);
                w_u8(&w, EXACT_NONE);
                emitted++;
            } else if (alen == 4 && memcmp(arg, "file", 4) == 0) {
                st->op = 2;
                st->view.handle = 0; st->view.bytes.data = FILE_DATA; st->view.bytes.length = 12; has_view = true;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, id); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_WRITE); w_cstr(&w, "up.txt");
                w_u8(&w, EXACT_SOME); w_num(&w, 0); w_u8(&w, EXACT_UNIT);
                emitted++;
            } else if (alen == 5 && memcmp(arg, "range", 5) == 0) {
                st->op = 4;
                w_list(&w, 9); w_num(&w, EXACT_HTTP_OPEN); w_num(&w, id); w_num(&w, st->wait_req);
                w_cstr(&w, "PUT"); w_cstr(&w, "https://api.example.test/range-up");
                w_list(&w, 0);
                w_list(&w, 4); w_num(&w, EXACT_HTTP_BODY_FILE); w_cstr(&w, "up.txt"); w_num(&w, 5); w_u8(&w, EXACT_SOME); w_num(&w, 6);
                w_list(&w, 1); w_num(&w, EXACT_HTTP_RESPONSE_STREAM);
                w_u8(&w, EXACT_NONE);
                emitted++;
            } else {
                st->op = 5;
                w_list(&w, 9); w_num(&w, EXACT_HTTP_OPEN); w_num(&w, id); w_num(&w, st->wait_req);
                w_cstr(&w, "GET"); w_cstr(&w, "https://api.example.test/download");
                w_list(&w, 0);
                w_list(&w, 1); w_num(&w, EXACT_HTTP_BODY_NONE);
                w_list(&w, 2); w_num(&w, EXACT_HTTP_RESPONSE_FILE); w_cstr(&w, "saved.txt");
                w_u8(&w, EXACT_NONE);
                emitted++;
            }
        } else if ((int)kind == EXACT_HTTP_BODY_WANT && fields == 3) {
            double req = 0, max_b = 0;
            if (!r_num(&r, &req) || !r_num(&r, &max_b)) { free(w.buf); return 1; }
            if (st->op == 1 && req == st->wait_req) {
                if (st->stream_step == 0) {
                    st->stream_step = 1;
                    st->view.handle = 0; st->view.bytes.data = PART_A; st->view.bytes.length = 11; has_view = true;
                    w_list(&w, 4); w_num(&w, EXACT_HTTP_BODY_CHUNK); w_num(&w, req); w_u8(&w, EXACT_SOME); w_num(&w, 0); w_bool(&w, false);
                    emitted++;
                } else if (st->stream_step == 1) {
                    st->stream_step = 2;
                    st->view.handle = 0; st->view.bytes.data = PART_B; st->view.bytes.length = 3; has_view = true;
                    w_list(&w, 4); w_num(&w, EXACT_HTTP_BODY_CHUNK); w_num(&w, req); w_u8(&w, EXACT_SOME); w_num(&w, 0); w_bool(&w, true);
                    emitted++;
                }
            }
        } else if ((int)kind == EXACT_HTTP_HEAD && fields == 4) {
            double req = 0, status = 0;
            if (!r_num(&r, &req) || !r_num(&r, &status) || !r_skip(&r)) { free(w.buf); return 1; }
            if (req == st->wait_req) st->status = (uint32_t)status;
        } else if ((int)kind == EXACT_HTTP_CHUNK && fields == 4) {
            double req = 0, place = 0; bool has_b = false, done = false;
            if (!r_num(&r, &req)) { free(w.buf); return 1; }
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_b = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            if (!r_bool(&r, &done)) { free(w.buf); return 1; }
            if (has_b) {
                size_t idx = (size_t)place, blen = events->views[idx].bytes.length;
                if (blen) {
                    st->acc = (uint8_t *)realloc(st->acc, st->acc_len + blen);
                    if (!exact_view_read(&events->views[idx], 0, blen, st->acc + st->acc_len)) { free(w.buf); return 1; }
                    st->acc_len += blen;
                }
            }
            if (req == st->wait_req && st->wait_call) {
                if (done) {
                    char num[16]; size_t nlen = fmt_u32(st->status, num);
                    char *msg = (char *)malloc(nlen + 1 + st->acc_len);
                    memcpy(msg, num, nlen); msg[nlen] = ':';
                    if (st->acc_len) memcpy(msg + nlen + 1, st->acc, st->acc_len);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)(nlen + 1 + st->acc_len));
                    free(msg); free(st->acc); st->acc = NULL; st->acc_len = 0;
                    st->wait_call = 0; emitted++;
                } else {
                    w_list(&w, 2); w_num(&w, EXACT_HTTP_READ); w_num(&w, req);
                    emitted++;
                }
            }
        } else if ((int)kind == EXACT_HTTP_FILE_DONE && fields == 3) {
            double req = 0, written = 0;
            if (!r_num(&r, &req) || !r_num(&r, &written)) { free(w.buf); return 1; }
            if (st->op == 5 && req == st->wait_req && st->wait_call) {
                st->dl_written = (uint32_t)written;
                st->op = 6; st->wait_req = ++st->next_req;
                w_list(&w, 7); w_num(&w, EXACT_FILE); w_num(&w, st->wait_call); w_num(&w, st->wait_req);
                w_num(&w, EXACT_FILE_PRIVATE_READ); w_cstr(&w, "saved.txt"); w_u8(&w, EXACT_NONE); w_u8(&w, EXACT_UNIT);
                emitted++;
            }
        } else if ((int)kind == EXACT_FILE_RESULT && fields == 7) {
            double req = 0, place = 0; bool ok = false, has_d = false;
            if (!r_num(&r, &req) || !r_bool(&r, &ok)) { free(w.buf); return 1; }
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_d = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            if (!ok) {
                if (!r_skip(&r)) { free(w.buf); return 1; }
                const char *c = NULL, *m = NULL; uint32_t cl = 0, ml = 0;
                if (!r_str(&r, &c, &cl) || !r_str(&r, &m, &ml)) { free(w.buf); return 1; }
                if (st->wait_call) { w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_str(&w, c, cl); w_str(&w, m, ml); st->wait_call = 0; emitted++; }
            } else {
                if (!r_skip(&r) || !r_skip(&r) || !r_skip(&r)) { free(w.buf); return 1; }
                if (st->op == 2 && req == st->wait_req && st->wait_call) {
                    st->op = 3; st->wait_req = ++st->next_req;
                    w_list(&w, 9); w_num(&w, EXACT_HTTP_OPEN); w_num(&w, st->wait_call); w_num(&w, st->wait_req);
                    w_cstr(&w, "PUT"); w_cstr(&w, "https://api.example.test/file-up");
                    w_list(&w, 0);
                    w_list(&w, 4); w_num(&w, EXACT_HTTP_BODY_FILE); w_cstr(&w, "up.txt"); w_num(&w, 0); w_u8(&w, EXACT_NONE);
                    w_list(&w, 1); w_num(&w, EXACT_HTTP_RESPONSE_STREAM);
                    w_u8(&w, EXACT_NONE);
                    emitted++;
                } else if (st->op == 6 && req == st->wait_req && st->wait_call) {
                    size_t blen = has_d ? events->views[(size_t)place].bytes.length : 0;
                    uint8_t *buf = blen ? (uint8_t *)malloc(blen) : NULL;
                    if (blen && !exact_view_read(&events->views[(size_t)place], 0, blen, buf)) { free(buf); free(w.buf); return 1; }
                    char num[16]; size_t nlen = fmt_u32(st->dl_written, num);
                    char *msg = (char *)malloc(nlen + 1 + blen);
                    memcpy(msg, num, nlen); msg[nlen] = ':';
                    if (blen) memcpy(msg + nlen + 1, buf, blen);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)(nlen + 1 + blen));
                    free(msg); free(buf); st->wait_call = 0; emitted++;
                }
            }
        } else if ((int)kind == EXACT_HTTP_FAILED && fields == 3) {
            double req = 0; const char *why = NULL; uint32_t wlen = 0;
            if (!r_num(&r, &req) || !r_str(&r, &why, &wlen)) { free(w.buf); return 1; }
            if (st->wait_call) { w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_cstr(&w, "E_NETWORK"); w_str(&w, why, wlen); st->wait_call = 0; emitted++; }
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
static void app_close(void *raw) { state_t *st = (state_t *)raw; free(st->acc); app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "uploadOp");
