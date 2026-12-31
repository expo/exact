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
static size_t fmt_u32(uint32_t u, char *buf) {
    char tmp[16]; size_t k = 0, out = 0;
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

static const uint8_t MSG_OUT[] = "ping-from-app";

typedef struct {
    uint8_t *out;
    exact_view view;
    double next_sock;
    double live_sock;
    double denied_sock;
    double wait_call;
    int op; /* 1=open, 2=exchange, 3=close, 4=denied */
    char proto[64];
    uint32_t proto_len;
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
            st->wait_call = id;
            if (alen == 4 && memcmp(arg, "open", 4) == 0) {
                st->op = 1;
                st->live_sock = ++st->next_sock;
                w_list(&w, 6); w_num(&w, EXACT_WS_CONNECT); w_num(&w, EXACT_SESSION); w_num(&w, st->live_sock);
                w_cstr(&w, "wss://chat.example.test/live"); w_list(&w, 0);
                w_list(&w, 1); w_cstr(&w, "chat.v1");
                emitted++;
            } else if (alen == 8 && memcmp(arg, "exchange", 8) == 0) {
                st->op = 2;
                st->view.handle = 0; st->view.bytes.data = MSG_OUT; st->view.bytes.length = 13; has_view = true;
                w_list(&w, 5); w_num(&w, EXACT_WS_SEND); w_num(&w, st->live_sock); w_num(&w, 1);
                w_num(&w, EXACT_WS_TEXT); w_u8(&w, EXACT_SOME); w_num(&w, 0);
                emitted++;
                w_list(&w, 3); w_num(&w, EXACT_WS_READ); w_num(&w, st->live_sock); w_num(&w, 1);
                emitted++;
            } else if (alen == 5 && memcmp(arg, "close", 5) == 0) {
                st->op = 3;
                w_list(&w, 4); w_num(&w, EXACT_WS_CLOSE); w_num(&w, st->live_sock); w_num(&w, 4001); w_cstr(&w, "done");
                emitted++;
            } else {
                st->op = 4;
                st->denied_sock = ++st->next_sock;
                w_list(&w, 6); w_num(&w, EXACT_WS_CONNECT); w_num(&w, EXACT_SESSION); w_num(&w, st->denied_sock);
                w_cstr(&w, "wss://evil.example.test/nope"); w_list(&w, 0); w_list(&w, 0);
                emitted++;
            }
        } else if ((int)kind == EXACT_WS_OPENED && fields == 4) {
            double sid = 0; const char *proto = NULL; uint32_t plen = 0;
            if (!r_num(&r, &sid) || !r_str(&r, &proto, &plen) || !r_skip(&r)) { free(w.buf); return 1; }
            if (sid == st->live_sock && st->op == 1) {
                if (plen < sizeof(st->proto)) { memcpy(st->proto, proto, plen); st->proto_len = plen; }
                w_list(&w, 3); w_num(&w, EXACT_WS_READ); w_num(&w, sid); w_num(&w, 1);
                emitted++;
            }
        } else if ((int)kind == EXACT_WS_MESSAGE && fields == 4) {
            double sid = 0, mk = 0, place = 0; bool has_p = false;
            if (!r_num(&r, &sid) || !r_num(&r, &mk)) { free(w.buf); return 1; }
            if (r.at < r.len && r.p[r.at] == EXACT_SOME) { r.at++; has_p = true; if (!r_num(&r, &place)) { free(w.buf); return 1; } }
            else if (!r_tag(&r, EXACT_NONE)) { free(w.buf); return 1; }
            size_t blen = has_p ? events->views[(size_t)place].bytes.length : 0;
            uint8_t *buf = blen ? (uint8_t *)malloc(blen) : NULL;
            if (blen && !exact_view_read(&events->views[(size_t)place], 0, blen, buf)) { free(buf); free(w.buf); return 1; }
            if (sid == st->live_sock && st->wait_call) {
                if (st->op == 1) {
                    char *msg = (char *)malloc(st->proto_len + 1 + blen);
                    memcpy(msg, st->proto, st->proto_len); msg[st->proto_len] = ':';
                    if (blen) memcpy(msg + st->proto_len + 1, buf, blen);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)(st->proto_len + 1 + blen));
                    free(msg); st->wait_call = 0; emitted++;
                } else if (st->op == 2) {
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call);
                    w_str(&w, buf ? (const char *)buf : "", (uint32_t)blen);
                    st->wait_call = 0; emitted++;
                }
            }
            free(buf);
        } else if ((int)kind == EXACT_WS_CLOSED && fields == 5) {
            double sid = 0, code = 0; const char *reason = NULL; uint32_t rlen = 0; bool clean = false;
            if (!r_num(&r, &sid) || !r_num(&r, &code) || !r_str(&r, &reason, &rlen) || !r_bool(&r, &clean)) { free(w.buf); return 1; }
            if (sid == st->live_sock && st->op == 3 && st->wait_call) {
                char num[16]; size_t nlen = fmt_u32((uint32_t)code, num);
                size_t total = 7 + nlen + 1 + rlen;
                char *msg = (char *)malloc(total); size_t at = 0;
                memcpy(msg + at, "closed:", 7); at += 7;
                memcpy(msg + at, num, nlen); at += nlen; msg[at++] = ':';
                if (rlen) { memcpy(msg + at, reason, rlen); at += rlen; }
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_str(&w, msg, (uint32_t)at);
                free(msg); st->wait_call = 0; emitted++;
            }
        } else if ((int)kind == EXACT_WS_FAILED && fields == 3) {
            double sid = 0; const char *why = NULL; uint32_t wlen = 0;
            if (!r_num(&r, &sid) || !r_str(&r, &why, &wlen)) { free(w.buf); return 1; }
            if (sid == st->denied_sock && st->op == 4 && st->wait_call) {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, st->wait_call); w_cstr(&w, "denied");
                st->wait_call = 0; emitted++;
            } else if (st->wait_call) {
                w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, st->wait_call); w_cstr(&w, "E_SOCKET"); w_str(&w, why, wlen);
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
        if (has_view) { work->views = &st->view; work->view_count = 1; }
    } else {
        free(w.buf);
    }
    return 0;
}

static void app_release(void *raw) { state_t *st = (state_t *)raw; free(st->out); st->out = NULL; }
static void app_close(void *raw) { app_release(raw); free(raw); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "wsOp");
