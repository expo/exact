/* C11 host bridge for Laser S compiled app code (`app.lsr`) built on `exact_app.h` and
 * `exact_schema_json.h` (LLP 1279 D1, D4, D6).
 *
 * Included by generated `exact_laser_bridge.c` BEFORE `laser_out.c`, setting `STOPPED`, `AGAIN`,
 * and `GIVE_BACK` so Laser S lists allocate through `exact_app.h` on native and freestanding
 * wasm32, and Laser S stops unwind cleanly to the turn/direct boundary on native hosts. */
#ifndef EXACT_LASER_BRIDGE_H
#define EXACT_LASER_BRIDGE_H

#include "exact_app.h"
#include "exact_schema_json.h"
#include <stddef.h>
#include <stdint.h>

#ifndef __wasm__
#include <setjmp.h>
static _Thread_local sigjmp_buf *exact_lsr_jmp_ = NULL;
static _Thread_local bool exact_lsr_trapped_ = false;
static inline _Noreturn void exact_lsr_stopped_(int code) {
    (void)code;
    if (exact_lsr_jmp_) {
        exact_lsr_trapped_ = true;
        siglongjmp(*exact_lsr_jmp_, 1);
    }
    abort();
}
#define STOPPED(code) exact_lsr_stopped_(code)
#else
#define STOPPED(code) ((void)(code), __builtin_trap())
#endif

#define AGAIN(p, bytes) realloc((p), (bytes))
#define GIVE_BACK(p) free((p))

/* Generated schema table accessor in `exact_laser_bridge.c` for strict RFC 8259 JSON. */
static const exact_sch_table *exact_lsr_schema_ptr_(void);

/* Per-turn / per-call runtime context pointer for the currently executing Laser S call.
 * Always single-threaded per turn; restored before leaving every turn or direct entry. */
typedef struct exact_lsr_res_ {
    bool ok;
    exact_buf data;
} exact_lsr_res_;

typedef struct exact_lsr_cb_ {
    exact_runtime *rt;
    uint64_t tag;
    uint64_t ctx;
    bool is_spawn;
} exact_lsr_cb_;

typedef struct exact_lsr_http_builder_ {
    exact_http_req req;
    exact_buf method_buf;
    exact_buf url_buf;
    exact_buf body_buf;
    char **hdr_names;
    char **hdr_vals;
    size_t hdr_count;
    size_t hdr_cap;
} exact_lsr_http_builder_;

typedef struct exact_lsr_view_slot_ {
    exact_runtime *rt;
    uint64_t turn_seq;
    exact_view view;
    const uint8_t *base;
    exact_slab_header hdr;
    bool opened;
} exact_lsr_view_slot_;

static void exact_lsr_dispatch_http_(
    void *app_box, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint64_t rep_h, uint32_t status, bool ok
);
static void exact_lsr_dispatch_drop_(void *app_box, uint64_t tag, uint64_t ctx);
static void exact_lsr_dispatch_kept_(
    void *app_box, uint64_t call_h, uint64_t tag, uint64_t ctx, uint64_t kept_h
);

/* --- Call & runtime handle helpers --- */
void exact_lsr_answer_raw(uint64_t call_h, const uint8_t *pv, uint32_t n_pv) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_answer_encoded_(call, pv, n_pv);
}

void exact_lsr_fail_raw(
    uint64_t call_h, const uint8_t *code, uint32_t n_code, const uint8_t *msg, uint32_t n_msg
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_str c = { (const char *)code, n_code };
    exact_str m = { (const char *)msg, n_msg };
    exact_fail_str(call, c, m);
}

bool exact_lsr_after_failure(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    return call ? exact_after_failure(exact_call_runtime(call)) : false;
}

void exact_lsr_reopen(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_reopen(exact_call_runtime(call));
}

static void exact_lsr_drop_cb_(void *raw) {
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)raw;
    if (!cb) return;
    if (cb->rt && cb->rt->app) {
        exact_lsr_dispatch_drop_(cb->rt->app, cb->tag, cb->ctx);
    }
    free(cb);
}

void exact_lsr_call_on_drop(uint64_t call_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)calloc(1, sizeof(exact_lsr_cb_));
    if (!cb) return;
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_call_on_drop(call, exact_lsr_drop_cb_, cb);
}

/* --- HTTP request builder, send, spawn, and reply accessors --- */
static char *exact_lsr_dup_cstr_(const uint8_t *data, uint32_t len) {
    char *s = (char *)malloc((size_t)len + 1u);
    if (!s) abort();
    if (len > 0) memcpy(s, data, len);
    s[len] = '\0';
    return s;
}

static void exact_lsr_http_free_(exact_lsr_http_builder_ *b) {
    if (!b) return;
    exact_buf_free(&b->method_buf);
    exact_buf_free(&b->url_buf);
    exact_buf_free(&b->body_buf);
    for (size_t i = 0; i < b->hdr_count; i++) {
        free(b->hdr_names[i]);
        free(b->hdr_vals[i]);
    }
    free(b->hdr_names);
    free(b->hdr_vals);
    free(b);
}

uint64_t exact_lsr_http_new(
    const uint8_t *method, uint32_t n_method, const uint8_t *url, uint32_t n_url
) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)calloc(1, sizeof(*b));
    if (!b) abort();
    exact_buf_init(&b->method_buf);
    exact_buf_append(&b->method_buf, method, n_method);
    exact_buf_push(&b->method_buf, 0);
    exact_buf_init(&b->url_buf);
    exact_buf_append(&b->url_buf, url, n_url);
    exact_buf_push(&b->url_buf, 0);
    exact_buf_init(&b->body_buf);
    b->req = exact_http_request((const char *)b->method_buf.data, (const char *)b->url_buf.data);
    return (uint64_t)(uintptr_t)b;
}

void exact_lsr_http_header(
    uint64_t req_h, const uint8_t *name, uint32_t n_name, const uint8_t *val, uint32_t n_val
) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (b->hdr_count == b->hdr_cap) {
        size_t next = b->hdr_cap ? b->hdr_cap * 2u : 4u;
        b->hdr_names = (char **)realloc(b->hdr_names, next * sizeof(char *));
        b->hdr_vals = (char **)realloc(b->hdr_vals, next * sizeof(char *));
        b->hdr_cap = next;
    }
    char *k = exact_lsr_dup_cstr_(name, n_name);
    char *v = exact_lsr_dup_cstr_(val, n_val);
    b->hdr_names[b->hdr_count] = k;
    b->hdr_vals[b->hdr_count] = v;
    b->hdr_count++;
    exact_http_header(&b->req, k, v);
}

void exact_lsr_http_bearer(uint64_t req_h, const uint8_t *tok, uint32_t n_tok) {
    exact_buf v;
    exact_buf_init(&v);
    exact_buf_cstr(&v, "Bearer ");
    exact_buf_append(&v, tok, n_tok);
    exact_lsr_http_header(req_h, (const uint8_t *)"Authorization", 13u, v.data, (uint32_t)v.len);
    exact_buf_free(&v);
}

void exact_lsr_http_body(uint64_t req_h, const uint8_t *data, uint32_t n_data) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    b->body_buf.len = 0;
    exact_buf_append(&b->body_buf, data, n_data);
    exact_http_body(&b->req, b->body_buf.data, b->body_buf.len);
}

void exact_lsr_http_json_bytes(uint64_t req_h, const uint8_t *data, uint32_t n_data) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    b->body_buf.len = 0;
    exact_buf_append(&b->body_buf, data, n_data);
    exact_http_json_bytes(&b->req, b->body_buf.data, b->body_buf.len);
}

void exact_lsr_http_timeout(uint64_t req_h, uint64_t ms) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (b) exact_http_timeout_ms(&b->req, ms);
}

void exact_lsr_http_no_timeout(uint64_t req_h) {
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (b) exact_http_no_timeout(&b->req);
}

static void exact_lsr_on_http_reply_(exact_call *call, const exact_http_reply *reply, void *raw) {
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag;
    uint64_t ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_lsr_dispatch_http_(
        rt->app,
        (uint64_t)(uintptr_t)call,
        tag,
        ctx,
        (uint64_t)(uintptr_t)reply,
        reply ? (uint32_t)reply->status : 0u,
        reply ? reply->ok : false
    );
}

void exact_lsr_http_send(uint64_t call_h, uint64_t req_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (!call) { exact_lsr_http_free_(b); return; }
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_http_send_with_drop(call, &b->req, exact_lsr_on_http_reply_, exact_lsr_drop_cb_, cb);
    exact_lsr_http_free_(b);
}

void exact_lsr_http_spawn(uint64_t call_h, uint64_t req_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_lsr_http_builder_ *b = (exact_lsr_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (!call) { exact_lsr_http_free_(b); return; }
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    cb->is_spawn = true;
    exact_http_spawn(exact_call_runtime(call), &b->req, exact_lsr_on_http_reply_, exact_lsr_drop_cb_, cb);
    exact_lsr_http_free_(b);
}

uint32_t exact_lsr_reply_body_len(uint64_t rep_h) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    return r ? (uint32_t)r->body.length : 0u;
}

void exact_lsr_reply_body_copy(uint64_t rep_h, uint8_t *dst, uint32_t n_dst) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (r && r->body.data && n_dst > 0 && n_dst <= r->body.length) {
        memcpy(dst, r->body.data, n_dst);
    }
}

uint32_t exact_lsr_reply_header_len(uint64_t rep_h, const uint8_t *name, uint32_t n_name) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (!r) return 0u;
    char *k = exact_lsr_dup_cstr_(name, n_name);
    exact_str v = exact_http_reply_header(r, k);
    free(k);
    return (uint32_t)v.len;
}

void exact_lsr_reply_header_copy(
    uint64_t rep_h, const uint8_t *name, uint32_t n_name, uint8_t *dst, uint32_t n_dst
) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (!r || n_dst == 0) return;
    char *k = exact_lsr_dup_cstr_(name, n_name);
    exact_str v = exact_http_reply_header(r, k);
    free(k);
    if (v.data && n_dst <= v.len) memcpy(dst, v.data, n_dst);
}

uint32_t exact_lsr_reply_error_len(uint64_t rep_h) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    return r ? (uint32_t)r->error.len : 0u;
}

void exact_lsr_reply_error_copy(uint64_t rep_h, uint8_t *dst, uint32_t n_dst) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (r && r->error.data && n_dst > 0 && n_dst <= r->error.len) {
        memcpy(dst, r->error.data, n_dst);
    }
}

/* --- IBSL v1 zero-copy slab views & kept handles --- */
uint32_t exact_lsr_slab_open(
    uint64_t view_h, uint64_t schema_id, uint32_t stride, bool need_null_mask
) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot) return 0xffffffffu;
    if (slot->rt && slot->turn_seq != slot->rt->turn_seq) return 0xffffffffu;
    if (!slot->opened) {
        const uint8_t *data = slot->view.bytes.data;
        size_t len = slot->view.bytes.length;
#ifdef __wasm__
        if (slot->rt && len > 0) {
            uint8_t *copy = (uint8_t *)exact_arena_alloc(slot->rt, len);
            if (!copy || exact_wasm_read(slot->view.handle, 0u, len, copy) != 0) return 0xffffffffu;
            data = copy;
        }
#endif
        if (!exact_slab_header_open(data, len, len, schema_id, stride, need_null_mask, &slot->hdr)) {
            return 0xffffffffu;
        }
        slot->base = data;
        slot->opened = true;
    }
    return (uint32_t)slot->hdr.row_count;
}

uint64_t exact_lsr_slab_open_bytes(
    const uint8_t *data, uint32_t n_data, uint64_t schema_id, uint32_t stride, bool need_null_mask
) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)calloc(1, sizeof(*slot));
    if (!slot) return 0u;
    uint8_t *copy = n_data ? (uint8_t *)malloc(n_data) : NULL;
    if (n_data && !copy) { free(slot); return 0u; }
    if (n_data) memcpy(copy, data, n_data);
    if (!exact_slab_header_open(copy, n_data, n_data, schema_id, stride, need_null_mask, &slot->hdr)) {
        free(copy);
        free(slot);
        return 0u;
    }
    slot->view.bytes.data = copy;
    slot->view.bytes.length = n_data;
    slot->base = copy;
    slot->opened = true;
    return (uint64_t)(uintptr_t)slot;
}

void exact_lsr_slab_close_bytes(uint64_t view_h) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot) return;
    free((void *)slot->view.bytes.data);
    free(slot);
}

uint32_t exact_lsr_slab_count(uint64_t view_h) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    return (slot && slot->opened) ? (uint32_t)slot->hdr.row_count : 0u;
}

static inline const uint8_t *exact_lsr_row_ptr_(
    const exact_lsr_view_slot_ *slot, uint32_t row, uint32_t stride
) {
    return slot->base + slot->hdr.rows_offset + (size_t)row * (size_t)stride;
}

double exact_lsr_slab_f64(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return 0.0;
    return exact_slab_f64(exact_lsr_row_ptr_(slot, row, stride), offset);
}

bool exact_lsr_slab_bool(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return false;
    return exact_slab_bool(exact_lsr_row_ptr_(slot, row, stride), offset);
}

bool exact_lsr_slab_is_null(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t field_idx) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return true;
    return exact_slab_is_null(exact_lsr_row_ptr_(slot, row, stride), field_idx);
}

uint32_t exact_lsr_slab_str_len(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return 0u;
    exact_str s = exact_slab_str(
        exact_lsr_row_ptr_(slot, row, stride),
        slot->base + slot->hdr.pool_offset,
        slot->hdr.pool_end - slot->hdr.pool_offset,
        offset
    );
    return (uint32_t)s.len;
}

void exact_lsr_slab_str_copy(
    uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset, uint8_t *dst, uint32_t n_dst
) {
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count || n_dst == 0) return;
    exact_str s = exact_slab_str(
        exact_lsr_row_ptr_(slot, row, stride),
        slot->base + slot->hdr.pool_offset,
        slot->hdr.pool_end - slot->hdr.pool_offset,
        offset
    );
    if (s.data && n_dst <= s.len) memcpy(dst, s.data, n_dst);
}

typedef struct exact_lsr_kept_box_ {
    exact_kept *kept;
    exact_lsr_view_slot_ slot;
} exact_lsr_kept_box_;

static void exact_lsr_on_kept_(exact_call *call, exact_kept *kept, void *raw) {
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag;
    uint64_t ctx = cb->ctx;
    free(cb);
    uint64_t box_h = 0u;
    if (kept) {
        exact_lsr_kept_box_ *box = (exact_lsr_kept_box_ *)calloc(1, sizeof(*box));
        box->kept = kept;
        box->slot.view.handle = kept->handle;
        box->slot.view.bytes = exact_kept_bytes(kept);
        box_h = (uint64_t)(uintptr_t)box;
    }
    if (rt && rt->app) {
        exact_lsr_dispatch_kept_(rt->app, (uint64_t)(uintptr_t)call, tag, ctx, box_h);
    } else if (box_h) {
        exact_lsr_kept_box_ *box = (exact_lsr_kept_box_ *)(uintptr_t)box_h;
        exact_kept_release(box->kept);
        free(box);
    }
}

void exact_lsr_slab_keep(uint64_t call_h, uint64_t view_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_lsr_view_slot_ *slot = (exact_lsr_view_slot_ *)(uintptr_t)view_h;
    if (!call || !slot) return;
    exact_lsr_cb_ *cb = (exact_lsr_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_table tbl = { slot->rt, slot->turn_seq, slot->view };
    exact_table_keep(call, tbl, exact_lsr_on_kept_, exact_lsr_drop_cb_, cb);
}

uint64_t exact_lsr_kept_view(uint64_t kept_h) {
    exact_lsr_kept_box_ *box = (exact_lsr_kept_box_ *)(uintptr_t)kept_h;
    return box ? (uint64_t)(uintptr_t)&box->slot : 0u;
}

void exact_lsr_kept_release(uint64_t kept_h) {
    exact_lsr_kept_box_ *box = (exact_lsr_kept_box_ *)(uintptr_t)kept_h;
    if (!box) return;
    exact_kept_release(box->kept);
    free(box);
}

/* --- Strict RFC 8259 JSON encode/decode over `exact_schema_json.h` --- */
#ifndef __wasm__
static _Thread_local char exact_lsr_last_err_[512];
static _Thread_local uint32_t exact_lsr_last_err_n_ = 0u;
#else
static char exact_lsr_last_err_[512];
static uint32_t exact_lsr_last_err_n_ = 0u;
#endif

static void exact_lsr_set_last_err_(const exact_buf *err) {
    uint32_t n = (uint32_t)err->len;
    if (n >= sizeof(exact_lsr_last_err_)) n = (uint32_t)(sizeof(exact_lsr_last_err_) - 1u);
    if (n > 0) memcpy(exact_lsr_last_err_, err->data, n);
    exact_lsr_last_err_[n] = '\0';
    exact_lsr_last_err_n_ = n;
}

uint32_t exact_lsr_last_err_len(void) { return exact_lsr_last_err_n_; }

void exact_lsr_last_err_copy(uint8_t *dst, uint32_t n_dst) {
    if (n_dst > 0 && n_dst <= exact_lsr_last_err_n_) {
        memcpy(dst, exact_lsr_last_err_, n_dst);
    }
}

uint64_t exact_lsr_json_decode(uint32_t type_id, const uint8_t *data, uint32_t n_data) {
    exact_lsr_res_ *res = (exact_lsr_res_ *)calloc(1, sizeof(*res));
    if (!res) abort();
    exact_buf pv, err;
    exact_buf_init(&pv);
    exact_buf_init(&err);
    if (exact_schema_json_to_pv(exact_lsr_schema_ptr_(), type_id, data, n_data, &pv, &err)) {
        res->ok = true;
        res->data = pv;
        exact_buf_free(&err);
    } else {
        exact_lsr_set_last_err_(&err);
        res->ok = false;
        res->data = err;
        exact_buf_free(&pv);
    }
    return (uint64_t)(uintptr_t)res;
}

uint64_t exact_lsr_json_encode(uint32_t type_id, const uint8_t *pv, uint32_t n_pv) {
    exact_lsr_res_ *res = (exact_lsr_res_ *)calloc(1, sizeof(*res));
    if (!res) abort();
    exact_buf js, err;
    exact_buf_init(&js);
    exact_buf_init(&err);
    if (exact_schema_pv_to_json(exact_lsr_schema_ptr_(), type_id, pv, n_pv, &js, &err)) {
        res->ok = true;
        res->data = js;
        exact_buf_free(&err);
    } else {
        exact_lsr_set_last_err_(&err);
        res->ok = false;
        res->data = err;
        exact_buf_free(&js);
    }
    return (uint64_t)(uintptr_t)res;
}

bool exact_lsr_res_ok(uint64_t res_h) {
    exact_lsr_res_ *r = (exact_lsr_res_ *)(uintptr_t)res_h;
    return r ? r->ok : false;
}

uint32_t exact_lsr_res_len(uint64_t res_h) {
    exact_lsr_res_ *r = (exact_lsr_res_ *)(uintptr_t)res_h;
    return r ? (uint32_t)r->data.len : 0u;
}

void exact_lsr_res_copy(uint64_t res_h, uint8_t *dst, uint32_t n_dst) {
    exact_lsr_res_ *r = (exact_lsr_res_ *)(uintptr_t)res_h;
    if (r && r->data.data && n_dst > 0 && n_dst <= r->data.len) {
        memcpy(dst, r->data.data, n_dst);
    }
}

void exact_lsr_res_free(uint64_t res_h) {
    exact_lsr_res_ *r = (exact_lsr_res_ *)(uintptr_t)res_h;
    if (!r) return;
    exact_buf_free(&r->data);
    free(r);
}

#endif
