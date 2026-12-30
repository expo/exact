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
static size_t fmt_u64(uint64_t u, char *buf) {
    char tmp[24]; size_t k = 0, out = 0;
    do { tmp[k++] = (char)('0' + (u % 10)); u /= 10; } while (u);
    while (k) buf[out++] = tmp[--k];
    return out;
}

typedef struct slot {
    double call_id;
    double timer_id;
    double cancel_id;
    int kind; /* 1=waitFor, 2=raceTimeout, 3=checkClock */
    uint64_t want_ms;
    double start_mono_ms;
    double start_wall_secs;
    struct slot *next;
} slot_t;

typedef struct {
    uint8_t *out;
    slot_t *wait;
    double next_timer;
    double wall_secs;
    double mono_ms;
    double entropy0;
} state_t;

static void *app_open(const exact_host *host) { (void)host; return calloc(1, sizeof(state_t)); }

static void emit_timer_set(wbuf *w, double call, double tid, uint64_t ms) {
    w_list(w, 5);
    w_num(w, EXACT_TIMER_SET);
    w_num(w, call);
    w_num(w, tid);
    w_num(w, (double)(ms / 1000));
    w_num(w, (double)((ms % 1000) * 1000000ULL));
}

static slot_t *take_timer(state_t *st, double tid) {
    for (slot_t **p = &st->wait; *p; p = &(*p)->next) {
        if ((*p)->timer_id == tid) { slot_t *hit = *p; *p = hit->next; return hit; }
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
        if ((int)kind == EXACT_CLOCK && fields == 6) {
            double ws = 0, wn = 0, ms = 0, mn = 0; uint32_t wc = 0;
            if (!r_num(&r, &ws) || !r_num(&r, &wn) || !r_num(&r, &ms) || !r_num(&r, &mn) || !r_list(&r, &wc)) { free(w.buf); return 1; }
            st->wall_secs = ws;
            st->mono_ms = ms * 1000.0 + mn / 1000000.0;
            for (uint32_t k = 0; k < wc; k++) {
                double word = 0;
                if (!r_num(&r, &word)) { free(w.buf); return 1; }
                if (k == 0) st->entropy0 = word;
            }
        } else if ((int)kind == EXACT_CALL && fields == 5) {
            double id = 0; const char *src = NULL; uint32_t slen = 0, argc = 0;
            if (!r_num(&r, &id) || !r_str(&r, &src, &slen) || !r_list(&r, &argc)) { free(w.buf); return 1; }
            if (slen == 7 && memcmp(src, "waitFor", 7) == 0) {
                double ms = 0;
                if (argc != 1 || !r_num(&r, &ms) || !r_skip(&r)) { free(w.buf); return 1; }
                slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
                s->call_id = id; s->timer_id = ++st->next_timer; s->kind = 1;
                s->want_ms = (uint64_t)(ms > 0 ? ms : 0); s->start_mono_ms = st->mono_ms;
                s->next = st->wait; st->wait = s;
                emit_timer_set(&w, id, s->timer_id, s->want_ms);
                emitted++;
            } else if (slen == 11 && memcmp(src, "raceTimeout", 11) == 0) {
                for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
                if (!r_skip(&r)) { free(w.buf); return 1; }
                slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
                s->call_id = id; s->timer_id = ++st->next_timer; s->cancel_id = ++st->next_timer; s->kind = 2;
                s->next = st->wait; st->wait = s;
                emit_timer_set(&w, id, s->timer_id, 50);
                emit_timer_set(&w, id, s->cancel_id, 5000);
                emitted += 2;
            } else if (slen == 10 && memcmp(src, "checkClock", 10) == 0) {
                for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
                if (!r_skip(&r)) { free(w.buf); return 1; }
                slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
                s->call_id = id; s->timer_id = ++st->next_timer; s->kind = 3;
                s->start_mono_ms = st->mono_ms; s->start_wall_secs = st->wall_secs;
                s->next = st->wait; st->wait = s;
                emit_timer_set(&w, id, s->timer_id, 10);
                emitted++;
            } else {
                for (uint32_t a = 0; a < argc; a++) if (!r_skip(&r)) { free(w.buf); return 1; }
                if (!r_skip(&r)) { free(w.buf); return 1; }
            }
        } else if ((int)kind == EXACT_TIMER_FIRED && fields == 2) {
            double tid = 0;
            if (!r_num(&r, &tid)) { free(w.buf); return 1; }
            slot_t *s = take_timer(st, tid);
            if (s) {
                if (s->kind == 1) {
                    char msg[40]; memcpy(msg, "slept:", 6);
                    size_t n = fmt_u64(s->want_ms, msg + 6);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, s->call_id); w_str(&w, msg, (uint32_t)(6 + n));
                    emitted++;
                } else if (s->kind == 2) {
                    w_list(&w, 2); w_num(&w, EXACT_TIMER_CLEAR); w_num(&w, s->cancel_id);
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, s->call_id); w_cstr(&w, "timed-out");
                    emitted += 2;
                } else if (s->kind == 3) {
                    bool ok = s->start_wall_secs > 1600000000.0 && (st->mono_ms - s->start_mono_ms) >= 9.0;
                    w_list(&w, 3); w_num(&w, EXACT_ANSWER); w_num(&w, s->call_id); w_cstr(&w, ok ? "clock-ok" : "clock-bad");
                    emitted++;
                }
                free(s);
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
    while (st->wait) { slot_t *n = st->wait->next; free(st->wait); st->wait = n; }
    app_release(raw);
    free(raw);
}

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "waitFor", "raceTimeout", "checkClock");
