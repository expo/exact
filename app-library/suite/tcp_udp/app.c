#include "exact_app.h"

#if !defined(__wasm__) && !defined(_WIN32)
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#elif defined(_WIN32)
#include <winsock2.h>
#include <ws2tcpip.h>
#endif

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
    uint8_t t = r->p[r->at++]; uint32_t n = 0;
    if (t == EXACT_NUMBER) { if (r->at + 8 > r->len) return false; r->at += 8; return true; }
    if (t == EXACT_BOOL) { if (r->at + 1 > r->len) return false; r->at += 1; return true; }
    if (t == EXACT_TEXT) { if (!r_u32(r, &n) || r->at + n > r->len) return false; r->at += n; return true; }
    if (t == EXACT_UNIT || t == EXACT_NONE) return true;
    if (t == EXACT_SOME) return r_skip(r);
    if (t == EXACT_LIST || t == EXACT_RECORD) { if (!r_u32(r, &n)) return false; for (uint32_t i = 0; i < n; i++) if (!r_skip(r)) return false; return true; }
    return false;
}

#if !defined(__wasm__) && !defined(_WIN32)
static bool run_tcp_echo(char *out, size_t *out_len) {
    int srv = socket(AF_INET, SOCK_STREAM, 0);
    if (srv < 0) return false;
    struct sockaddr_in addr; memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = 0;
    if (bind(srv, (struct sockaddr *)&addr, sizeof(addr)) != 0 || listen(srv, 1) != 0) { close(srv); return false; }
    socklen_t alen = sizeof(addr);
    if (getsockname(srv, (struct sockaddr *)&addr, &alen) != 0) { close(srv); return false; }
    int cli = socket(AF_INET, SOCK_STREAM, 0);
    if (cli < 0 || connect(cli, (struct sockaddr *)&addr, sizeof(addr)) != 0) { if (cli >= 0) close(cli); close(srv); return false; }
    int peer = accept(srv, NULL, NULL);
    close(srv);
    if (peer < 0) { close(cli); return false; }
    const char *msg = "hello-tcp";
    if (send(cli, msg, 9, 0) != 9) { close(peer); close(cli); return false; }
    char buf[64];
    ssize_t n = recv(peer, buf, sizeof(buf), 0);
    if (n <= 0) { close(peer); close(cli); return false; }
    char reply[80];
    memcpy(reply, "echo:", 5);
    memcpy(reply + 5, buf, (size_t)n);
    if (send(peer, reply, (size_t)n + 5, 0) != n + 5) { close(peer); close(cli); return false; }
    ssize_t rn = recv(cli, out, 64, 0);
    close(peer); close(cli);
    if (rn <= 0) return false;
    *out_len = (size_t)rn;
    return true;
}

static bool run_udp_echo(char *out, size_t *out_len) {
    int srv = socket(AF_INET, SOCK_DGRAM, 0);
    int cli = socket(AF_INET, SOCK_DGRAM, 0);
    if (srv < 0 || cli < 0) { if (srv >= 0) close(srv); if (cli >= 0) close(cli); return false; }
    struct sockaddr_in addr; memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = 0;
    if (bind(srv, (struct sockaddr *)&addr, sizeof(addr)) != 0) { close(srv); close(cli); return false; }
    socklen_t alen = sizeof(addr);
    if (getsockname(srv, (struct sockaddr *)&addr, &alen) != 0) { close(srv); close(cli); return false; }
    struct sockaddr_in caddr; memset(&caddr, 0, sizeof(caddr));
    caddr.sin_family = AF_INET; caddr.sin_addr.s_addr = htonl(INADDR_LOOPBACK); caddr.sin_port = 0;
    if (bind(cli, (struct sockaddr *)&caddr, sizeof(caddr)) != 0) { close(srv); close(cli); return false; }
    if (sendto(cli, "hello-udp", 9, 0, (struct sockaddr *)&addr, sizeof(addr)) != 9) { close(srv); close(cli); return false; }
    char buf[64];
    struct sockaddr_in from; socklen_t flen = sizeof(from);
    ssize_t n = recvfrom(srv, buf, sizeof(buf), 0, (struct sockaddr *)&from, &flen);
    if (n <= 0) { close(srv); close(cli); return false; }
    char reply[80]; memcpy(reply, "udp:", 4); memcpy(reply + 4, buf, (size_t)n);
    if (sendto(srv, reply, (size_t)n + 4, 0, (struct sockaddr *)&from, flen) != n + 4) { close(srv); close(cli); return false; }
    ssize_t rn = recvfrom(cli, out, 64, 0, NULL, NULL);
    close(srv); close(cli);
    if (rn <= 0) return false;
    *out_len = (size_t)rn;
    return true;
}
#endif

typedef struct { uint8_t *out; int bg; } state_t;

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
        if ((int)kind == EXACT_LIFE && fields == 3) {
            double lk = 0;
            if (!r_num(&r, &lk) || !r_skip(&r)) { free(w.buf); return 1; }
            if ((int)lk == EXACT_LIFE_BACKGROUND) st->bg = 1;
            else if ((int)lk == EXACT_LIFE_FOREGROUND) st->bg = 0;
        } else if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL, *arg = NULL; uint32_t slen = 0, argc = 0, alen = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc) || argc != 1 || !r_str(&r, &arg, &alen) || !r_skip(&r)) { free(w.buf); return 1; }
            if (alen == 4 && memcmp(arg, "life", 4) == 0) {
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id);
                w_cstr(&w, st->bg ? "background" : "foreground");
                emitted++;
            } else {
#if defined(__wasm__) || defined(_WIN32)
                w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, id);
                w_cstr(&w, "E_UNSUPPORTED"); w_cstr(&w, "raw TCP/UDP unsupported on this target");
                emitted++;
#else
                char out[64]; size_t out_len = 0;
                bool ok = (alen == 3 && memcmp(arg, "tcp", 3) == 0) ? run_tcp_echo(out, &out_len) : run_udp_echo(out, &out_len);
                if (ok) {
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id); w_str(&w, out, (uint32_t)out_len);
                } else {
                    w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, id); w_cstr(&w, "E_NET"); w_cstr(&w, "socket failed");
                }
                emitted++;
#endif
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

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "netOp");
