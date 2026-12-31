#include "exact_types.h"

static const uint8_t PAYLOAD[] = "from-files";

typedef struct {
    double next_req;
    uint64_t wait_call;
    double wait_req;
    int wait_op;
} App;

static void emit_file(exact_runtime *rt, App *st, int action, const char *arg, const uint8_t *data, size_t dlen) {
    st->wait_req = ++st->next_req;
    exact_buf pfx, sfx;
    exact_buf_init(&pfx); exact_buf_init(&sfx);
    exact_val_w_list(&pfx, 7u);
    exact_val_w_f64(&pfx, (double)EXACT_FILE);
    exact_val_w_f64(&pfx, (double)st->wait_call);
    exact_val_w_f64(&pfx, st->wait_req);
    exact_val_w_f64(&pfx, (double)action);
    exact_val_w_cstr(&pfx, arg);
    if (!data) {
        exact_val_w_none(&pfx);
        exact_val_w_unit(&pfx);
        exact_work_raw(rt, st->wait_call, &pfx, NULL, 0u, false, NULL);
    } else {
        exact_val_w_unit(&sfx);
        exact_work_raw(rt, st->wait_call, &pfx, data, dlen, true, &sfx);
    }
    exact_buf_free(&pfx); exact_buf_free(&sfx);
}

static void on_event(void *raw, exact_runtime *rt, int kind, exact_val_r *r, uint32_t fields, const exact_batch *events) {
    App *st = (App *)raw;
    if (kind != EXACT_FILE_RESULT || fields != 7u) return;
    double req = 0, place = 0; bool ok = false, has_data = false;
    if (!exact_val_r_f64(r, &req) || !exact_val_r_bool(r, &ok) || !exact_val_r_opt_tag(r, &has_data)) return;
    if (has_data && !exact_val_r_f64(r, &place)) return;
    if (req != st->wait_req || st->wait_call == 0u) return;
    exact_call *call = exact_call_by_id(rt, st->wait_call);
    st->wait_call = 0u;
    if (!call) return;

    if (!ok) {
        if (!exact_val_r_skip(r)) return;
        exact_str code = {0}, msg = {0};
        if (exact_val_r_str(r, &code) && exact_val_r_str(r, &msg)) exact_fail_str(call, code, msg);
        return;
    }
    if (st->wait_op == 1) {
        exact_answer_fileOp(call, exact_str_lit("wrote"));
    } else if (st->wait_op == 2) {
        bool found = false;
        if (!exact_val_r_bool(r, &found)) return;
        if (!found || !has_data) {
            exact_answer_fileOp(call, exact_str_lit("missing"));
        } else {
            exact_bytes b = exact_view_bytes(rt, &events->views[(size_t)place]);
            exact_answer_fileOp(call, exact_str_from_bytes(b));
        }
    } else if (st->wait_op == 3) {
        uint32_t n = 0;
        if (!exact_val_r_list(r, &n)) return;
        exact_str first = exact_str_lit("");
        for (uint32_t k = 0; k < n; k++) {
            exact_str s = {0};
            if (!exact_val_r_str(r, &s)) return;
            if (k == 0) first = s;
        }
        exact_answer_fileOp(call, first);
    } else {
        exact_answer_fileOp(call, exact_str_lit("removed"));
    }
}

static void app_open(App *app, exact_runtime *rt) { (void)app; exact_set_event_handler(rt, on_event); }

static void fileOp(App *app, exact_call *call, exact_str op) {
    exact_runtime *rt = exact_call_runtime(call);
    app->wait_call = exact_call_id(call);
    if (exact_str_eq_cstr(op, "write")) {
        app->wait_op = 1; emit_file(rt, app, EXACT_FILE_PRIVATE_WRITE, "notes/hello.txt", PAYLOAD, 10u);
    } else if (exact_str_eq_cstr(op, "read")) {
        app->wait_op = 2; emit_file(rt, app, EXACT_FILE_PRIVATE_READ, "notes/hello.txt", NULL, 0u);
    } else if (exact_str_eq_cstr(op, "list")) {
        app->wait_op = 3; emit_file(rt, app, EXACT_FILE_PRIVATE_LIST, "notes", NULL, 0u);
    } else {
        app->wait_op = 4; emit_file(rt, app, EXACT_FILE_PRIVATE_REMOVE, "notes/hello.txt", NULL, 0u);
    }
}

EXACT_EXPORT_APP(App, app_open, NULL, fileOp);
