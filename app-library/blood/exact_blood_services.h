/* C11 host services, streaming HTTP, transfers, WebSockets, sockets, packages, platform handles,
 * streams, and refresh bridge for Blood 0.0.28 (`app.blood`) over `exact_services.h` and
 * `exact_net.h` (LLP 1279 step 6d). Included by `exact_blood_bridge.h`. */
#ifndef EXACT_BLOOD_SERVICES_H
#define EXACT_BLOOD_SERVICES_H

#if !defined(__wasm__)
#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
typedef SOCKET exact_bld_sock_t_;
#define EXACT_BLD_BAD_SOCK_ INVALID_SOCKET
#define EXACT_BLD_CLOSE_SOCK_(fd) closesocket(fd)
#else
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
typedef int exact_bld_sock_t_;
#define EXACT_BLD_BAD_SOCK_ (-1)
#define EXACT_BLD_CLOSE_SOCK_(fd) close(fd)
#endif
#endif

/* Optional dispatchers implemented in generated `src/exact_blood_bridge.c`. */
static void exact_bld_dispatch_timer_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tid, uint64_t tag, uint64_t ctx);
static void exact_bld_dispatch_life_(
    exact_bld_app_box_ *box, uint64_t rt_h, uint32_t kind, uint64_t task_id,
    uint64_t tag, uint64_t ctx);
static void exact_bld_dispatch_service_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint64_t rep_h, uint64_t task_id, uint64_t remaining_ms,
    bool ok, bool has_data, bool has_remaining_ms);
static void exact_bld_dispatch_http_stream_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t req_id, uint32_t kind, uint32_t flags,
    uint64_t handle, uint64_t a, uint64_t b, uint64_t tag, uint64_t ctx);
static void exact_bld_dispatch_transfer_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint32_t kind, uint64_t handle, bool ok);
static void exact_bld_dispatch_ws_(
    exact_bld_app_box_ *box, uint64_t rt_h, uint64_t sock_id, uint32_t kind, uint32_t code,
    uint64_t handle, uint64_t tag, uint64_t ctx);
static void exact_bld_dispatch_package_(
    exact_bld_app_box_ *box, uint64_t rt_h, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint32_t ev_kind, uint64_t rep_h, bool ok);
static void exact_bld_dispatch_platform_main_(
    exact_bld_app_box_ *box, uint64_t call_h, uint64_t tag, uint64_t ctx,
    uint32_t platform_kind, bool ok);

/* --- Runtime / call lookup & generic borrowed views --- */
typedef struct exact_bld_bytes_view_ {
    const uint8_t *data;
    size_t len;
} exact_bld_bytes_view_;

typedef struct exact_bld_headers_view_ {
    const exact_header *headers;
    size_t count;
} exact_bld_headers_view_;

uint64_t exact_bld_call_rt(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    return call ? (uint64_t)(uintptr_t)exact_call_runtime(call) : 0u;
}

uint64_t exact_bld_call_id(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    return call ? exact_call_id(call) : EXACT_SESSION;
}

uint64_t exact_bld_call_by_id(uint64_t rt_h, uint64_t call_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt || call_id == EXACT_SESSION) return 0u;
    return (uint64_t)(uintptr_t)exact_call_by_id(rt, call_id);
}

uint32_t exact_bld_bytes_len(uint64_t h) {
    const exact_bld_bytes_view_ *v = (const exact_bld_bytes_view_ *)(uintptr_t)h;
    return v ? (uint32_t)v->len : 0u;
}

void exact_bld_bytes_copy(uint64_t h, uint8_t *dst, size_t n_dst) {
    const exact_bld_bytes_view_ *v = (const exact_bld_bytes_view_ *)(uintptr_t)h;
    if (v && v->data && n_dst > 0u && n_dst <= v->len) memcpy(dst, v->data, n_dst);
}

uint32_t exact_bld_headers_find_len(uint64_t h, const uint8_t *name, size_t n_name) {
    const exact_bld_headers_view_ *v = (const exact_bld_headers_view_ *)(uintptr_t)h;
    if (!v || !v->headers) return 0u;
    char *k = exact_bld_dup_cstr_(name, n_name);
    exact_str found = exact_headers_find(v->headers, v->count, k);
    free(k);
    return (uint32_t)found.len;
}

void exact_bld_headers_find_copy(
    uint64_t h, const uint8_t *name, size_t n_name, uint8_t *dst, size_t n_dst
) {
    const exact_bld_headers_view_ *v = (const exact_bld_headers_view_ *)(uintptr_t)h;
    if (!v || !v->headers || n_dst == 0u) return;
    char *k = exact_bld_dup_cstr_(name, n_name);
    exact_str found = exact_headers_find(v->headers, v->count, k);
    free(k);
    if (found.data && n_dst <= found.len) memcpy(dst, found.data, n_dst);
}

/* --- Timers, clock, random --- */
static void exact_bld_on_timer_(exact_call *call, uint64_t tid, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (rt && rt->app) {
        exact_bld_dispatch_timer_(
            (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, tid, tag, ctx);
    }
}

uint64_t exact_bld_timer_set(uint64_t call_h, uint64_t ms, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return 0u;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    return exact_timer_set(call, ms, exact_bld_on_timer_, exact_bld_drop_cb_, cb);
}

void exact_bld_timer_clear(uint64_t rt_h, uint64_t tid) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_timer_clear(rt, tid);
}

double exact_bld_now_ms(uint64_t rt_h) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    return rt ? (double)exact_now_ms(rt) : 0.0;
}

uint64_t exact_bld_mono_ns(uint64_t rt_h) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    return rt ? exact_mono_ns(rt) : 0u;
}

void exact_bld_random_bytes(uint64_t rt_h, uint8_t *dst, size_t n_dst) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt && dst && n_dst > 0u) exact_random_bytes(rt, dst, n_dst);
}

/* --- Shared service callback --- */
static void exact_bld_on_svc_(exact_call *call, const exact_svc_reply *rep, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_service_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, tag, ctx,
        (uint64_t)(uintptr_t)rep,
        rep ? rep->task_id : 0u,
        rep ? rep->remaining_ms : 0u,
        rep ? rep->ok : false,
        rep ? rep->has_data : false,
        rep ? rep->has_remaining_ms : false);
}

uint32_t exact_bld_svc_data_len(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return (r && r->has_data) ? (uint32_t)r->data.length : 0u;
}
void exact_bld_svc_data_copy(uint64_t h, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    if (r && r->has_data && r->data.data && n_dst > 0u && n_dst <= r->data.length) {
        memcpy(dst, r->data.data, n_dst);
    }
}
uint32_t exact_bld_svc_meta_len(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->meta.length : 0u;
}
void exact_bld_svc_meta_copy(uint64_t h, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    if (r && r->meta.data && n_dst > 0u && n_dst <= r->meta.length) {
        memcpy(dst, r->meta.data, n_dst);
    }
}
bool exact_bld_svc_meta_bool(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return r && r->meta.length >= 2u && r->meta.data[0] == EXACT_BOOL && r->meta.data[1] != 0u;
}
bool exact_bld_svc_meta_is_none(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return r && r->meta.length >= 1u && r->meta.data[0] == EXACT_NONE;
}
uint32_t exact_bld_svc_code_len(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->code.len : 0u;
}
void exact_bld_svc_code_copy(uint64_t h, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    if (r && r->code.data && n_dst > 0u && n_dst <= r->code.len) memcpy(dst, r->code.data, n_dst);
}
uint32_t exact_bld_svc_msg_len(uint64_t h) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->message.len : 0u;
}
void exact_bld_svc_msg_copy(uint64_t h, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)h;
    if (r && r->message.data && n_dst > 0u && n_dst <= r->message.len) {
        memcpy(dst, r->message.data, n_dst);
    }
}

/* --- Life --- */
uint32_t exact_bld_life_state(uint64_t rt_h) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    return rt ? (uint32_t)exact_life_state(rt) : (uint32_t)EXACT_LIFE_FOREGROUND;
}

static void exact_bld_on_life_(exact_runtime *rt, int kind, uint64_t task_id, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !rt || !rt->app) return;
    exact_bld_dispatch_life_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt,
        (uint32_t)kind, task_id, cb->tag, cb->ctx);
}

void exact_bld_life_on_event(uint64_t rt_h, uint64_t tag, uint64_t ctx) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = rt;
    cb->tag = tag;
    cb->ctx = ctx;
    exact_life_on_event_with_drop(rt, exact_bld_on_life_, exact_bld_drop_cb_, cb);
}

void exact_bld_life_begin_task(
    uint64_t call_h, const uint8_t *name, size_t n_name, uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *nm = exact_bld_dup_cstr_(name, n_name);
    exact_life_begin_task(call, nm, exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    free(nm);
}

void exact_bld_life_end_task(uint64_t rt_h, uint64_t task_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_life_end_task(rt, task_id);
}

/* --- Secrets --- */
void exact_bld_secret_send(
    uint64_t call_h, uint32_t action, const uint8_t *key, size_t n_key,
    const uint8_t *data, size_t n_data, bool has_data, uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *k = exact_bld_dup_cstr_(key, n_key);
    exact_secret_send(
        call, (int)action, k,
        has_data ? data : NULL, has_data ? n_data : 0u,
        NULL, 0u, exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    free(k);
}

void exact_bld_secret_send_opts(
    uint64_t call_h, uint32_t action, const uint8_t *key, size_t n_key,
    const uint8_t *data, size_t n_data, bool has_data,
    uint32_t accessible, uint32_t unlock, const uint8_t *prompt, size_t n_prompt,
    uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *k = exact_bld_dup_cstr_(key, n_key);
    char *pr = n_prompt > 0u ? exact_bld_dup_cstr_(prompt, n_prompt) : NULL;
    exact_buf opts;
    exact_buf_init(&opts);
    exact_secret_opts_write(&opts, (int)accessible, (int)unlock, pr, NULL);
    exact_secret_send(
        call, (int)action, k,
        has_data ? data : NULL, has_data ? n_data : 0u,
        opts.data, opts.len, exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    exact_buf_free(&opts);
    free(pr);
    free(k);
}

/* --- Files --- */
void exact_bld_file_send(
    uint64_t call_h, uint32_t action, const uint8_t *path, size_t n_path,
    const uint8_t *data, size_t n_data, bool has_data, uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *p = exact_bld_dup_cstr_(path, n_path);
    exact_file_send(
        call, (int)action, p,
        has_data ? data : NULL, has_data ? n_data : 0u,
        NULL, 0u, exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    free(p);
}

uint32_t exact_bld_file_dirs_len(uint64_t rep_h, uint32_t field) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)rep_h;
    exact_file_dirs_info info;
    if (!r || !exact_file_decode_dirs(r->meta, &info)) return 0u;
    switch (field) {
        case 0: return (uint32_t)info.data.len;
        case 1: return (uint32_t)info.caches.len;
        case 2: return (uint32_t)info.temp.len;
        case 3: return info.has_shared ? (uint32_t)info.shared.len : 0u;
        case 4: return info.has_assets ? (uint32_t)info.assets.len : 0u;
        default: return 0u;
    }
}

void exact_bld_file_dirs_copy(uint64_t rep_h, uint32_t field, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)rep_h;
    exact_file_dirs_info info;
    if (!r || n_dst == 0u || !exact_file_decode_dirs(r->meta, &info)) return;
    exact_str s = { NULL, 0u };
    switch (field) {
        case 0: s = info.data; break;
        case 1: s = info.caches; break;
        case 2: s = info.temp; break;
        case 3: if (info.has_shared) s = info.shared; break;
        case 4: if (info.has_assets) s = info.assets; break;
        default: break;
    }
    if (s.data && n_dst <= s.len) memcpy(dst, s.data, n_dst);
}

/* --- Background work --- */
void exact_bld_bg_send(
    uint64_t call_h, uint32_t action, const uint8_t *id, size_t n_id, uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *s = exact_bld_dup_cstr_(id, n_id);
    exact_bg_send(call, (int)action, s, NULL, 0u, exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    free(s);
}

void exact_bld_bg_register(
    uint64_t call_h, const uint8_t *id, size_t n_id,
    const uint8_t *kind, size_t n_kind, const uint8_t *handler, size_t n_handler,
    bool has_earliest, double earliest_ms, bool requires_network, bool requires_charging,
    uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *i = exact_bld_dup_cstr_(id, n_id);
    char *k = exact_bld_dup_cstr_(kind, n_kind);
    char *h = exact_bld_dup_cstr_(handler, n_handler);
    exact_bg_register(
        call, i, k, h, has_earliest, earliest_ms, requires_network, requires_charging,
        exact_bld_on_svc_, exact_bld_drop_cb_, cb);
    free(h);
    free(k);
    free(i);
}

uint32_t exact_bld_bg_avail_len(uint64_t rep_h, uint32_t field) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)rep_h;
    exact_bg_availability_info info;
    if (!r || !exact_bg_decode_availability(r->meta, &info)) return 0u;
    exact_str s = field == 0u ? info.lifetime : info.reason;
    return (uint32_t)s.len;
}

void exact_bld_bg_avail_copy(uint64_t rep_h, uint32_t field, uint8_t *dst, size_t n_dst) {
    const exact_svc_reply *r = (const exact_svc_reply *)(uintptr_t)rep_h;
    exact_bg_availability_info info;
    if (!r || n_dst == 0u || !exact_bg_decode_availability(r->meta, &info)) return;
    exact_str s = field == 0u ? info.lifetime : info.reason;
    if (s.data && n_dst <= s.len) memcpy(dst, s.data, n_dst);
}

/* --- Streaming HTTP, incremental/file upload, direct file download --- */
static void exact_bld_hs_head_(
    exact_call *call, uint64_t req_id, uint16_t status,
    const exact_header *hdrs, size_t n, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !cb->rt || !cb->rt->app) return;
    exact_bld_headers_view_ hv = { hdrs, n };
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)cb->rt->app, (uint64_t)(uintptr_t)call, req_id, 1u, (uint32_t)status,
        (uint64_t)(uintptr_t)&hv, 0u, 0u, cb->tag, cb->ctx);
}

static void exact_bld_hs_chunk_(
    exact_call *call, uint64_t req_id, exact_bytes chunk, bool done, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    if (done) free(cb);
    if (!rt || !rt->app) return;
    exact_bld_bytes_view_ bv = { chunk.data, chunk.length };
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, req_id, 2u, done ? 1u : 0u,
        (uint64_t)(uintptr_t)&bv, 0u, 0u, tag, ctx);
}

static void exact_bld_hs_want_(exact_call *call, uint64_t req_id, size_t max_bytes, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !cb->rt || !cb->rt->app) return;
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)cb->rt->app, (uint64_t)(uintptr_t)call, req_id, 3u, 0u,
        0u, (uint64_t)max_bytes, 0u, cb->tag, cb->ctx);
}

static void exact_bld_hs_progress_(
    exact_call *call, uint64_t req_id, const exact_http_progress *p, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !cb->rt || !cb->rt->app || !p) return;
    uint32_t flags = (p->upload ? 1u : 0u) | (p->has_total ? 2u : 0u);
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)cb->rt->app, (uint64_t)(uintptr_t)call, req_id, 4u, flags,
        0u, p->bytes_done, p->bytes_total, cb->tag, cb->ctx);
}

static void exact_bld_hs_file_done_(exact_call *call, uint64_t req_id, uint64_t written, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, req_id, 5u, 0u,
        0u, written, 0u, tag, ctx);
}

static void exact_bld_hs_failed_(
    exact_call *call, uint64_t req_id, const exact_http_error *err, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_bytes_view_ bv = {
        err ? (const uint8_t *)err->message.data : NULL,
        err ? err->message.len : 0u
    };
    exact_bld_dispatch_http_stream_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, req_id, 6u,
        err ? (uint32_t)err->kind : 0u, (uint64_t)(uintptr_t)&bv, 0u, 0u, tag, ctx);
}

uint64_t exact_bld_http_open(
    uint64_t rt_h, uint64_t call_id, uint64_t req_h,
    uint32_t body_kind, const uint8_t *body_file, size_t n_body_file,
    uint64_t file_start, bool has_file_len, uint64_t file_len,
    uint32_t resp_kind, const uint8_t *save_file, size_t n_save_file,
    bool report_progress, uint64_t tag, uint64_t ctx
) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    exact_bld_http_builder_ *b = (exact_bld_http_builder_ *)(uintptr_t)req_h;
    if (!b) return 0u;
    if (!rt) { exact_bld_http_free_(b); return 0u; }
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = rt;
    cb->tag = tag;
    cb->ctx = ctx;

    char *bf = n_body_file > 0u ? exact_bld_dup_cstr_(body_file, n_body_file) : NULL;
    char *sf = n_save_file > 0u ? exact_bld_dup_cstr_(save_file, n_save_file) : NULL;
    exact_http_open_opts opts;
    memset(&opts, 0, sizeof(opts));
    opts.body_kind = (int)body_kind;
    if (body_kind == EXACT_HTTP_BODY_BYTES && b->body_buf.len > 0u) {
        opts.body_data = b->body_buf.data;
        opts.body_len = b->body_buf.len;
    }
    opts.body_file_path = bf;
    opts.body_file_start = file_start;
    opts.has_body_file_len = has_file_len;
    opts.body_file_len = file_len;
    opts.response_kind = (int)resp_kind;
    opts.save_file_path = sf;
    opts.report_progress = report_progress;

    exact_http_stream_cbs cbs;
    memset(&cbs, 0, sizeof(cbs));
    cbs.on_head = exact_bld_hs_head_;
    cbs.on_chunk = exact_bld_hs_chunk_;
    cbs.on_body_want = exact_bld_hs_want_;
    cbs.on_progress = exact_bld_hs_progress_;
    cbs.on_file_done = exact_bld_hs_file_done_;
    cbs.on_failed = exact_bld_hs_failed_;
    cbs.on_drop = exact_bld_drop_cb_;

    uint64_t id = exact_http_open(rt, call_id, &b->req, &opts, &cbs, cb);
    free(bf);
    free(sf);
    exact_bld_http_free_(b);
    return id;
}

void exact_bld_http_read(uint64_t rt_h, uint64_t req_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_http_read(rt, req_id);
}

void exact_bld_http_body_chunk(
    uint64_t rt_h, uint64_t req_id, const uint8_t *data, size_t n_data, bool has_data, bool eof
) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_http_body_chunk(rt, req_id, has_data ? data : NULL, has_data ? n_data : 0u, has_data, eof);
}

void exact_bld_http_cancel(uint64_t rt_h, uint64_t req_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_http_cancel(rt, req_id);
}

/* --- Background transfers --- */
static void exact_bld_on_transfer_reply_(
    exact_call *call, const exact_transfer_reply *rep, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_transfer_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call, tag, ctx, 0u,
        (uint64_t)(uintptr_t)rep, rep ? rep->ok : false);
}

static void exact_bld_on_transfer_event_(
    exact_runtime *rt, const exact_transfer_event *ev, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !rt || !rt->app || !ev) return;
    exact_bld_dispatch_transfer_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, cb->tag, cb->ctx,
        (uint32_t)ev->kind, (uint64_t)(uintptr_t)ev, true);
}

uint64_t exact_bld_transfer_start_download(
    uint64_t call_h, const uint8_t *id, size_t n_id,
    const uint8_t *url, size_t n_url, const uint8_t *path, size_t n_path,
    uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return 0u;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *i = exact_bld_dup_cstr_(id, n_id);
    char *u = exact_bld_dup_cstr_(url, n_url);
    char *p = exact_bld_dup_cstr_(path, n_path);
    uint64_t r = exact_transfer_start_download(
        call, i, "GET", u, NULL, 0u, p, exact_bld_on_transfer_reply_, exact_bld_drop_cb_, cb);
    free(p);
    free(u);
    free(i);
    return r;
}

uint64_t exact_bld_transfer_op(
    uint64_t call_h, uint32_t op, const uint8_t *id, size_t n_id, uint64_t tag, uint64_t ctx
) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return 0u;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = exact_call_runtime(call);
    cb->tag = tag;
    cb->ctx = ctx;
    char *i = exact_bld_dup_cstr_(id, n_id);
    uint64_t r = 0u;
    if (op == EXACT_TRANSFER_LIST) r = exact_transfer_list(call, exact_bld_on_transfer_reply_, exact_bld_drop_cb_, cb);
    else if (op == EXACT_TRANSFER_STATUS) r = exact_transfer_status(call, i, exact_bld_on_transfer_reply_, exact_bld_drop_cb_, cb);
    else if (op == EXACT_TRANSFER_CANCEL) r = exact_transfer_cancel(call, i, exact_bld_on_transfer_reply_, exact_bld_drop_cb_, cb);
    else if (op == EXACT_TRANSFER_FORGET) r = exact_transfer_forget_cb(call, i, exact_bld_on_transfer_reply_, exact_bld_drop_cb_, cb);
    else free(cb);
    free(i);
    return r;
}

uint64_t exact_bld_transfer_on_event(uint64_t rt_h, uint64_t tag, uint64_t ctx) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt) return 0u;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = rt;
    cb->tag = tag;
    cb->ctx = ctx;
    return exact_transfer_on_event(rt, exact_bld_on_transfer_event_, exact_bld_drop_cb_, cb);
}

void exact_bld_transfer_off_event(uint64_t rt_h, uint64_t sub_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_transfer_off_event(rt, sub_id);
}

uint32_t exact_bld_transfer_reply_code_len(uint64_t h) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->code.len : 0u;
}
void exact_bld_transfer_reply_code_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    if (r && r->code.data && n > 0u && n <= r->code.len) memcpy(dst, r->code.data, n);
}
uint32_t exact_bld_transfer_reply_msg_len(uint64_t h) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->message.len : 0u;
}
void exact_bld_transfer_reply_msg_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    if (r && r->message.data && n > 0u && n <= r->message.len) memcpy(dst, r->message.data, n);
}
uint32_t exact_bld_transfer_opt_state_len(uint64_t rt_h, uint64_t rep_h) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)rep_h;
    bool found = false;
    exact_transfer_info info;
    if (!rt || !r || !exact_transfer_decode_opt_info(rt, r->value, &found, &info) || !found) return 0u;
    return (uint32_t)info.state.len;
}
void exact_bld_transfer_opt_state_copy(uint64_t rt_h, uint64_t rep_h, uint8_t *dst, size_t n) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)rep_h;
    bool found = false;
    exact_transfer_info info;
    if (!rt || !r || n == 0u || !exact_transfer_decode_opt_info(rt, r->value, &found, &info) || !found) return;
    if (info.state.data && n <= info.state.len) memcpy(dst, info.state.data, n);
}
uint32_t exact_bld_transfer_ev_id_len(uint64_t h) {
    const exact_transfer_event *e = (const exact_transfer_event *)(uintptr_t)h;
    return e ? (uint32_t)e->id.len : 0u;
}
void exact_bld_transfer_ev_id_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_transfer_event *e = (const exact_transfer_event *)(uintptr_t)h;
    if (e && e->id.data && n > 0u && n <= e->id.len) memcpy(dst, e->id.data, n);
}
uint64_t exact_bld_transfer_ev_bytes_done(uint64_t h) {
    const exact_transfer_event *e = (const exact_transfer_event *)(uintptr_t)h;
    return e ? e->bytes_done : 0u;
}
uint32_t exact_bld_transfer_ev_status(uint64_t h) {
    const exact_transfer_event *e = (const exact_transfer_event *)(uintptr_t)h;
    return (e && e->has_status) ? (uint32_t)e->status : 200u;
}

/* --- WebSockets --- */
/* Prefix-compatible with `exact_bld_bytes_view_` so `bytes_str` keeps working on all WS events. */
typedef struct {
    const uint8_t *data;
    size_t len;
    const exact_header *headers;
    size_t header_count;
} exact_bld_ws_open_view_;

typedef struct {
    const uint8_t *data;
    size_t len;
    const exact_ws_error *err;
} exact_bld_ws_err_view_;

typedef struct {
    const uint8_t *data;
    size_t len;
    uint64_t seq;
} exact_bld_ws_sent_view_;

typedef struct {
    const uint8_t *data;
    size_t len;
    bool clean;
} exact_bld_ws_closed_view_;

static void exact_bld_ws_open_(
    exact_runtime *rt, uint64_t sid, exact_str proto,
    const exact_header *hdrs, size_t n, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !rt || !rt->app) return;
    exact_bld_ws_open_view_ ov = { (const uint8_t *)proto.data, proto.len, hdrs, n };
    exact_bld_dispatch_ws_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, sid, 1u, 0u,
        (uint64_t)(uintptr_t)&ov, cb->tag, cb->ctx);
}

static void exact_bld_ws_msg_(exact_runtime *rt, uint64_t sid, int kind, exact_bytes buf, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !rt || !rt->app) return;
    exact_bld_bytes_view_ bv = { buf.data, buf.length };
    exact_bld_dispatch_ws_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, sid, 2u, (uint32_t)kind,
        (uint64_t)(uintptr_t)&bv, cb->tag, cb->ctx);
}

static void exact_bld_ws_sent_(exact_runtime *rt, uint64_t sid, uint64_t seq, bool ok, exact_str reason, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb || !rt || !rt->app) return;
    exact_bld_ws_sent_view_ sv = { (const uint8_t *)reason.data, reason.len, seq };
    exact_bld_dispatch_ws_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, sid, 3u, ok ? 1u : 0u,
        (uint64_t)(uintptr_t)&sv, cb->tag, cb->ctx);
}

static void exact_bld_ws_closed_(exact_runtime *rt, uint64_t sid, uint16_t code, exact_str reason, bool clean, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_ws_closed_view_ cv = { (const uint8_t *)reason.data, reason.len, clean };
    exact_bld_dispatch_ws_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, sid, 4u, (uint32_t)code,
        (uint64_t)(uintptr_t)&cv, tag, ctx);
}

static void exact_bld_ws_failed_(exact_runtime *rt, uint64_t sid, const exact_ws_error *err, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_ws_err_view_ ev = {
        err ? (const uint8_t *)err->message.data : NULL,
        err ? err->message.len : 0u,
        err
    };
    exact_bld_dispatch_ws_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, sid, 5u,
        err ? (uint32_t)err->kind : 0u, (uint64_t)(uintptr_t)&ev, tag, ctx);
}

uint32_t exact_bld_net_error_kind_name_len(uint32_t kind) {
    return (uint32_t)strlen(exact_net_error_kind_name((int)kind));
}
void exact_bld_net_error_kind_name_copy(uint32_t kind, uint8_t *dst, size_t n) {
    const char *s = exact_net_error_kind_name((int)kind);
    size_t len = strlen(s);
    if (n > 0u && n <= len) memcpy(dst, s, n);
}
uint32_t exact_bld_http_error_code_len(uint32_t kind) {
    return (uint32_t)strlen(exact_http_error_code((int)kind));
}
void exact_bld_http_error_code_copy(uint32_t kind, uint8_t *dst, size_t n) {
    const char *s = exact_http_error_code((int)kind);
    size_t len = strlen(s);
    if (n > 0u && n <= len) memcpy(dst, s, n);
}
uint32_t exact_bld_ws_error_code_len(uint32_t kind) {
    return (uint32_t)strlen(exact_ws_error_code((int)kind));
}
void exact_bld_ws_error_code_copy(uint32_t kind, uint8_t *dst, size_t n) {
    const char *s = exact_ws_error_code((int)kind);
    size_t len = strlen(s);
    if (n > 0u && n <= len) memcpy(dst, s, n);
}
bool exact_bld_ws_error_has_status(uint64_t h) {
    const exact_bld_ws_err_view_ *v = (const exact_bld_ws_err_view_ *)(uintptr_t)h;
    return v && v->err && v->err->has_status;
}
uint32_t exact_bld_ws_error_status(uint64_t h) {
    const exact_bld_ws_err_view_ *v = (const exact_bld_ws_err_view_ *)(uintptr_t)h;
    return (v && v->err && v->err->has_status) ? (uint32_t)v->err->status : 0u;
}
uint32_t exact_bld_ws_error_header_len(uint64_t h, const uint8_t *name, size_t n_name) {
    const exact_bld_ws_err_view_ *v = (const exact_bld_ws_err_view_ *)(uintptr_t)h;
    if (!v || !v->err) return 0u;
    char *nm = exact_bld_dup_cstr_(name, n_name);
    exact_str val = exact_ws_error_header(v->err, nm);
    free(nm);
    return (uint32_t)val.len;
}
void exact_bld_ws_error_header_copy(uint64_t h, const uint8_t *name, size_t n_name, uint8_t *dst, size_t n) {
    const exact_bld_ws_err_view_ *v = (const exact_bld_ws_err_view_ *)(uintptr_t)h;
    if (!v || !v->err || n == 0u) return;
    char *nm = exact_bld_dup_cstr_(name, n_name);
    exact_str val = exact_ws_error_header(v->err, nm);
    free(nm);
    if (val.data && n <= val.len) memcpy(dst, val.data, n);
}
uint32_t exact_bld_transfer_error_kind(uint64_t h) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    return r ? (uint32_t)exact_transfer_error_kind(r->code) : (uint32_t)EXACT_NET_ERR_OTHER;
}
uint32_t exact_bld_transfer_error_code_len(uint64_t h) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    const char *s = r ? exact_transfer_error_code(r->code) : "E_TRANSFER";
    return (uint32_t)strlen(s);
}
void exact_bld_transfer_error_code_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_transfer_reply *r = (const exact_transfer_reply *)(uintptr_t)h;
    const char *s = r ? exact_transfer_error_code(r->code) : "E_TRANSFER";
    size_t len = strlen(s);
    if (n > 0u && n <= len) memcpy(dst, s, n);
}

uint64_t exact_bld_ws_connect(
    uint64_t rt_h, uint64_t call_id, const uint8_t *url, size_t n_url,
    const uint8_t *proto, size_t n_proto, uint64_t tag, uint64_t ctx
) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt) return 0u;
    exact_bld_cb_ *cb = (exact_bld_cb_ *)calloc(1, sizeof(*cb));
    if (!cb) abort();
    cb->rt = rt;
    cb->tag = tag;
    cb->ctx = ctx;
    char *u = exact_bld_dup_cstr_(url, n_url);
    char *p = n_proto > 0u ? exact_bld_dup_cstr_(proto, n_proto) : NULL;
    const char *protos[1] = { p };
    exact_ws_cbs cbs;
    memset(&cbs, 0, sizeof(cbs));
    cbs.on_open = exact_bld_ws_open_;
    cbs.on_message = exact_bld_ws_msg_;
    cbs.on_sent = exact_bld_ws_sent_;
    cbs.on_closed = exact_bld_ws_closed_;
    cbs.on_failed = exact_bld_ws_failed_;
    cbs.on_drop = exact_bld_drop_cb_;
    uint64_t sid = exact_ws_connect(rt, call_id, u, NULL, 0u, p ? protos : NULL, p ? 1u : 0u, &cbs, cb);
    free(p);
    free(u);
    return sid;
}

uint64_t exact_bld_ws_send(uint64_t rt_h, uint64_t sid, uint32_t kind, const uint8_t *data, size_t n) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    return rt ? exact_ws_send(rt, sid, (int)kind, data, n) : 0u;
}
void exact_bld_ws_read(uint64_t rt_h, uint64_t sid, uint32_t credits) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_ws_read(rt, sid, credits);
}
void exact_bld_ws_close(uint64_t rt_h, uint64_t sid, uint32_t code, const uint8_t *reason, size_t n) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt) return;
    char *r = exact_bld_dup_cstr_(reason, n);
    exact_ws_close(rt, sid, (uint16_t)code, r);
    free(r);
}
void exact_bld_ws_drop(uint64_t rt_h, uint64_t sid) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_ws_drop(rt, sid);
}

/* --- Packages (called by generated `exact_packages.h` wrappers) --- */
static void exact_bld_on_pkg_reply_(exact_call *call, const exact_pkg_reply *rep, void *raw) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_package_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, (uint64_t)(uintptr_t)call,
        tag, ctx, 0u, (uint64_t)(uintptr_t)rep, rep ? rep->ok : false);
}

static void exact_bld_on_pkg_event_(
    exact_call *call, int ev_kind, const exact_pkg_reply *rep, void *raw
) {
    exact_bld_cb_ *cb = (exact_bld_cb_ *)raw;
    if (!cb) return;
    exact_runtime *rt = cb->rt;
    uint64_t tag = cb->tag, ctx = cb->ctx;
    if (ev_kind != EXACT_PKG_EVENT_ITEM) free(cb);
    if (!rt || !rt->app) return;
    exact_bld_dispatch_package_(
        (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)rt, (uint64_t)(uintptr_t)call,
        tag, ctx, (uint32_t)ev_kind, (uint64_t)(uintptr_t)rep, rep ? rep->ok : false);
}

void exact_bld_pkg_unsubscribe(uint64_t rt_h, uint64_t sub_id) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_package_unsubscribe(rt, sub_id);
}
uint32_t exact_bld_pkg_value_len(uint64_t h) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->value.length : 0u;
}
void exact_bld_pkg_value_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    if (r && r->value.data && n > 0u && n <= r->value.length) memcpy(dst, r->value.data, n);
}
uint32_t exact_bld_pkg_code_len(uint64_t h) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->code.len : 0u;
}
void exact_bld_pkg_code_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    if (r && r->code.data && n > 0u && n <= r->code.len) memcpy(dst, r->code.data, n);
}
uint32_t exact_bld_pkg_msg_len(uint64_t h) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    return r ? (uint32_t)r->message.len : 0u;
}
void exact_bld_pkg_msg_copy(uint64_t h, uint8_t *dst, size_t n) {
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)h;
    if (r && r->message.data && n > 0u && n <= r->message.len) memcpy(dst, r->message.data, n);
}
uint32_t exact_bld_pkg_resolve_bytes_len(
    uint64_t rt_h, uint64_t rep_h, const uint8_t *text, size_t n_text
) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)rep_h;
    exact_bytes out = { NULL, 0u };
    exact_str s = { (const char *)text, n_text };
    if (!rt || !r || !exact_pkg_resolve_bytes(rt, s, r->views, r->view_count, &out)) return 0u;
    return (uint32_t)out.length;
}
void exact_bld_pkg_resolve_bytes_copy(
    uint64_t rt_h, uint64_t rep_h, const uint8_t *text, size_t n_text, uint8_t *dst, size_t n
) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    const exact_pkg_reply *r = (const exact_pkg_reply *)(uintptr_t)rep_h;
    exact_bytes out = { NULL, 0u };
    exact_str s = { (const char *)text, n_text };
    if (!rt || !r || n == 0u || !exact_pkg_resolve_bytes(rt, s, r->views, r->view_count, &out)) return;
    if (out.data && n <= out.length) memcpy(dst, out.data, n);
}

/* --- Platform main thread --- */
typedef struct exact_bld_main_ctx_ {
    volatile int64_t refs;
    volatile int32_t cancelled;
    exact_runtime *rt;
    uint64_t tag;
    uint64_t ctx;
    uint32_t kind;
} exact_bld_main_ctx_;

static void exact_bld_main_release_(exact_bld_main_ctx_ *m) {
    if (m && exact_ref_dec_(&m->refs) == 0) free(m);
}
static void exact_bld_main_run_(void *ud, const exact_platform_handles *handles) {
    exact_bld_main_ctx_ *m = (exact_bld_main_ctx_ *)ud;
    if (m && handles && exact_flag_get_(&m->cancelled) == 0) m->kind = handles->platform_kind;
    exact_bld_main_release_(m);
}
static void exact_bld_main_drop_ctx_(void *ud) {
    exact_bld_main_release_((exact_bld_main_ctx_ *)ud);
}
static void exact_bld_main_drop_op_(void *ud) {
    exact_bld_main_ctx_ *m = (exact_bld_main_ctx_ *)ud;
    if (m) {
        exact_flag_set_(&m->cancelled, 1);
        exact_bld_main_release_(m);
    }
}
static void exact_bld_main_done_(exact_call *call, const exact_svc_reply *rep, void *ud) {
    exact_bld_main_ctx_ *m = (exact_bld_main_ctx_ *)ud;
    if (!m) return;
    bool active = exact_flag_get_(&m->cancelled) == 0;
    exact_runtime *rt = m->rt;
    uint64_t tag = m->tag, ctx = m->ctx;
    uint32_t kind = active ? m->kind : 0u;
    exact_bld_main_release_(m);
    if (active && rt && rt->app) {
        exact_bld_dispatch_platform_main_(
            (exact_bld_app_box_ *)rt->app, (uint64_t)(uintptr_t)call,
            tag, ctx, kind, rep ? rep->ok : false);
    }
}

void exact_bld_platform_main_thread(uint64_t call_h, uint64_t tag, uint64_t ctx) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (!call) return;
    exact_bld_main_ctx_ *m = (exact_bld_main_ctx_ *)calloc(1, sizeof(*m));
    if (!m) abort();
    m->refs = 2;
    m->cancelled = 0;
    m->rt = exact_call_runtime(call);
    m->tag = tag;
    m->ctx = ctx;
    exact_platform_main_thread(
        call, exact_bld_main_run_, exact_bld_main_drop_ctx_, m,
        exact_bld_main_done_, exact_bld_main_drop_op_, m);
}

/* --- Streams & refresh --- */
void exact_bld_stream_open(uint64_t call_h, uint32_t mode, uint32_t cap) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_stream_open(call, (int)mode, cap);
}
void exact_bld_stream_emit_raw(uint64_t call_h, const uint8_t *pv, size_t n_pv) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_stream_emit(call, pv, n_pv);
}
void exact_bld_stream_emit_table(uint64_t call_h, uint64_t table_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    exact_bld_table_slot_ *s = exact_bld_scope_get_table_(exact_bld_active_scope_, table_h);
    if (call && s && (s->ref.owned || s->ref.held)) exact_stream_emit_table(call, s->ref);
}
void exact_bld_stream_emit_bytes(uint64_t call_h, const uint8_t *data, size_t n) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_stream_emit_bytes(call, data, n);
}
void exact_bld_stream_end(uint64_t call_h) {
    exact_call *call = (exact_call *)(uintptr_t)call_h;
    if (call) exact_stream_end(call);
}
void exact_bld_refresh(uint64_t rt_h, const uint8_t *source, size_t n_source) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (!rt) return;
    char *s = exact_bld_dup_cstr_(source, n_source);
    exact_refresh(rt, s);
    free(s);
}
void exact_bld_refresh_all(uint64_t rt_h) {
    exact_runtime *rt = (exact_runtime *)(uintptr_t)rt_h;
    if (rt) exact_refresh_all(rt);
}

/* --- Thin POSIX/WinSock loopback TCP & UDP socket primitives (refused on wasm32) --- */
static void exact_bld_sock_init_(void) {
#if !defined(__wasm__) && defined(_WIN32)
    static bool started = false;
    if (!started) {
        WSADATA wsa;
        if (WSAStartup(MAKEWORD(2, 2), &wsa) == 0) started = true;
    }
#endif
}

bool exact_bld_sockets_supported(void) {
#if !defined(__wasm__)
    return true;
#else
    return false;
#endif
}

int64_t exact_bld_tcp_listen_loopback(uint16_t port) {
#if !defined(__wasm__)
    exact_bld_sock_init_();
    exact_bld_sock_t_ fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == EXACT_BLD_BAD_SOCK_) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0 || listen(fd, 4) != 0) {
        EXACT_BLD_CLOSE_SOCK_(fd);
        return -1;
    }
    return (int64_t)fd;
#else
    (void)port;
    return -1;
#endif
}

uint16_t exact_bld_sock_port(int64_t fd) {
#if !defined(__wasm__)
    struct sockaddr_in addr;
    socklen_t len = sizeof(addr);
    if (fd < 0 || getsockname((exact_bld_sock_t_)fd, (struct sockaddr *)&addr, &len) != 0) return 0u;
    return ntohs(addr.sin_port);
#else
    (void)fd;
    return 0u;
#endif
}

int64_t exact_bld_tcp_accept(int64_t srv_fd) {
#if !defined(__wasm__)
    if (srv_fd < 0) return -1;
    exact_bld_sock_t_ p = accept((exact_bld_sock_t_)srv_fd, NULL, NULL);
    return p == EXACT_BLD_BAD_SOCK_ ? -1 : (int64_t)p;
#else
    (void)srv_fd;
    return -1;
#endif
}

int64_t exact_bld_tcp_connect_loopback(uint16_t port) {
#if !defined(__wasm__)
    exact_bld_sock_init_();
    exact_bld_sock_t_ fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == EXACT_BLD_BAD_SOCK_) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        EXACT_BLD_CLOSE_SOCK_(fd);
        return -1;
    }
    return (int64_t)fd;
#else
    (void)port;
    return -1;
#endif
}

int32_t exact_bld_sock_send(int64_t fd, const uint8_t *data, size_t n) {
#if !defined(__wasm__)
    if (fd < 0) return -1;
#ifdef _WIN32
    int r = send((exact_bld_sock_t_)fd, (const char *)data, (int)n, 0);
#else
    ssize_t r = send((exact_bld_sock_t_)fd, data, n, 0);
#endif
    return r < 0 ? -1 : (int32_t)r;
#else
    (void)fd; (void)data; (void)n;
    return -1;
#endif
}

int32_t exact_bld_sock_recv(int64_t fd, uint8_t *dst, size_t n) {
#if !defined(__wasm__)
    if (fd < 0) return -1;
#ifdef _WIN32
    int r = recv((exact_bld_sock_t_)fd, (char *)dst, (int)n, 0);
#else
    ssize_t r = recv((exact_bld_sock_t_)fd, dst, n, 0);
#endif
    return r < 0 ? -1 : (int32_t)r;
#else
    (void)fd; (void)dst; (void)n;
    return -1;
#endif
}

int64_t exact_bld_udp_bind_loopback(uint16_t port) {
#if !defined(__wasm__)
    exact_bld_sock_init_();
    exact_bld_sock_t_ fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd == EXACT_BLD_BAD_SOCK_) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        EXACT_BLD_CLOSE_SOCK_(fd);
        return -1;
    }
    return (int64_t)fd;
#else
    (void)port;
    return -1;
#endif
}

int32_t exact_bld_udp_sendto_loopback(int64_t fd, uint16_t port, const uint8_t *data, size_t n) {
#if !defined(__wasm__)
    if (fd < 0) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
#ifdef _WIN32
    int r = sendto((exact_bld_sock_t_)fd, (const char *)data, (int)n, 0, (struct sockaddr *)&addr, sizeof(addr));
#else
    ssize_t r = sendto((exact_bld_sock_t_)fd, data, n, 0, (struct sockaddr *)&addr, sizeof(addr));
#endif
    return r < 0 ? -1 : (int32_t)r;
#else
    (void)fd; (void)port; (void)data; (void)n;
    return -1;
#endif
}

int32_t exact_bld_udp_recvfrom_loopback(
    int64_t fd, uint8_t *dst, size_t n, uint16_t *from_port, size_t n_from_port
) {
#if !defined(__wasm__)
    if (fd < 0) return -1;
    struct sockaddr_in from;
    socklen_t flen = sizeof(from);
#ifdef _WIN32
    int r = recvfrom((exact_bld_sock_t_)fd, (char *)dst, (int)n, 0, (struct sockaddr *)&from, &flen);
#else
    ssize_t r = recvfrom((exact_bld_sock_t_)fd, dst, n, 0, (struct sockaddr *)&from, &flen);
#endif
    if (r < 0) return -1;
    if (from_port && n_from_port > 0u) from_port[0] = ntohs(from.sin_port);
    return (int32_t)r;
#else
    (void)fd; (void)dst; (void)n; (void)from_port; (void)n_from_port;
    return -1;
#endif
}

void exact_bld_sock_close(int64_t fd) {
#if !defined(__wasm__)
    if (fd >= 0) EXACT_BLD_CLOSE_SOCK_((exact_bld_sock_t_)fd);
#else
    (void)fd;
#endif
}

#endif
