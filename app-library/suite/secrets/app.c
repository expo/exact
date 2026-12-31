#include "exact_types.h"

typedef struct {
    double next_req;
    uint64_t call_id;
    double req_id;
    int step;
    uint8_t pub1[65], pub2[65], shared1[32];
    size_t pub1_len, pub2_len, shared1_len;
} App;

static void emit_secret(exact_runtime *rt, App *st, int action, const char *key, const uint8_t *data, size_t dlen) {
    st->req_id = ++st->next_req;
    exact_buf pfx, sfx;
    exact_buf_init(&pfx); exact_buf_init(&sfx);
    exact_val_w_list(&pfx, 7u);
    exact_val_w_f64(&pfx, (double)EXACT_SECRET);
    exact_val_w_f64(&pfx, (double)st->call_id);
    exact_val_w_f64(&pfx, st->req_id);
    exact_val_w_f64(&pfx, (double)action);
    exact_val_w_cstr(&pfx, key);
    if (!data) {
        exact_val_w_none(&pfx);
        exact_val_w_list(&pfx, 0u);
        exact_work_raw(rt, st->call_id, &pfx, NULL, 0u, false, NULL);
    } else {
        exact_val_w_list(&sfx, 0u);
        exact_work_raw(rt, st->call_id, &pfx, data, dlen, true, &sfx);
    }
    exact_buf_free(&pfx); exact_buf_free(&sfx);
}

static void on_event(void *raw, exact_runtime *rt, int kind, exact_val_r *r, uint32_t fields, const exact_batch *events) {
    App *st = (App *)raw;
    if (kind != EXACT_SECRET_RESULT || fields != 7u) return;
    double req = 0, place = 0; bool ok = false, has_data = false;
    if (!exact_val_r_f64(r, &req) || !exact_val_r_bool(r, &ok) || !exact_val_r_opt_tag(r, &has_data)) return;
    if (has_data && !exact_val_r_f64(r, &place)) return;
    size_t meta_pos = r->pos;
    if (!exact_val_r_skip(r)) return;
    exact_str code = {0}, msg = {0};
    if (!exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return;
    if (req != st->req_id || st->call_id == 0u) return;
    exact_call *call = exact_call_by_id(rt, st->call_id);
    if (!call) { st->call_id = 0u; return; }

    if (st->step == 4) {
        bool denied = !ok && exact_str_eq_cstr(code, "E_DENIED");
        st->call_id = 0u;
        exact_answer_secretOp(call, exact_str_from_cstr(denied ? "denied" : "unexpected"));
        return;
    }
    if (!ok) {
        st->call_id = 0u;
        exact_fail_str(call, code, msg);
        return;
    }
    exact_bytes db = has_data ? exact_view_bytes(rt, &events->views[(size_t)place]) : (exact_bytes){ NULL, 0u };

    if (st->step == 1) {
        bool found = (meta_pos + 1u < r->len && r->data[meta_pos] == EXACT_BOOL && r->data[meta_pos + 1u] != 0u);
        st->call_id = 0u;
        exact_answer_secretOp(call, found ? exact_str_from_bytes(db) : exact_str_lit("missing"));
    } else if (st->step == 2) {
        st->step = 3;
        emit_secret(rt, st, EXACT_SECRET_READ, "token", NULL, 0u);
    } else if (st->step == 3) {
        char out[40]; memcpy(out, "big:", 4);
        size_t n = exact_fmt_u64_(db.length, out + 4);
        st->call_id = 0u;
        exact_answer_secretOp(call, (exact_str){ out, 4u + n });
    } else if (st->step == 5) {
        st->call_id = 0u;
        exact_answer_secretOp(call, exact_str_lit("saved"));
    } else if (st->step == 6) {
        st->call_id = 0u;
        exact_answer_secretOp(call, exact_str_lit("deleted"));
    } else if (st->step == 10) {
        st->pub1_len = db.length <= 65u ? db.length : 0u;
        if (st->pub1_len) memcpy(st->pub1, db.data, st->pub1_len);
        st->step = 11; emit_secret(rt, st, EXACT_SECRET_KEY_MAKE, "hw_peer", NULL, 0u);
    } else if (st->step == 11) {
        st->pub2_len = db.length <= 65u ? db.length : 0u;
        if (st->pub2_len) memcpy(st->pub2, db.data, st->pub2_len);
        st->step = 12; emit_secret(rt, st, EXACT_SECRET_KEY_SIGN, "hw_key", (const uint8_t *)"challenge", 9u);
    } else if (st->step == 12) {
        st->step = 13; emit_secret(rt, st, EXACT_SECRET_KEY_AGREE, "hw_key", st->pub2, st->pub2_len);
    } else if (st->step == 13) {
        st->shared1_len = db.length <= 32u ? db.length : 0u;
        if (st->shared1_len) memcpy(st->shared1, db.data, st->shared1_len);
        st->step = 14; emit_secret(rt, st, EXACT_SECRET_KEY_AGREE, "hw_peer", st->pub1, st->pub1_len);
    } else if (st->step == 14) {
        bool match = st->pub1_len == 65u && st->shared1_len == 32u && db.length == 32u
            && memcmp(st->shared1, db.data, 32u) == 0;
        st->step = match ? 15 : 99;
        emit_secret(rt, st, EXACT_SECRET_KEY_DELETE, "hw_key", NULL, 0u);
    } else if (st->step == 15) {
        st->step = 16; emit_secret(rt, st, EXACT_SECRET_KEY_PUBLIC, "hw_key", NULL, 0u);
    } else if (st->step == 16) {
        bool gone = meta_pos < r->len && r->data[meta_pos] == EXACT_NONE;
        st->call_id = 0u;
        exact_answer_secretOp(call, exact_str_from_cstr(gone ? "keys-ok" : "keys-bad"));
    } else {
        st->call_id = 0u;
        exact_answer_secretOp(call, exact_str_lit("keys-bad"));
    }
}

static void app_open(App *app, exact_runtime *rt) { (void)app; exact_set_event_handler(rt, on_event); }

static void secretOp(App *app, exact_call *call, exact_str op) {
    exact_runtime *rt = exact_call_runtime(call);
    app->call_id = exact_call_id(call);
    if (exact_str_eq_cstr(op, "read")) {
        app->step = 1; emit_secret(rt, app, EXACT_SECRET_READ, "token", NULL, 0u);
    } else if (exact_str_eq_cstr(op, "big")) {
        app->step = 2;
        size_t blen = 72u * 1024u;
        uint8_t *big = (uint8_t *)malloc(blen); memset(big, 'K', blen);
        emit_secret(rt, app, EXACT_SECRET_WRITE, "token", big, blen);
        free(big);
    } else if (exact_str_eq_cstr(op, "denied")) {
        app->step = 4; emit_secret(rt, app, EXACT_SECRET_READ, "ungranted", NULL, 0u);
    } else if (exact_str_eq_cstr(op, "save")) {
        app->step = 5; emit_secret(rt, app, EXACT_SECRET_WRITE, "token", (const uint8_t *)"after-reload", 12u);
    } else if (exact_str_eq_cstr(op, "delete")) {
        app->step = 6; emit_secret(rt, app, EXACT_SECRET_DELETE, "token", NULL, 0u);
    } else {
        app->step = 10; emit_secret(rt, app, EXACT_SECRET_KEY_MAKE, "hw_key", NULL, 0u);
    }
}

EXACT_EXPORT_APP(App, app_open, NULL, secretOp);
