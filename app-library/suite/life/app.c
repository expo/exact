#include "exact_types.h"

typedef struct {
    int life_state;
    double next_req;
    uint64_t wait_call;
    double wait_req;
} App;

static void on_event(void *raw, exact_runtime *rt, int kind, exact_val_r *r, uint32_t fields, const exact_batch *events) {
    (void)events;
    App *st = (App *)raw;
    if (kind == EXACT_LIFE && fields == 3u) {
        double lk = 0, tid = 0;
        if (!exact_val_r_f64(r, &lk) || !exact_val_r_f64(r, &tid)) return;
        if ((int)lk == EXACT_LIFE_FOREGROUND || (int)lk == EXACT_LIFE_BACKGROUND) {
            st->life_state = (int)lk;
        }
    } else if (kind == EXACT_LIFE_TASK_RESULT && fields == 7u) {
        double req = 0, tid = 0; bool ok = false; exact_str code = {0}, msg = {0};
        if (!exact_val_r_f64(r, &req) || !exact_val_r_bool(r, &ok) || !exact_val_r_f64(r, &tid)
            || !exact_val_r_skip(r) || !exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return;
        if (req == st->wait_req && st->wait_call != 0u) {
            exact_call *call = exact_call_by_id(rt, st->wait_call);
            st->wait_call = 0u;
            if (!call) return;
            if (ok && tid > 0.0) {
                exact_buf b; exact_buf_init(&b);
                exact_val_w_list(&b, 2u);
                exact_val_w_f64(&b, (double)EXACT_LIFE_END_TASK);
                exact_val_w_f64(&b, tid);
                exact_work_raw(rt, EXACT_SESSION, &b, NULL, 0u, false, NULL);
                exact_buf_free(&b);
                exact_answer_probeBgTask(call, exact_str_lit("life-ok"));
            } else if (!ok && exact_str_eq_cstr(code, "E_UNSUPPORTED")) {
                exact_answer_probeBgTask(call, exact_str_lit("life-ok"));
            } else {
                exact_fail_str(call, code, msg);
            }
        }
    }
}

static void app_open(App *app, exact_runtime *rt) {
    app->life_state = EXACT_LIFE_FOREGROUND;
    exact_set_event_handler(rt, on_event);
}

static void lifeStatus(App *app, exact_call *call) {
    const char *txt = app->life_state == EXACT_LIFE_BACKGROUND ? "background" : "foreground";
    exact_answer_lifeStatus(call, exact_str_from_cstr(txt));
}

static void probeBgTask(App *app, exact_call *call) {
    app->wait_call = exact_call_id(call);
    app->wait_req = ++app->next_req;
    exact_buf b; exact_buf_init(&b);
    exact_val_w_list(&b, 4u);
    exact_val_w_f64(&b, (double)EXACT_LIFE_BEGIN_TASK);
    exact_val_w_f64(&b, (double)app->wait_call);
    exact_val_w_f64(&b, app->wait_req);
    exact_val_w_cstr(&b, "flush");
    exact_work_raw(exact_call_runtime(call), app->wait_call, &b, NULL, 0u, false, NULL);
    exact_buf_free(&b);
}

EXACT_EXPORT_APP(App, app_open, NULL, lifeStatus, probeBgTask);
