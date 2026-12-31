#include "exact_app.h"

typedef struct { uint8_t *buf; size_t len, cap; } wbuf;
static void w_put(wbuf *w, const void *src, size_t n) {
    if (w->len + n > w->cap) {
        size_t c = w->cap ? w->cap * 2 : 128;
        while (c < w->len + n) c *= 2;
        w->buf = (uint8_t *)realloc(w->buf, c);
        if (!w->buf) abort();
        w->cap = c;
    }
    if (n) memcpy(w->buf + w->len, src, n);
    w->len += n;
}
static void w_u8(wbuf *w, uint8_t v) { w_put(w, &v, 1); }
static void w_u32(wbuf *w, uint32_t v) { w_put(w, &v, 4); }
static void w_f64(wbuf *w, double v) { w_put(w, &v, 8); }
static void w_list(wbuf *w, uint32_t n) { w_u8(w, EXACT_LIST); w_u32(w, n); }
static void w_rec(wbuf *w, uint32_t n) { w_u8(w, EXACT_RECORD); w_u32(w, n); }
static void w_num(wbuf *w, double v) { w_u8(w, EXACT_NUMBER); w_f64(w, v); }
static void w_str(wbuf *w, const void *s, uint32_t n) {
    w_u8(w, EXACT_TEXT); w_u32(w, n); w_put(w, s, n);
}

typedef struct { const uint8_t *p; size_t at, len; } rbuf;
static bool r_u32(rbuf *r, uint32_t *v) {
    if (r->at + 4 > r->len) return false;
    memcpy(v, r->p + r->at, 4); r->at += 4; return true;
}
static bool r_f64(rbuf *r, double *v) {
    if (r->at + 8 > r->len) return false;
    memcpy(v, r->p + r->at, 8); r->at += 8; return true;
}
static bool r_tag(rbuf *r, uint8_t t) {
    if (r->at >= r->len || r->p[r->at] != t) return false;
    r->at++; return true;
}
static bool r_list(rbuf *r, uint32_t *n) { return r_tag(r, EXACT_LIST) && r_u32(r, n); }
static bool r_rec(rbuf *r, uint32_t *n) { return r_tag(r, EXACT_RECORD) && r_u32(r, n); }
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
    if (t == EXACT_LIST || t == EXACT_RECORD) {
        if (!r_u32(r, &n)) return false;
        for (uint32_t i = 0; i < n; i++) if (!r_skip(r)) return false;
        return true;
    }
    return false;
}

typedef struct { uint8_t *out; } state_t;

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
        if (!r_list(&r, &fields) || fields < 1 || !r_num(&r, &kind)) return 1;
        if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL; uint32_t slen = 0;
            uint32_t argc = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc)) return 1;
            if (slen == 9 && memcmp(src, "normalize", 9) == 0) {
                const char *text = NULL; uint32_t tlen = 0;
                if (argc != 1 || !r_str(&r, &text, &tlen) || !r_skip(&r)) return 1;
                while (tlen > 0 && (text[0] == ' ' || text[0] == '\t')) { text++; tlen--; }
                while (tlen > 0 && (text[tlen - 1] == ' ' || text[tlen - 1] == '\t')) { tlen--; }
                if (tlen == 3 && memcmp(text, "bad", 3) == 0) {
                    w_list(&w, 4); w_num(&w, EXACT_FAIL); w_num(&w, id);
                    w_str(&w, "E_REFUSED", 9); w_str(&w, "bad note", 8);
                } else {
                    wbuf ans = {0};
                    w_put(&ans, "note:", 5);
                    w_put(&ans, text, tlen);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id);
                    w_str(&w, ans.buf, (uint32_t)ans.len);
                    free(ans.buf);
                }
                emitted++;
            } else if (slen == 9 && memcmp(src, "summarize", 9) == 0) {
                const char *chosen = NULL; uint32_t clen = 0;
                if (argc != 1 || !r_str(&r, &chosen, &clen) || !r_skip(&r)) return 1;
                if (clen == 0) {
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id);
                    w_str(&w, "none", 4);
                } else {
                    wbuf ans = {0};
                    w_put(&ans, "picked:", 7);
                    w_put(&ans, chosen, clen);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id);
                    w_str(&w, ans.buf, (uint32_t)ans.len);
                    free(ans.buf);
                }
                emitted++;
            } else if (slen == 7 && memcmp(src, "tagNote", 7) == 0) {
                uint32_t nfields = 0;
                const char *nid = NULL, *title = NULL;
                uint32_t nlen = 0, tlen = 0;
                if (argc != 1 || !r_rec(&r, &nfields) || nfields != 2) return 1;
                if (!r_str(&r, &nid, &nlen) || !r_str(&r, &title, &tlen) || !r_skip(&r)) return 1;
                wbuf nt = {0};
                w_put(&nt, title, tlen);
                w_put(&nt, "-ok", 3);
                w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, id);
                w_rec(&w, 2);
                w_str(&w, nid, nlen);
                w_str(&w, nt.buf, (uint32_t)nt.len);
                free(nt.buf);
                emitted++;
            } else {
                for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) return 1;
                if (!r_skip(&r)) return 1;
            }
        } else {
            for (uint32_t f = 1; f < fields; f++) if (!r_skip(&r)) return 1;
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

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "normalize", "summarize", "tagNote");
