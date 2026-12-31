#include "exact_types.h"

static const uint8_t BG_DONE[] = "bg-done";

typedef struct {
    double next_req;
    uint64_t call_id;
    double req_id;
    int step; /* 1=avail, 2=register, 3=read, 4=unregister, 5=bg_write */
    char lifetime[32];
    size_t lifetime_len;
} App;

static void emit_bg(exact_runtime *rt, App *st, int action, const char *task_id, const exact_buf *extra) {
    st->req_id = ++st->next_req;
    exact_buf b; exact_buf_init(&b);
    exact_val_w_list(&b, 6u);
    exact_val_w_f64(&b, (double)EXACT_BG);
    exact_val_w_f64(&b, (double)st->call_id);
    exact_val_w_f64(&b, st->req_id);
    exact_val_w_f64(&b, (double)action);
    exact_val_w_cstr(&b, task_id);
    if (extra) exact_buf_append(&b, extra->data, extra->len);
    else exact_val_w_unit(&b);
    exact_work_raw(rt, st->call_id, &b, NULL, 0u, false, NULL);
    exact_buf_free(&b);
}

static void on_event(void *raw, exact_runtime *rt, int kind, exact_val_r *r, uint32_t fields, const exact_batch *events) {
    App *st = (App *)raw;
    if (kind == EXACT_BG_RESULT && fields == 6u) {
        double req = 0; bool ok = false;
        if (!exact_val_r_f64(r, &req) || !exact_val_r_bool(r, &ok)) return;
        if (req != st->req_id || st->call_id == 0u) return;
        exact_call *call = exact_call_by_id(rt, st->call_id);
        if (!call) { st->call_id = 0u; return; }
        if (ok && st->step == 1) {
            uint32_t n = 0; exact_str lt = {0};
            if (!exact_val_r_list(r, &n) || n != 2u || !exact_val_r_str(r, &lt)) return;
            st->lifetime_len = lt.len < sizeof(st->lifetime) ? lt.len : sizeof(st->lifetime) - 1u;
            memcpy(st->lifetime, lt.data, st->lifetime_len);
            st->step = 2;
            exact_buf ex; exact_buf_init(&ex);
            exact_val_w_list(&ex, 5u);
            exact_val_w_cstr(&ex, "refresh");
            exact_val_w_cstr(&ex, "bgTick");
            exact_val_w_some(&ex); exact_val_w_f64(&ex, 5000.0);
            exact_val_w_bool(&ex, true);
            exact_val_w_bool(&ex, false);
            emit_bg(rt, st, EXACT_BG_REGISTER, "sync", &ex);
            exact_buf_free(&ex);
            return;
        }
        if (!exact_val_r_skip(r)) return;
        exact_str code = {0}, msg = {0};
        if (!exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return;
        st->call_id = 0u;
        if (!ok) {
            exact_fail_str(call, code, msg);
        } else if (st->step == 2) {
            char out[64]; memcpy(out, "scheduled:", 10);
            memcpy(out + 10, st->lifetime, st->lifetime_len);
            exact_answer_scheduleWork(call, (exact_str){ out, 10u + st->lifetime_len });
        } else {
            exact_answer_cancelWork(call, exact_str_lit("cancelled"));
        }
    } else if (kind == EXACT_FILE_RESULT && fields == 7u) {
        double req = 0, place = 0; bool ok = false, has_data = false;
        if (!exact_val_r_f64(r, &req) || !exact_val_r_bool(r, &ok) || !exact_val_r_opt_tag(r, &has_data)) return;
        if (has_data && !exact_val_r_f64(r, &place)) return;
        size_t meta_pos = r->pos;
        if (req != st->req_id || st->call_id == 0u) return;
        exact_call *call = exact_call_by_id(rt, st->call_id);
        st->call_id = 0u;
        if (!call) return;
        if (st->step == 3) {
            bool found = ok && meta_pos + 1u < r->len && r->data[meta_pos] == EXACT_BOOL && r->data[meta_pos + 1u] != 0u;
            if (found && has_data) {
                exact_bytes b = exact_view_bytes(rt, &events->views[(size_t)place]);
                exact_answer_readWork(call, exact_str_from_bytes(b));
            } else {
                exact_answer_readWork(call, exact_str_lit("pending"));
            }
        } else if (st->step == 5) {
            exact_answer_bgTick(call, exact_str_lit("done"));
        }
    }
}

static void app_open(App *app, exact_runtime *rt) { (void)app; exact_set_event_handler(rt, on_event); }

static void scheduleWork(App *app, exact_call *call) {
    app->call_id = exact_call_id(call); app->step = 1;
    emit_bg(exact_call_runtime(call), app, EXACT_BG_AVAILABILITY, "", NULL);
}

static void readWork(App *app, exact_call *call) {
    app->call_id = exact_call_id(call); app->step = 3; app->req_id = ++app->next_req;
    exact_buf b; exact_buf_init(&b);
    exact_val_w_list(&b, 7u); exact_val_w_f64(&b, (double)EXACT_FILE);
    exact_val_w_f64(&b, (double)app->call_id); exact_val_w_f64(&b, app->req_id);
    exact_val_w_f64(&b, (double)EXACT_FILE_PRIVATE_READ); exact_val_w_cstr(&b, "bg-status.txt");
    exact_val_w_none(&b); exact_val_w_unit(&b);
    exact_work_raw(exact_call_runtime(call), app->call_id, &b, NULL, 0u, false, NULL);
    exact_buf_free(&b);
}

static void cancelWork(App *app, exact_call *call) {
    app->call_id = exact_call_id(call); app->step = 4;
    emit_bg(exact_call_runtime(call), app, EXACT_BG_UNREGISTER, "sync", NULL);
}

static void bgTick(App *app, exact_call *call) {
    app->call_id = exact_call_id(call); app->step = 5; app->req_id = ++app->next_req;
    exact_buf pfx, sfx; exact_buf_init(&pfx); exact_buf_init(&sfx);
    exact_val_w_list(&pfx, 7u); exact_val_w_f64(&pfx, (double)EXACT_FILE);
    exact_val_w_f64(&pfx, (double)app->call_id); exact_val_w_f64(&pfx, app->req_id);
    exact_val_w_f64(&pfx, (double)EXACT_FILE_PRIVATE_WRITE); exact_val_w_cstr(&pfx, "bg-status.txt");
    exact_val_w_unit(&sfx);
    exact_work_raw(exact_call_runtime(call), app->call_id, &pfx, BG_DONE, 7u, true, &sfx);
    exact_buf_free(&pfx); exact_buf_free(&sfx);
}

EXACT_EXPORT_APP(App, app_open, NULL, scheduleWork, readWork, cancelWork, bgTick);
