/* C11 host bridge for Blood 0.0.28 compiled app code (`app.blood`) built on `exact_app.h` and
 * `exact_schema_json.h` (LLP 1279 D1, D4, D6).
 *
 * On wasm32, delegates `exact_app.h`'s allocator to Blood's `blood_alloc`/`blood_free` so both
 * runtimes share one linear heap with zero `__heap_base` conflict. On native hosts, uses
 * `--rt-prefix exact_blood` and checks `exact_blood_last_trap_code()` so traps end only the
 * library without crashing the host process. */
#ifndef EXACT_BLOOD_BRIDGE_H
#define EXACT_BLOOD_BRIDGE_H

#ifdef __wasm__
#define EXACT_WASM_EXTERNAL_ALLOC_ 1
#include <stddef.h>
#include <stdint.h>
extern void *blood_alloc(size_t size, size_t align);
extern void blood_free(void *ptr, size_t size);
__attribute__((weak)) extern void __wasm_call_ctors(void);
void *exact_wasm_ext_alloc_(size_t size, size_t align) { return blood_alloc(size, align); }
void exact_wasm_ext_free_(void *ptr, size_t size) { blood_free(ptr, size); }
#else
#include <stddef.h>
#include <stdint.h>
extern int32_t exact_blood_thread_enter(void);
extern int32_t exact_blood_last_trap_code(void);
#endif

#include "exact_app.h"
#include "exact_schema_json.h"

static const exact_sch_table *exact_bld_schema_ptr_(void);

typedef struct exact_bld_res_ {
    bool ok;
    exact_buf data;
} exact_bld_res_;

typedef struct exact_bld_cb_ {
    exact_runtime *rt;
    uint64_t tag;
    uint64_t ctx;
} exact_bld_cb_;

typedef struct exact_bld_http_builder_ {
    exact_http_req req;
    exact_buf method_buf;
    exact_buf url_buf;
    exact_buf body_buf;
    char **hdr_names;
    char **hdr_vals;
    size_t hdr_count;
    size_t hdr_cap;
} exact_bld_http_builder_;

typedef struct exact_bld_view_slot_ {
    exact_runtime *rt;
    uint64_t turn_seq;
    exact_view view;
    const uint8_t *base;
    exact_slab_header hdr;
    bool opened;
} exact_bld_view_slot_;

typedef struct exact_bld_app_box_ {
    uint64_t box_handle;
    bool trapped;
} exact_bld_app_box_;

static inline void exact_bld_check_trap_(exact_bld_app_box_ *box) {
#ifndef __wasm__
    if (exact_blood_last_trap_code() != 0 && box) box->trapped = true;
#else
    (void)box;
#endif
}

static void exact_bld_dispatch_http_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint64_t rep_h, uint32_t status, bool ok
);
static void exact_bld_dispatch_drop_(exact_bld_app_box_ *box, uint64_t tag, uint64_t ctx);
static void exact_bld_dispatch_kept_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx, uint64_t kept_h
);

/* --- Call & runtime handle helpers (Blood slices pass `(const uint8_t *, size_t)`) --- */
void exact_bld_answer_raw(uint64_t call_h, const uint8_t *pv, size_t n_pv) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_answer_encoded_(call, pv, n_pv);
}

void exact_bld_fail_raw(
    uint64_t call_h, const uint8_t *code, size_t n_code, const uint8_t *msg, size_t n_msg
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_str c = { (const char *)code, n_code };
    exact_str m = { (const char *)msg, n_msg };
    exact_fail_str(call, c, m);
}

bool exact_bld_after_failure(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    return call ? exact_after_failure(exact_call_runtime(call)) : false;
}

void exact_bld_reopen(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_reopen(exact_call_runtime(call));
}

static void exact_bld_drop_cb_(void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    if (cb->rt && cb->rt->app) {
        exact_bld_dispatch_drop_((exact_bld_app_box_ *)cb->rt->app, cb->tag, cb->ctx);
    }
    free(cb);
}

void exact_bld_call_on_drop(uint64_t call_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) return;
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_call_on_drop(call, exact_bld_drop_cb_, cb);
}

/* --- HTTP request builder, send, spawn, and reply accessors --- */
static char *exact_bld_dup_cstr_(const uint8_t *data, size_t len) {
    char *s = (char *)malloc(len + 1u);
    if (!s) abort();
    if (len > 0) memcpy(s, data, len);
    s[len] = '\0';
    return s;
}

static void exact_bld_http_free_(exact_bld_http_builder_ *b) {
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

uint64_t exact_bld_http_new(
    const uint8_t *method, size_t n_method, const uint8_t *url, size_t n_url
) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)calloc(1, sizeof(*b));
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

void exact_bld_http_header(
    uint64_t req_h, const uint8_t *name, size_t n_name, const uint8_t *val, size_t n_val
) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (b->hdr_count == b->hdr_cap) {
        size_t next = b->hdr_cap ? b->hdr_cap * 2u : 4u;
        b->hdr_names = (char **)realloc(b->hdr_names, next * sizeof(char *));
        b->hdr_vals = (char **)realloc(b->hdr_vals, next * sizeof(char *));
        b->hdr_cap = next;
    }
    char *k = exact_bld_dup_cstr_(name, n_name);
    char *v = exact_bld_dup_cstr_(val, n_val);
    b->hdr_names[b->hdr_count] = k;
    b->hdr_vals[b->hdr_count] = v;
    b->hdr_count++;
    exact_http_header(&b->req, k, v);
}

void exact_bld_http_bearer(uint64_t req_h, const uint8_t *tok, size_t n_tok) {
    exact_buf v;
    exact_buf_init(&v);
    exact_buf_cstr(&v, "Bearer ");
    exact_buf_append(&v, tok, n_tok);
    exact_bld_http_header(req_h, (const uint8_t *)"Authorization", 13u, v.data, v.len);
    exact_buf_free(&v);
}

void exact_bld_http_body(uint64_t req_h, const uint8_t *data, size_t n_data) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    b->body_buf.len = 0;
    exact_buf_append(&b->body_buf, data, n_data);
    exact_http_body(&b->req, b->body_buf.data, b->body_buf.len);
}

void exact_bld_http_json_bytes(uint64_t req_h, const uint8_t *data, size_t n_data) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    b->body_buf.len = 0;
    exact_buf_append(&b->body_buf, data, n_data);
    exact_http_json_bytes(&b->req, b->body_buf.data, b->body_buf.len);
}

void exact_bld_http_timeout(uint64_t req_h, uint64_t ms) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (b) exact_http_timeout_ms(&b->req, ms);
}

void exact_bld_http_no_timeout(uint64_t req_h) {
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (b) exact_http_no_timeout(&b->req);
}

static void exact_bld_on_http_reply_(exact_call *call, const exact_http_reply *reply, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag;
    uint64_t ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_http_(
        (exact_bld_app_box_ *)rt->app,
        (uint64_t)(uintptr_t)call,
        tag,
        ctx,
        (uint64_t)(uintptr_t)reply,
        reply ? (uint32_t)reply->status : 0u,
        reply ? reply->ok : false
    );
}

void exact_bld_http_send(uint64_t call_h, uint64_t req_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (!call) { exact_bld_http_free_(b); return; }
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_http_send_with_drop(call, &b->req, exact_bld_on_http_reply_, exact_bld_drop_cb_, cb);
    exact_bld_http_free_(b);
}

void exact_bld_http_spawn(uint64_t call_h, uint64_t req_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return;
    if (!call) { exact_bld_http_free_(b); return; }
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_http_spawn(exact_call_runtime(call), &b->req, exact_bld_on_http_reply_, exact_bld_drop_cb_, cb);
    exact_bld_http_free_(b);
}

uint32_t exact_bld_reply_body_len(uint64_t rep_h) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    return r ? (uint32_t)r->body.length : 0u;
}

void exact_bld_reply_body_copy(uint64_t rep_h, uint8_t *dst, size_t n_dst) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (r && r->body.data && n_dst > 0 && n_dst <= r->body.length) {
        memcpy(dst, r->body.data, n_dst);
    }
}

uint32_t exact_bld_reply_header_len(uint64_t rep_h, const uint8_t *name, size_t n_name) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (!r) return 0u;
    char *k = exact_bld_dup_cstr_(name, n_name);
    exact_str v = exact_http_reply_header(r, k);
    free(k);
    return (uint32_t)v.len;
}

void exact_bld_reply_header_copy(
    uint64_t rep_h, const uint8_t *name, size_t n_name, uint8_t *dst, size_t n_dst
) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (!r || n_dst == 0) return;
    char *k = exact_bld_dup_cstr_(name, n_name);
    exact_str v = exact_http_reply_header(r, k);
    free(k);
    if (v.data && n_dst <= v.len) memcpy(dst, v.data, n_dst);
}

uint32_t exact_bld_reply_error_len(uint64_t rep_h) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    return r ? (uint32_t)r->error.len : 0u;
}

void exact_bld_reply_error_copy(uint64_t rep_h, uint8_t *dst, size_t n_dst) {
    const exact_http_reply *r = (const exact_http_reply *)(uintptr_t)rep_h;
    if (r && r->error.data && n_dst > 0 && n_dst <= r->error.len) {
        memcpy(dst, r->error.data, n_dst);
    }
}

/* --- IBSL v1 zero-copy slab views & kept handles --- */
uint32_t exact_bld_slab_open(
    uint64_t view_h, uint64_t schema_id, uint32_t stride, bool need_null_mask
) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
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

uint64_t exact_bld_slab_open_bytes(
    const uint8_t *data, size_t n_data, uint64_t schema_id, uint32_t stride, bool need_null_mask
) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)calloc(1, sizeof(*slot));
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

void exact_bld_slab_close_bytes(uint64_t view_h) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot) return;
    free((void *)slot->view.bytes.data);
    free(slot);
}

uint32_t exact_bld_slab_count(uint64_t view_h) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    return (slot && slot->opened) ? (uint32_t)slot->hdr.row_count : 0u;
}

static inline const uint8_t *exact_bld_row_ptr_(
    const exact_bld_view_slot_ *slot, uint32_t row, uint32_t stride
) {
    return slot->base + slot->hdr.rows_offset + (size_t)row * (size_t)stride;
}

double exact_bld_slab_f64(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return 0.0;
    return exact_slab_f64(exact_bld_row_ptr_(slot, row, stride), offset);
}

bool exact_bld_slab_bool(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return false;
    return exact_slab_bool(exact_bld_row_ptr_(slot, row, stride), offset);
}

bool exact_bld_slab_is_null(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t field_idx) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return true;
    return exact_slab_is_null(exact_bld_row_ptr_(slot, row, stride), field_idx);
}

uint32_t exact_bld_slab_str_len(uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count) return 0u;
    exact_str s = exact_slab_str(
        exact_bld_row_ptr_(slot, row, stride),
        slot->base + slot->hdr.pool_offset,
        slot->hdr.pool_end - slot->hdr.pool_offset,
        offset
    );
    return (uint32_t)s.len;
}

void exact_bld_slab_str_copy(
    uint64_t view_h, uint32_t row, uint32_t stride, uint32_t offset, uint8_t *dst, size_t n_dst
) {
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!slot || !slot->opened || row >= slot->hdr.row_count || n_dst == 0) return;
    exact_str s = exact_slab_str(
        exact_bld_row_ptr_(slot, row, stride),
        slot->base + slot->hdr.pool_offset,
        slot->hdr.pool_end - slot->hdr.pool_offset,
        offset
    );
    if (s.data && n_dst <= s.len) memcpy(dst, s.data, n_dst);
}

typedef struct exact_bld_kept_box_ {
    exact_kept *kept;
    exact_bld_view_slot_ slot;
} exact_bld_kept_box_;

static void exact_bld_on_kept_(exact_call *call, exact_kept *kept, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag;
    uint64_t ctx = cb->ctx;
    free(cb);
    uint64_t box_h = 0u;
    if (kept) {
        exact_bld_kept_box_ *box = (exact_bld_kept_box_ *)calloc(1, sizeof(*box));
        box->kept = kept;
        box->slot.view.handle = kept->handle;
        box->slot.view.bytes = exact_kept_bytes(kept);
        box_h = (uint64_t)(uintptr_t)box;
    }
    if (rt && rt->app) {
        exact_bld_dispatch_kept_(
            (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, tag, ctx, box_h
        );
    } else if (box_h) {
        exact_bld_kept_box_ *box = (exact_bld_kept_box_ *)(uintptr_t)box_h;
        exact_kept_release(box->kept);
        free(box);
    }
}

void exact_bld_slab_keep(uint64_t call_h, uint64_t view_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_bld_view_slot_ *slot = (exact_bld_view_slot_ *)(uintptr_t)view_h;
    if (!call || !slot) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    exact_table tbl = { slot->rt, slot->turn_seq, slot->view };
    exact_table_keep(call, tbl, exact_bld_on_kept_, exact_bld_drop_cb_, cb);
}

uint64_t exact_bld_kept_view(uint64_t kept_h) {
    exact_bld_kept_box_ *box = (exact_bld_kept_box_ *)(uintptr_t)kept_h;
    return box ? (uint64_t)(uintptr_t)&box->slot : 0u;
}

void exact_bld_kept_release(uint64_t kept_h) {
    exact_bld_kept_box_ *box = (exact_bld_kept_box_ *)(uintptr_t)kept_h;
    if (!box) return;
    exact_kept_release(box->kept);
    free(box);
}

/* --- Schema-driven strict RFC 8259 JSON encode/decode over `exact_schema_json.h` --- */
uint64_t exact_bld_json_decode(uint32_t type_id, const uint8_t *data, size_t n_data) {
    exact_bld_res_ *res = (exact_bld_res_ *)calloc(1, sizeof(*res));
    if (!res) abort();
    exact_buf pv, err;
    exact_buf_init(&pv);
    exact_buf_init(&err);
    if (exact_schema_json_to_pv(exact_bld_schema_ptr_(), type_id, data, n_data, &pv, &err)) {
        res->ok = true;
        res->data = pv;
        exact_buf_free(&err);
    } else {
        res->ok = false;
        res->data = err;
        exact_buf_free(&pv);
    }
    return (uint64_t)(uintptr_t)res;
}

uint64_t exact_bld_json_encode(uint32_t type_id, const uint8_t *pv, size_t n_pv) {
    exact_bld_res_ *res = (exact_bld_res_ *)calloc(1, sizeof(*res));
    if (!res) abort();
    exact_buf js, err;
    exact_buf_init(&js);
    exact_buf_init(&err);
    if (exact_schema_pv_to_json(exact_bld_schema_ptr_(), type_id, pv, n_pv, &js, &err)) {
        res->ok = true;
        res->data = js;
        exact_buf_free(&err);
    } else {
        res->ok = false;
        res->data = err;
        exact_buf_free(&js);
    }
    return (uint64_t)(uintptr_t)res;
}

bool exact_bld_res_ok(uint64_t res_h) {
    exact_bld_res_ *r = (exact_bld_res_ *)(uintptr_t)res_h;
    return r ? r->ok : false;
}

uint32_t exact_bld_res_len(uint64_t res_h) {
    exact_bld_res_ *r = (exact_bld_res_ *)(uintptr_t)res_h;
    return r ? (uint32_t)r->data.len : 0u;
}

void exact_bld_res_copy(uint64_t res_h, uint8_t *dst, size_t n_dst) {
    exact_bld_res_ *r = (exact_bld_res_ *)(uintptr_t)res_h;
    if (r && r->data.data && n_dst > 0 && n_dst <= r->data.len) {
        memcpy(dst, r->data.data, n_dst);
    }
}

void exact_bld_res_free(uint64_t res_h) {
    exact_bld_res_ *r = (exact_bld_res_ *)(uintptr_t)res_h;
    if (!r) return;
    exact_buf_free(&r->data);
    free(r);
}

#endif
