#include "exact_types.h"

typedef struct slot {
    uint64_t call_id;
    double timer_id;
    double cancel_id;
    int kind; /* 1=waitFor, 2=raceTimeout, 3=checkClock */
    uint64_t want_ms;
    double start_mono_ms;
    double start_wall_secs;
    struct slot *next;
} slot_t;

typedef struct {
    slot_t *wait;
    double next_timer;
    double wall_secs;
    double mono_ms;
    double entropy0;
} App;

static void emit_timer_set(exact_runtime *rt, uint64_t call_id, double tid, uint64_t ms) {
    exact_buf b; exact_buf_init(&b);
    exact_val_w_list(&b, 5u);
    exact_val_w_f64(&b, (double)EXACT_TIMER_SET);
    exact_val_w_f64(&b, (double)call_id);
    exact_val_w_f64(&b, tid);
    exact_val_w_f64(&b, (double)(ms / 1000u));
    exact_val_w_f64(&b, (double)((ms % 1000u) * 1000000ULL));
    exact_work_raw(rt, call_id, &b, NULL, 0u, false, NULL);
    exact_buf_free(&b);
}

static void emit_timer_clear(exact_runtime *rt, double tid) {
    exact_buf b; exact_buf_init(&b);
    exact_val_w_list(&b, 2u);
    exact_val_w_f64(&b, (double)EXACT_TIMER_CLEAR);
    exact_val_w_f64(&b, tid);
    exact_work_raw(rt, EXACT_SESSION, &b, NULL, 0u, false, NULL);
    exact_buf_free(&b);
}

static slot_t *take_timer(App *st, double tid) {
    for (slot_t **p = &st->wait; *p; p = &(*p)->next) {
        if ((*p)->timer_id == tid) { slot_t *hit = *p; *p = hit->next; return hit; }
    }
    return NULL;
}

static void on_event(void *raw, exact_runtime *rt, int kind, exact_val_r *r, uint32_t fields, const exact_batch *events) {
    (void)events;
    App *st = (App *)raw;
    if (kind == EXACT_CLOCK && fields == 6u) {
        double ws = 0, wn = 0, ms = 0, mn = 0; uint32_t wc = 0;
        if (!exact_val_r_f64(r, &ws) || !exact_val_r_f64(r, &wn) || !exact_val_r_f64(r, &ms)
            || !exact_val_r_f64(r, &mn) || !exact_val_r_list(r, &wc)) return;
        st->wall_secs = ws;
        st->mono_ms = ms * 1000.0 + mn / 1000000.0;
        for (uint32_t k = 0; k < wc; k++) {
            double word = 0;
            if (!exact_val_r_f64(r, &word)) return;
            if (k == 0) st->entropy0 = word;
        }
    } else if (kind == EXACT_TIMER_FIRED && fields == 2u) {
        double tid = 0;
        if (!exact_val_r_f64(r, &tid)) return;
        slot_t *s = take_timer(st, tid);
        if (!s) return;
        exact_call *call = exact_call_by_id(rt, s->call_id);
        if (call) {
            if (s->kind == 1) {
                char msg[40]; memcpy(msg, "slept:", 6);
                size_t n = exact_fmt_u64_(s->want_ms, msg + 6);
                exact_answer_waitFor(call, (exact_str){ msg, 6u + n });
            } else if (s->kind == 2) {
                emit_timer_clear(rt, s->cancel_id);
                exact_answer_raceTimeout(call, exact_str_lit("timed-out"));
            } else if (s->kind == 3) {
                bool ok = s->start_wall_secs > 1600000000.0 && (st->mono_ms - s->start_mono_ms) >= 9.0;
                exact_answer_checkClock(call, exact_str_from_cstr(ok ? "clock-ok" : "clock-bad"));
            }
        }
        free(s);
    }
}

static void app_open(App *app, exact_runtime *rt) { (void)app; exact_set_event_handler(rt, on_event); }
static void app_close(App *app) {
    while (app->wait) { slot_t *n = app->wait->next; free(app->wait); app->wait = n; }
}

static void waitFor(App *app, exact_call *call, double ms) {
    slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
    s->call_id = exact_call_id(call);
    s->timer_id = ++app->next_timer;
    s->kind = 1;
    s->want_ms = (uint64_t)(ms > 0.0 ? ms : 0.0);
    s->start_mono_ms = app->mono_ms;
    s->next = app->wait;
    app->wait = s;
    emit_timer_set(exact_call_runtime(call), s->call_id, s->timer_id, s->want_ms);
}

static void raceTimeout(App *app, exact_call *call) {
    slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
    s->call_id = exact_call_id(call);
    s->timer_id = ++app->next_timer;
    s->cancel_id = ++app->next_timer;
    s->kind = 2;
    s->next = app->wait;
    app->wait = s;
    emit_timer_set(exact_call_runtime(call), s->call_id, s->timer_id, 50u);
    emit_timer_set(exact_call_runtime(call), s->call_id, s->cancel_id, 5000u);
}

static void checkClock(App *app, exact_call *call) {
    slot_t *s = (slot_t *)calloc(1, sizeof(slot_t));
    s->call_id = exact_call_id(call);
    s->timer_id = ++app->next_timer;
    s->kind = 3;
    s->start_mono_ms = app->mono_ms;
    s->start_wall_secs = app->wall_secs;
    s->next = app->wait;
    app->wait = s;
    emit_timer_set(exact_call_runtime(call), s->call_id, s->timer_id, 10u);
}

EXACT_EXPORT_APP(App, app_open, app_close, waitFor, raceTimeout, checkClock);
