/* C11 SDK and runtime for compiled app code beside `app.contract` (LLP 1279 D1, D4, D6).
 *
 * Include `exact_app.h` and the generated `exact_types.h`, then name your app struct and sources:
 *     EXACT_EXPORT(App, greeting, addNote);
 * And optional synchronous direct functions called from `app.ts`:
 *     EXACT_EXPORT_DIRECT(total);
 * The same file compiles natively (macOS, iOS, watchOS, Android, Linux, Windows, hostless) and to
 * freestanding wasm32. */
#ifndef EXACT_APP_H
#define EXACT_APP_H

#include "exact_library.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
#define EXACT_NORETURN_ [[noreturn]]
#define EXACT_EXTERN_C_ extern "C"
#define EXACT_EXTERN_C_DECL_ extern "C"
#else
#define EXACT_NORETURN_ _Noreturn
#define EXACT_EXTERN_C_
#define EXACT_EXTERN_C_DECL_ extern
#endif

#ifdef __wasm__
EXACT_EXTERN_C_DECL_ __attribute__((import_module("exact"), import_name("read")))
int32_t exact_wasm_read(uint64_t handle, size_t from, size_t length, uint8_t *into);

EXACT_EXTERN_C_DECL_ __attribute__((import_module("exact"), import_name("wake")))
void exact_wasm_wake(uint64_t opening);

static inline void exact_wasm_wake_trampoline_(void *context, uint64_t opening) {
    (void)context;
    exact_wasm_wake(opening);
}

EXACT_NORETURN_ static inline void abort(void) { __builtin_trap(); }

EXACT_EXTERN_C_ __attribute__((weak, no_builtin("memcpy")))
void *memcpy(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    for (size_t i = 0; i < n; i++) d[i] = s[i];
    return dst;
}

EXACT_EXTERN_C_ __attribute__((weak, no_builtin("memmove")))
void *memmove(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    if ((uintptr_t)d < (uintptr_t)s) {
        for (size_t i = 0; i < n; i++) d[i] = s[i];
    } else if ((uintptr_t)d > (uintptr_t)s) {
        for (size_t i = n; i > 0; i--) d[i - 1u] = s[i - 1u];
    }
    return dst;
}

EXACT_EXTERN_C_ __attribute__((weak, no_builtin("memset")))
void *memset(void *dst, int c, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    for (size_t i = 0; i < n; i++) d[i] = (uint8_t)c;
    return dst;
}

EXACT_EXTERN_C_ __attribute__((weak, no_builtin("memcmp")))
int memcmp(const void *a, const void *b, size_t n) {
    const uint8_t *p = (const uint8_t *)a, *q = (const uint8_t *)b;
    for (size_t i = 0; i < n; i++) {
        if (p[i] != q[i]) return (int)p[i] - (int)q[i];
    }
    return 0;
}

EXACT_EXTERN_C_ __attribute__((weak, no_builtin("strlen")))
size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}

#ifdef EXACT_WASM_EXTERNAL_ALLOC_
/* Host language runtime (e.g. Blood wasm32) supplies the single shared linear-memory heap. */
EXACT_EXTERN_C_DECL_ void *exact_wasm_ext_alloc_(size_t size, size_t align);
EXACT_EXTERN_C_DECL_ void exact_wasm_ext_free_(void *ptr, size_t size);

typedef struct {
    size_t size;
    size_t pad;
} exact_wasm_ext_hdr_;

static inline void *malloc(size_t n) {
    if (n > (1u << 30)) return NULL;
    size_t aligned = n ? ((n + 15u) & ~(size_t)15u) : 16u;
    size_t total = sizeof(exact_wasm_ext_hdr_) + aligned;
    exact_wasm_ext_hdr_ *h = (exact_wasm_ext_hdr_ *)exact_wasm_ext_alloc_(total, 16u);
    if (!h) return NULL;
    h->size = aligned;
    h->pad = total;
    return h + 1;
}

static inline void free(void *p) {
    if (!p) return;
    exact_wasm_ext_hdr_ *h = ((exact_wasm_ext_hdr_ *)p) - 1;
    exact_wasm_ext_free_(h, h->pad);
}

static inline void *calloc(size_t count, size_t size) {
    if (count && size > SIZE_MAX / count) return NULL;
    size_t total = count * size;
    void *p = malloc(total);
    if (p) memset(p, 0, total);
    return p;
}

static inline void *realloc(void *p, size_t size) {
    if (!p) return malloc(size);
    if (!size) {
        free(p);
        return NULL;
    }
    exact_wasm_ext_hdr_ *h = ((exact_wasm_ext_hdr_ *)p) - 1;
    if (h->size >= size) return p;
    void *q = malloc(size);
    if (!q) return NULL;
    memcpy(q, p, h->size);
    free(p);
    return q;
}
#else
EXACT_EXTERN_C_DECL_ unsigned char __heap_base;

typedef struct exact_wasm_block_ {
    size_t size;
    struct exact_wasm_block_ *next;
    uint32_t free;
    uint32_t pad;
} exact_wasm_block_t_;

static uintptr_t exact_wasm_brk_;
static exact_wasm_block_t_ *exact_wasm_free_;

static inline void *malloc(size_t n) {
    if (n > (1u << 30)) return NULL;
    size_t aligned = n ? ((n + 15u) & ~(size_t)15u) : 16u;
    for (exact_wasm_block_t_ **prev = &exact_wasm_free_; *prev; prev = &(*prev)->next) {
        exact_wasm_block_t_ *cur = *prev;
        if (cur->size < aligned) continue;
        if (cur->size >= aligned + sizeof(exact_wasm_block_t_) + 16u) {
            exact_wasm_block_t_ *rem = (exact_wasm_block_t_ *)((uint8_t *)(cur + 1) + aligned);
            rem->size = cur->size - aligned - sizeof(exact_wasm_block_t_);
            rem->next = cur->next;
            rem->free = 1;
            rem->pad = 0;
            *prev = rem;
            cur->size = aligned;
        } else {
            *prev = cur->next;
        }
        cur->free = 0;
        cur->next = NULL;
        return cur + 1;
    }
    if (!exact_wasm_brk_) exact_wasm_brk_ = ((uintptr_t)&__heap_base + 15u) & ~(uintptr_t)15u;
    size_t total = sizeof(exact_wasm_block_t_) + aligned;
    if (exact_wasm_brk_ > UINTPTR_MAX - total) return NULL;
    uintptr_t next_brk = exact_wasm_brk_ + total;
    size_t cur_pages = __builtin_wasm_memory_size(0);
    size_t need_pages = ((next_brk - 1u) / 65536u) + 1u;
    if (need_pages > cur_pages) {
        if (__builtin_wasm_memory_grow(0, need_pages - cur_pages) == (size_t)-1) return NULL;
    }
    exact_wasm_block_t_ *b = (exact_wasm_block_t_ *)exact_wasm_brk_;
    exact_wasm_brk_ = next_brk;
    b->size = aligned;
    b->next = NULL;
    b->free = 0;
    b->pad = 0;
    return b + 1;
}

static inline void free(void *p) {
    if (!p) return;
    exact_wasm_block_t_ *b = ((exact_wasm_block_t_ *)p) - 1;
    if (b->free) abort();
    b->free = 1;
    exact_wasm_block_t_ *prev = NULL, *cur = exact_wasm_free_;
    while (cur && cur < b) {
        prev = cur;
        cur = cur->next;
    }
    b->next = cur;
    if (prev) prev->next = b;
    else exact_wasm_free_ = b;
    if (cur && (uint8_t *)(b + 1) + b->size == (uint8_t *)cur) {
        b->size += sizeof(exact_wasm_block_t_) + cur->size;
        b->next = cur->next;
    }
    if (prev && (uint8_t *)(prev + 1) + prev->size == (uint8_t *)b) {
        prev->size += sizeof(exact_wasm_block_t_) + b->size;
        prev->next = b->next;
    }
}

static inline void *calloc(size_t count, size_t size) {
    if (count && size > SIZE_MAX / count) return NULL;
    size_t total = count * size;
    void *p = malloc(total);
    if (p) memset(p, 0, total);
    return p;
}

static inline void *realloc(void *p, size_t size) {
    if (!p) return malloc(size);
    if (!size) {
        free(p);
        return NULL;
    }
    exact_wasm_block_t_ *b = ((exact_wasm_block_t_ *)p) - 1;
    if (b->size >= size) return p;
    void *q = malloc(size);
    if (!q) return NULL;
    memcpy(q, p, b->size);
    free(p);
    return q;
}
#endif
#elif defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <stdlib.h>
#include <string.h>
#else
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#endif

#if defined(__wasm__)
typedef int exact_lock_t_;
typedef int exact_cond_t_;
static inline void exact_lock_init_(exact_lock_t_ *l) { (void)l; }
static inline void exact_lock_destroy_(exact_lock_t_ *l) { (void)l; }
static inline void exact_lock_acquire_(exact_lock_t_ *l) { (void)l; }
static inline void exact_lock_release_(exact_lock_t_ *l) { (void)l; }
static inline void exact_cond_init_(exact_cond_t_ *c) { (void)c; }
static inline void exact_cond_destroy_(exact_cond_t_ *c) { (void)c; }
static inline void exact_cond_broadcast_(exact_cond_t_ *c) { (void)c; }
static inline void exact_cond_wait_(exact_cond_t_ *c, exact_lock_t_ *l) { (void)c; (void)l; }
#elif defined(_WIN32)
typedef CRITICAL_SECTION exact_lock_t_;
typedef CONDITION_VARIABLE exact_cond_t_;
static inline void exact_lock_init_(exact_lock_t_ *l) { InitializeCriticalSection(l); }
static inline void exact_lock_destroy_(exact_lock_t_ *l) { DeleteCriticalSection(l); }
static inline void exact_lock_acquire_(exact_lock_t_ *l) { EnterCriticalSection(l); }
static inline void exact_lock_release_(exact_lock_t_ *l) { LeaveCriticalSection(l); }
static inline void exact_cond_init_(exact_cond_t_ *c) { InitializeConditionVariable(c); }
static inline void exact_cond_destroy_(exact_cond_t_ *c) { (void)c; }
static inline void exact_cond_broadcast_(exact_cond_t_ *c) { WakeAllConditionVariable(c); }
static inline void exact_cond_wait_(exact_cond_t_ *c, exact_lock_t_ *l) {
    SleepConditionVariableCS(c, l, INFINITE);
}
#else
typedef pthread_mutex_t exact_lock_t_;
typedef pthread_cond_t exact_cond_t_;
static inline void exact_lock_init_(exact_lock_t_ *l) { pthread_mutex_init(l, NULL); }
static inline void exact_lock_destroy_(exact_lock_t_ *l) { pthread_mutex_destroy(l); }
static inline void exact_lock_acquire_(exact_lock_t_ *l) { pthread_mutex_lock(l); }
static inline void exact_lock_release_(exact_lock_t_ *l) { pthread_mutex_unlock(l); }
static inline void exact_cond_init_(exact_cond_t_ *c) { pthread_cond_init(c, NULL); }
static inline void exact_cond_destroy_(exact_cond_t_ *c) { pthread_cond_destroy(c); }
static inline void exact_cond_broadcast_(exact_cond_t_ *c) { pthread_cond_broadcast(c); }
static inline void exact_cond_wait_(exact_cond_t_ *c, exact_lock_t_ *l) { pthread_cond_wait(c, l); }
#endif

#include "exact_json.h"
#include "exact_slab.h"

/* --- View reading helper --- */
static inline bool exact_view_read(const exact_view *view, size_t from, size_t length, uint8_t *into) {
    if (!view || (length && !into)) return false;
#ifdef __wasm__
    uint8_t empty = 0;
    return exact_wasm_read(view->handle, from, length, length ? into : &empty) == 0;
#else
    if (length && !view->bytes.data) return false;
    if (from > view->bytes.length || length > view->bytes.length - from) return false;
    if (length) memcpy(into, view->bytes.data + from, length);
    return true;
#endif
}

/* --- Runtime: turns, per-turn arena, concurrent HTTP, spawn, drop hooks, kept tables --- */
typedef struct exact_runtime exact_runtime;
typedef struct exact_call exact_call;
typedef struct exact_kept exact_kept;

typedef struct {
    exact_runtime *rt;
    uint64_t turn;
    exact_view view;
} exact_table;

typedef struct {
    exact_str name;
    exact_str value;
} exact_header;

typedef struct {
    bool ok;
    uint16_t status;
    const exact_header *headers;
    size_t header_count;
    exact_bytes body;
    exact_str error;
    exact_runtime *rt;
} exact_http_reply;

typedef struct {
    exact_str method;
    exact_str url;
    exact_header *headers;
    size_t header_count;
    size_t header_cap;
    const uint8_t *body;
    size_t body_len;
    bool body_owned;
    bool has_timeout;
    uint64_t timeout_ms; /* 0 with has_timeout == true means no timeout */
} exact_http_req;

typedef void (*exact_http_cb)(exact_call *call, const exact_http_reply *reply, void *userdata);
typedef void (*exact_kept_cb)(exact_call *call, exact_kept *kept, void *userdata);
typedef void (*exact_drop_cb)(void *userdata);

typedef struct exact_arena_node_ {
    struct exact_arena_node_ *next;
    uint64_t align_;
} exact_arena_node_;

typedef struct exact_drop_hook_ {
    exact_drop_cb fn;
    void *userdata;
    struct exact_drop_hook_ *next;
} exact_drop_hook_;

struct exact_call {
    uint64_t id;
    exact_runtime *rt;
    bool answered;
    exact_drop_hook_ *drops;
    struct exact_call *next;
};

typedef struct exact_pending_req_ {
    uint64_t call_id;
    uint64_t req_id;
    exact_http_cb on_reply;
    exact_drop_cb on_drop;
    void *userdata;
    struct exact_pending_req_ *next;
} exact_pending_req_;

typedef struct exact_pending_keep_ {
    uint64_t call_id;
    uint64_t handle;
    exact_bytes bytes;
    exact_kept_cb on_kept;
    exact_drop_cb on_drop;
    void *userdata;
    struct exact_pending_keep_ *next;
} exact_pending_keep_;

typedef struct exact_work_item_ {
    uint64_t call_id;
    uint64_t req_id;
    uint8_t kind;
    exact_buf record;
    uint8_t *body;
    size_t body_len;
    bool has_body;
    bool has_timeout;
    uint64_t timeout_ms;
    struct exact_work_item_ *next;
} exact_work_item_;

typedef struct exact_u64_node_ {
    uint64_t value;
    struct exact_u64_node_ *next;
} exact_u64_node_;

typedef struct {
    exact_host host;
    bool turning;
    size_t held_count;
    exact_u64_node_ *free_handles;
    exact_lock_t_ mu;
    exact_cond_t_ cv;
} exact_shared_;

struct exact_kept {
    exact_shared_ *shared;
    uint64_t handle;
    exact_bytes bytes;
    uint8_t *wasm_copy;
    size_t refs;
};

typedef bool (*exact_dispatch_fn_)(
    void *app, exact_call *call, exact_str source, exact_val_r *args,
    const exact_view *views, size_t view_count
);

typedef struct {
    size_t app_size;
    void (*app_open)(void *app, exact_runtime *rt);
    void (*app_close)(void *app);
    exact_dispatch_fn_ dispatch;
} exact_hooks_;

struct exact_runtime {
    exact_shared_ *shared;
    exact_hooks_ hooks;
    void *app;
    bool after_failure;
    bool reopen;
    uint64_t turn_seq;
    uint64_t next_req;
    exact_call *calls;
    exact_pending_req_ *reqs;
    exact_pending_keep_ *keeps;
    exact_u64_node_ *keep_queue;
    exact_work_item_ *work_head;
    exact_work_item_ *work_tail;
    exact_arena_node_ *arena;
    /* Output batch buffers alive until release(). */
    exact_buf out_records;
    exact_view *out_views;
    uint8_t **out_bodies;
    size_t out_view_count;
};

static inline void *exact_arena_alloc(exact_runtime *rt, size_t n) {
    size_t aligned = n ? ((n + 7u) & ~(size_t)7u) : 8u;
    exact_arena_node_ *node = (exact_arena_node_ *)malloc(sizeof(exact_arena_node_) + aligned);
    if (!node) abort();
    node->next = rt->arena;
    rt->arena = node;
    return (void *)(node + 1);
}

static inline void exact_arena_clear_(exact_runtime *rt) {
    exact_arena_node_ *cur = rt->arena;
    while (cur) {
        exact_arena_node_ *next = cur->next;
        free(cur);
        cur = next;
    }
    rt->arena = NULL;
}

static inline exact_runtime *exact_call_runtime(exact_call *call) { return call->rt; }
static inline void *exact_call_app(exact_call *call) { return call->rt->app; }
static inline bool exact_after_failure(exact_runtime *rt) { return rt->after_failure; }
static inline void exact_reopen(exact_runtime *rt) { rt->reopen = true; }

static inline exact_str exact_http_reply_header(const exact_http_reply *reply, const char *name) {
    size_t n = strlen(name);
    for (size_t i = 0; i < reply->header_count; i++) {
        exact_str k = reply->headers[i].name;
        if (k.len != n) continue;
        bool eq = true;
        for (size_t j = 0; j < n; j++) {
            char a = k.data[j], b = name[j];
            if (a >= 'A' && a <= 'Z') a = (char)(a - 'A' + 'a');
            if (b >= 'A' && b <= 'Z') b = (char)(b - 'A' + 'a');
            if (a != b) { eq = false; break; }
        }
        if (eq) return reply->headers[i].value;
    }
    exact_str none = { NULL, 0 };
    return none;
}

static inline exact_http_req exact_http_request(const char *method, const char *url) {
    exact_http_req r;
    memset(&r, 0, sizeof(r));
    r.method = exact_str_from_cstr(method);
    r.url = exact_str_from_cstr(url);
    return r;
}
static inline exact_http_req exact_http_get(const char *url) { return exact_http_request("GET", url); }
static inline exact_http_req exact_http_post(const char *url) { return exact_http_request("POST", url); }
static inline exact_http_req exact_http_put(const char *url) { return exact_http_request("PUT", url); }
static inline exact_http_req exact_http_patch(const char *url) { return exact_http_request("PATCH", url); }
static inline exact_http_req exact_http_delete(const char *url) { return exact_http_request("DELETE", url); }

static inline void exact_http_header_str(exact_http_req *req, exact_str name, exact_str value) {
    if (req->header_count == req->header_cap) {
        size_t cap = req->header_cap ? req->header_cap * 2u : 4u;
        req->headers = (exact_header *)realloc(req->headers, cap * sizeof(exact_header));
        if (!req->headers) abort();
        req->header_cap = cap;
    }
    req->headers[req->header_count].name = name;
    req->headers[req->header_count].value = value;
    req->header_count++;
}
static inline void exact_http_header(exact_http_req *req, const char *name, const char *value) {
    exact_http_header_str(req, exact_str_from_cstr(name), exact_str_from_cstr(value));
}
static inline void exact_http_body(exact_http_req *req, const uint8_t *data, size_t len) {
    if (req->body_owned) free((void *)req->body);
    req->body = data;
    req->body_len = len;
    req->body_owned = false;
}
static inline void exact_http_body_take(exact_http_req *req, exact_buf *buf) {
    if (req->body_owned) free((void *)req->body);
    req->body = buf->data ? buf->data : (const uint8_t *)"";
    req->body_len = buf->len;
    req->body_owned = buf->data != NULL;
    buf->data = NULL;
    buf->len = 0;
    buf->cap = 0;
}
static inline void exact_http_json_take(exact_http_req *req, exact_buf *buf) {
    exact_http_body_take(req, buf);
    bool has_ct = false;
    for (size_t i = 0; i < req->header_count; i++) {
        if (req->headers[i].name.len == 12u) {
            const char *k = req->headers[i].name.data;
            const char *ct = "content-type";
            bool eq = true;
            for (size_t j = 0; j < 12u; j++) {
                char a = (k[j] >= 'A' && k[j] <= 'Z') ? (char)(k[j] - 'A' + 'a') : k[j];
                if (a != ct[j]) { eq = false; break; }
            }
            if (eq) { has_ct = true; break; }
        }
    }
    if (!has_ct) exact_http_header(req, "Content-Type", "application/json");
}
static inline void exact_http_json_bytes(exact_http_req *req, const uint8_t *data, size_t len) {
    exact_http_body(req, data, len);
    bool has_ct = false;
    for (size_t i = 0; i < req->header_count; i++) {
        if (req->headers[i].name.len == 12u) {
            const char *k = req->headers[i].name.data;
            const char *ct = "content-type";
            bool eq = true;
            for (size_t j = 0; j < 12u; j++) {
                char a = (k[j] >= 'A' && k[j] <= 'Z') ? (char)(k[j] - 'A' + 'a') : k[j];
                if (a != ct[j]) { eq = false; break; }
            }
            if (eq) { has_ct = true; break; }
        }
    }
    if (!has_ct) exact_http_header(req, "Content-Type", "application/json");
}
static inline void exact_http_timeout_ms(exact_http_req *req, uint64_t ms) {
    req->has_timeout = true;
    req->timeout_ms = ms ? ms : 1u;
}
static inline void exact_http_no_timeout(exact_http_req *req) {
    req->has_timeout = true;
    req->timeout_ms = 0;
}
static inline void exact_http_req_free(exact_http_req *req) {
    free(req->headers);
    if (req->body_owned) free((void *)req->body);
    memset(req, 0, sizeof(*req));
}

static inline void exact_work_push_(exact_runtime *rt, exact_work_item_ *item) {
    item->next = NULL;
    if (rt->work_tail) rt->work_tail->next = item;
    else rt->work_head = item;
    rt->work_tail = item;
}

static inline void exact_call_on_drop(exact_call *call, exact_drop_cb fn, void *userdata) {
    if (!call || !fn) return;
    exact_drop_hook_ *h = (exact_drop_hook_ *)malloc(sizeof(exact_drop_hook_));
    if (!h) abort();
    h->fn = fn;
    h->userdata = userdata;
    h->next = call->drops;
    call->drops = h;
}

static inline void exact_call_unlink_(exact_runtime *rt, exact_call *call, bool run_drops) {
    for (exact_call **p = &rt->calls; *p; p = &(*p)->next) {
        if (*p == call) { *p = call->next; break; }
    }
    exact_drop_hook_ *h = call->drops;
    while (h) {
        exact_drop_hook_ *next = h->next;
        if (run_drops && h->fn) h->fn(h->userdata);
        free(h);
        h = next;
    }
    free(call);
}

static inline exact_call *exact_call_find_(exact_runtime *rt, uint64_t id) {
    for (exact_call *c = rt->calls; c; c = c->next) {
        if (c->id == id) return c;
    }
    return NULL;
}

static inline void exact_answer_encoded_(exact_call *call, const uint8_t *val, size_t val_len) {
    if (!call || call->answered) return;
    call->answered = true;
    exact_runtime *rt = call->rt;
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->kind = EXACT_ANSWER;
    exact_val_w_list(&item->record, 3u);
    exact_val_w_f64(&item->record, (double)EXACT_ANSWER);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_buf_append(&item->record, val, val_len);
    exact_work_push_(rt, item);
    exact_call_unlink_(rt, call, false);
}

static inline void exact_fail_str(exact_call *call, exact_str code, exact_str message) {
    if (!call || call->answered) return;
    call->answered = true;
    exact_runtime *rt = call->rt;
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->kind = EXACT_FAIL;
    exact_val_w_list(&item->record, 4u);
    exact_val_w_f64(&item->record, (double)EXACT_FAIL);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_val_w_str(&item->record, code);
    exact_val_w_str(&item->record, message);
    exact_work_push_(rt, item);
    exact_call_unlink_(rt, call, false);
}

static inline void exact_fail(exact_call *call, const char *code, const char *message) {
    exact_fail_str(call, exact_str_from_cstr(code), exact_str_from_cstr(message));
}

static inline void exact_http_send_impl_(
    exact_runtime *rt, uint64_t call_id, const exact_http_req *req,
    exact_http_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    uint64_t req_id = ++rt->next_req;
    exact_pending_req_ *p = (exact_pending_req_ *)calloc(1, sizeof(exact_pending_req_));
    if (!p) abort();
    p->call_id = call_id;
    p->req_id = req_id;
    p->on_reply = on_reply;
    p->on_drop = on_drop;
    p->userdata = userdata;
    p->next = rt->reqs;
    rt->reqs = p;

    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call_id;
    item->req_id = req_id;
    item->kind = EXACT_SEND;
    exact_val_w_list(&item->record, 8u);
    exact_val_w_f64(&item->record, (double)EXACT_SEND);
    exact_val_w_f64(&item->record, (double)call_id);
    exact_val_w_f64(&item->record, (double)req_id);
    exact_val_w_str(&item->record, req->method);
    exact_val_w_str(&item->record, req->url);
    exact_val_w_list(&item->record, (uint32_t)req->header_count);
    for (size_t i = 0; i < req->header_count; i++) {
        exact_val_w_list(&item->record, 2u);
        exact_val_w_str(&item->record, req->headers[i].name);
        exact_val_w_str(&item->record, req->headers[i].value);
    }
    if (req->body && req->body_len > 0) {
        item->body = (uint8_t *)malloc(req->body_len);
        if (!item->body) abort();
        memcpy(item->body, req->body, req->body_len);
        item->body_len = req->body_len;
        item->has_body = true;
    } else if (req->body != NULL) {
        item->has_body = true;
        item->body_len = 0;
    }
    item->has_timeout = req->has_timeout;
    item->timeout_ms = req->timeout_ms;
    exact_work_push_(rt, item);
}

static inline void exact_http_send_with_drop(
    exact_call *call, exact_http_req *req,
    exact_http_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    exact_http_send_impl_(call->rt, call->id, req, on_reply, on_drop, userdata);
    exact_http_req_free(req);
}

static inline void exact_http_send(
    exact_call *call, exact_http_req *req, exact_http_cb on_reply, void *userdata
) {
    exact_http_send_with_drop(call, req, on_reply, NULL, userdata);
}

static inline void exact_http_spawn(
    exact_runtime *rt, exact_http_req *req,
    exact_http_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    exact_http_send_impl_(rt, EXACT_SESSION, req, on_reply, on_drop, userdata);
    exact_http_req_free(req);
}

static inline void exact_table_keep(
    exact_call *call, exact_table t,
    exact_kept_cb on_kept, exact_drop_cb on_drop, void *userdata
) {
    exact_runtime *rt = call->rt;
    if (t.rt != rt || t.turn != rt->turn_seq) {
        if (on_kept) on_kept(call, NULL, userdata);
        return;
    }
    bool already = false;
    for (exact_u64_node_ *q = rt->keep_queue; q; q = q->next) {
        if (q->value == t.view.handle) { already = true; break; }
    }
    if (!already) {
        exact_u64_node_ *q = (exact_u64_node_ *)malloc(sizeof(exact_u64_node_));
        if (!q) abort();
        q->value = t.view.handle;
        q->next = rt->keep_queue;
        rt->keep_queue = q;
    }
    exact_pending_keep_ *k = (exact_pending_keep_ *)calloc(1, sizeof(exact_pending_keep_));
    if (!k) abort();
    k->call_id = call->id;
    k->handle = t.view.handle;
    k->bytes = t.view.bytes;
    k->on_kept = on_kept;
    k->on_drop = on_drop;
    k->userdata = userdata;
    k->next = rt->keeps;
    rt->keeps = k;
}

static inline exact_bytes exact_table_bytes_(exact_table t) {
    if (t.view.bytes.length == 0) {
        exact_bytes empty = { NULL, 0 };
        return empty;
    }
#ifdef __wasm__
    uint8_t *buf = (uint8_t *)exact_arena_alloc(t.rt, t.view.bytes.length);
    if (!exact_view_read(&t.view, 0, t.view.bytes.length, buf)) {
        exact_bytes empty = { NULL, 0 };
        return empty;
    }
    exact_bytes out = { buf, t.view.bytes.length };
    return out;
#else
    return t.view.bytes;
#endif
}

static inline exact_bytes exact_kept_bytes(exact_kept *k) {
    if (!k) { exact_bytes e = { NULL, 0 }; return e; }
#ifdef __wasm__
    if (!k->wasm_copy && k->bytes.length > 0) {
        k->wasm_copy = (uint8_t *)malloc(k->bytes.length);
        if (!k->wasm_copy) abort();
        if (exact_wasm_read(k->handle, 0, k->bytes.length, k->wasm_copy) != 0) {
            free(k->wasm_copy);
            k->wasm_copy = NULL;
            exact_bytes e = { NULL, 0 };
            return e;
        }
    }
    exact_bytes out = { k->wasm_copy, k->bytes.length };
    return out;
#else
    return k->bytes;
#endif
}

static inline void exact_kept_release(exact_kept *k) {
    if (!k) return;
    exact_shared_ *sh = k->shared;
    exact_lock_acquire_(&sh->mu);
    size_t rem = --k->refs;
    if (rem == 0) {
        exact_u64_node_ *node = (exact_u64_node_ *)malloc(sizeof(exact_u64_node_));
        if (!node) abort();
        node->value = k->handle;
        node->next = sh->free_handles;
        sh->free_handles = node;
        if (sh->held_count > 0) sh->held_count--;
        bool turning = sh->turning;
        exact_cond_broadcast_(&sh->cv);
        exact_lock_release_(&sh->mu);
#ifndef __wasm__
        if (!turning && sh->host.wake) sh->host.wake(sh->host.context, sh->host.opening);
#else
        if (!turning) exact_wasm_wake(sh->host.opening);
#endif
        free(k->wasm_copy);
        free(k);
        return;
    }
    exact_lock_release_(&sh->mu);
}

/* --- Core open / turn / release / close implementation --- */
static inline void *exact_rt_open_(const exact_host *host, exact_hooks_ hooks) {
    if (!host) return NULL;
    exact_runtime *rt = (exact_runtime *)calloc(1, sizeof(exact_runtime));
    exact_shared_ *sh = (exact_shared_ *)calloc(1, sizeof(exact_shared_));
    if (!rt || !sh) { free(rt); free(sh); return NULL; }
    sh->host = *host;
    exact_lock_init_(&sh->mu);
    exact_cond_init_(&sh->cv);
    rt->shared = sh;
    rt->hooks = hooks;
    return rt;
}

static inline void exact_rt_release_(void *raw) {
    exact_runtime *rt = (exact_runtime *)raw;
    if (!rt) return;
    exact_buf_free(&rt->out_records);
    for (size_t i = 0; i < rt->out_view_count; i++) free(rt->out_bodies[i]);
    free(rt->out_bodies);
    free(rt->out_views);
    rt->out_bodies = NULL;
    rt->out_views = NULL;
    rt->out_view_count = 0;
}

static inline void exact_rt_drop_call_(exact_runtime *rt, uint64_t call_id) {
    for (exact_work_item_ **p = &rt->work_head; *p; ) {
        if ((*p)->call_id == call_id) {
            exact_work_item_ *d = *p;
            *p = d->next;
            exact_buf_free(&d->record);
            free(d->body);
            free(d);
        } else {
            p = &(*p)->next;
        }
    }
    rt->work_tail = NULL;
    for (exact_work_item_ *w = rt->work_head; w; w = w->next) rt->work_tail = w;

    for (exact_pending_req_ **p = &rt->reqs; *p; ) {
        if ((*p)->call_id == call_id) {
            exact_pending_req_ *d = *p;
            *p = d->next;
            if (d->on_drop) d->on_drop(d->userdata);
            free(d);
        } else {
            p = &(*p)->next;
        }
    }
    for (exact_pending_keep_ **p = &rt->keeps; *p; ) {
        if ((*p)->call_id == call_id) {
            exact_pending_keep_ *d = *p;
            *p = d->next;
            if (d->on_drop) d->on_drop(d->userdata);
            free(d);
        } else {
            p = &(*p)->next;
        }
    }
    exact_call *c = exact_call_find_(rt, call_id);
    if (c) exact_call_unlink_(rt, c, true);
}

static inline int32_t exact_rt_turn_(void *raw, const exact_batch *events, exact_batch *work) {
    exact_runtime *rt = (exact_runtime *)raw;
    if (!rt || !events || !work) return 2;
    work->records.data = NULL;
    work->records.length = 0;
    work->views = NULL;
    work->view_count = 0;

    exact_lock_acquire_(&rt->shared->mu);
    rt->shared->turning = true;
    exact_lock_release_(&rt->shared->mu);

    exact_val_r r = { events->records.data, events->records.length, 0 };
    uint32_t count = 0;
    if (events->records.length > 0) {
        if (!exact_val_r_list(&r, &count)) { exact_arena_clear_(rt); return 2; }
    }
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 0;
        double kind_f = 0.0;
        if (!exact_val_r_list(&r, &fields) || fields < 1u || !exact_val_r_f64(&r, &kind_f)) {
            exact_arena_clear_(rt);
            return 2;
        }
        int kind = (int)kind_f;
        if (kind == EXACT_OPENED && fields == 2u) {
            bool af = false;
            if (!exact_val_r_bool(&r, &af)) { exact_arena_clear_(rt); return 2; }
            rt->after_failure = af;
            if (rt->hooks.app_size > 0) {
                rt->app = calloc(1, rt->hooks.app_size);
                if (!rt->app) abort();
            }
            if (rt->hooks.app_open) rt->hooks.app_open(rt->app, rt);
        } else if (kind == EXACT_CALL && fields == 5u) {
            double id_f = 0.0;
            exact_str source = { NULL, 0 };
            if (!exact_val_r_f64(&r, &id_f) || !exact_val_r_str(&r, &source)) {
                exact_arena_clear_(rt);
                return 2;
            }
            size_t args_start = r.pos;
            if (!exact_val_r_skip(&r)) { exact_arena_clear_(rt); return 2; }
            size_t args_end = r.pos;
            uint32_t place_count = 0;
            if (!exact_val_r_list(&r, &place_count)) { exact_arena_clear_(rt); return 2; }
            exact_view *tables = place_count
                ? (exact_view *)exact_arena_alloc(rt, place_count * sizeof(exact_view))
                : NULL;
            for (uint32_t t = 0; t < place_count; t++) {
                double pf = 0.0;
                if (!exact_val_r_f64(&r, &pf) || (size_t)pf >= events->view_count) {
                    exact_arena_clear_(rt);
                    return 2;
                }
                tables[t] = events->views[(size_t)pf];
            }
            exact_call *call = (exact_call *)calloc(1, sizeof(exact_call));
            if (!call) abort();
            call->id = (uint64_t)id_f;
            call->rt = rt;
            call->next = rt->calls;
            rt->calls = call;
            exact_val_r args_r = { r.data + args_start, args_end - args_start, 0 };
            if (!rt->hooks.dispatch || !rt->hooks.dispatch(rt->app, call, source, &args_r, tables, place_count)) {
                exact_fail_str(call, exact_str_lit("E_UNKNOWN"), source);
            }
        } else if (kind == EXACT_DROPPED && fields == 2u) {
            double id_f = 0.0;
            if (!exact_val_r_f64(&r, &id_f)) { exact_arena_clear_(rt); return 2; }
            exact_rt_drop_call_(rt, (uint64_t)id_f);
        } else if (kind == EXACT_REPLY && fields == 5u) {
            double req_f = 0.0, status_f = 0.0, place_f = 0.0;
            uint32_t hcount = 0;
            if (!exact_val_r_f64(&r, &req_f) || !exact_val_r_f64(&r, &status_f)
                || !exact_val_r_list(&r, &hcount)) {
                exact_arena_clear_(rt);
                return 2;
            }
            exact_header *hdrs = hcount
                ? (exact_header *)exact_arena_alloc(rt, hcount * sizeof(exact_header))
                : NULL;
            for (uint32_t h = 0; h < hcount; h++) {
                uint32_t pair = 0;
                if (!exact_val_r_list(&r, &pair) || pair != 2u
                    || !exact_val_r_str(&r, &hdrs[h].name)
                    || !exact_val_r_str(&r, &hdrs[h].value)) {
                    exact_arena_clear_(rt);
                    return 2;
                }
            }
            if (!exact_val_r_f64(&r, &place_f) || (size_t)place_f >= events->view_count) {
                exact_arena_clear_(rt);
                return 2;
            }
            const exact_view *v = &events->views[(size_t)place_f];
            exact_bytes body = { NULL, v->bytes.length };
            if (v->bytes.length > 0) {
#ifdef __wasm__
                uint8_t *copy = (uint8_t *)exact_arena_alloc(rt, v->bytes.length);
                if (!exact_view_read(v, 0, v->bytes.length, copy)) {
                    exact_arena_clear_(rt);
                    return 2;
                }
                body.data = copy;
#else
                body.data = v->bytes.data;
#endif
            }
            uint64_t req_id = (uint64_t)req_f;
            exact_pending_req_ *hit = NULL;
            for (exact_pending_req_ **p = &rt->reqs; *p; p = &(*p)->next) {
                if ((*p)->req_id == req_id) { hit = *p; *p = hit->next; break; }
            }
            if (hit) {
                exact_call *call = (hit->call_id == EXACT_SESSION)
                    ? NULL : exact_call_find_(rt, hit->call_id);
                if (hit->call_id == EXACT_SESSION || call != NULL) {
                    exact_http_reply rep;
                    rep.ok = true;
                    rep.status = (uint16_t)status_f;
                    rep.headers = hdrs;
                    rep.header_count = hcount;
                    rep.body = body;
                    rep.error = exact_str_lit("");
                    rep.rt = rt;
                    if (hit->on_reply) hit->on_reply(call, &rep, hit->userdata);
                } else if (hit->on_drop) {
                    hit->on_drop(hit->userdata);
                }
                free(hit);
            }
        } else if (kind == EXACT_REPLY_FAILED && fields == 3u) {
            double req_f = 0.0;
            exact_str why = { NULL, 0 };
            if (!exact_val_r_f64(&r, &req_f) || !exact_val_r_str(&r, &why)) {
                exact_arena_clear_(rt);
                return 2;
            }
            uint64_t req_id = (uint64_t)req_f;
            exact_pending_req_ *hit = NULL;
            for (exact_pending_req_ **p = &rt->reqs; *p; p = &(*p)->next) {
                if ((*p)->req_id == req_id) { hit = *p; *p = hit->next; break; }
            }
            if (hit) {
                exact_call *call = (hit->call_id == EXACT_SESSION)
                    ? NULL : exact_call_find_(rt, hit->call_id);
                if (hit->call_id == EXACT_SESSION || call != NULL) {
                    exact_http_reply rep;
                    memset(&rep, 0, sizeof(rep));
                    rep.ok = false;
                    rep.error = why;
                    rep.rt = rt;
                    if (hit->on_reply) hit->on_reply(call, &rep, hit->userdata);
                } else if (hit->on_drop) {
                    hit->on_drop(hit->userdata);
                }
                free(hit);
            }
        } else if (kind == EXACT_KEPT && fields == 3u) {
            double h_f = 0.0;
            bool ok = false;
            if (!exact_val_r_f64(&r, &h_f) || !exact_val_r_bool(&r, &ok)) {
                exact_arena_clear_(rt);
                return 2;
            }
            uint64_t handle = (uint64_t)h_f;
            exact_pending_keep_ *matched = NULL;
            size_t mcount = 0;
            for (exact_pending_keep_ **p = &rt->keeps; *p; ) {
                if ((*p)->handle == handle) {
                    exact_pending_keep_ *k = *p;
                    *p = k->next;
                    k->next = matched;
                    matched = k;
                    mcount++;
                } else {
                    p = &(*p)->next;
                }
            }
            exact_kept *kept = NULL;
            if (ok && mcount > 0) {
                kept = (exact_kept *)calloc(1, sizeof(exact_kept));
                if (!kept) abort();
                kept->shared = rt->shared;
                kept->handle = handle;
                kept->bytes = matched->bytes;
                kept->refs = mcount;
                exact_lock_acquire_(&rt->shared->mu);
                rt->shared->held_count++;
                exact_lock_release_(&rt->shared->mu);
            }
            while (matched) {
                exact_pending_keep_ *k = matched;
                matched = k->next;
                exact_call *call = exact_call_find_(rt, k->call_id);
                if (call && k->on_kept) {
                    k->on_kept(call, kept, k->userdata);
                } else {
                    if (kept) exact_kept_release(kept);
                    if (k->on_drop) k->on_drop(k->userdata);
                }
                free(k);
            }
        } else {
            for (uint32_t f = 1u; f < fields; f++) {
                if (!exact_val_r_skip(&r)) { exact_arena_clear_(rt); return 2; }
            }
        }
    }

    /* Emit work records. On wasm32, split across turns under EXACT_WASM_RECORDS / EXACT_WASM_BYTES;
     * native hosts impose no batch record or byte limit. */
    exact_buf_init(&rt->out_records);
    exact_val_w_list(&rt->out_records, 0u);
    uint32_t emitted = 0;
    size_t body_bytes = 0;
#ifdef __wasm__
    size_t room = EXACT_WASM_RECORDS - 1u;
    size_t max_bytes = EXACT_WASM_BYTES;
    size_t max_records = EXACT_WASM_RECORDS;
#else
    size_t room = (size_t)UINT32_MAX - 1u;
    size_t max_bytes = SIZE_MAX;
    size_t max_records = (size_t)UINT32_MAX;
#endif
    bool more = false;

    while (rt->keep_queue && emitted < room) {
        exact_u64_node_ *q = rt->keep_queue;
        rt->keep_queue = q->next;
        exact_val_w_list(&rt->out_records, 2u);
        exact_val_w_f64(&rt->out_records, (double)EXACT_KEEP);
        exact_val_w_f64(&rt->out_records, (double)q->value);
        emitted++;
        free(q);
    }

    exact_u64_node_ *frees = NULL;
    exact_lock_acquire_(&rt->shared->mu);
    frees = rt->shared->free_handles;
    rt->shared->free_handles = NULL;
    exact_lock_release_(&rt->shared->mu);
    while (frees && emitted < room) {
        exact_u64_node_ *n = frees;
        frees = n->next;
        exact_val_w_list(&rt->out_records, 2u);
        exact_val_w_f64(&rt->out_records, (double)EXACT_RELEASE);
        exact_val_w_f64(&rt->out_records, (double)n->value);
        emitted++;
        free(n);
    }
    if (frees) {
        more = true;
        exact_lock_acquire_(&rt->shared->mu);
        exact_u64_node_ *tail = frees;
        while (tail->next) tail = tail->next;
        tail->next = rt->shared->free_handles;
        rt->shared->free_handles = frees;
        exact_lock_release_(&rt->shared->mu);
    }

    size_t view_cap = 0;
    while (rt->work_head) {
        exact_work_item_ *item = rt->work_head;
        size_t extra_rec = item->record.len + (item->kind == EXACT_SEND ? 20u : 0u);
        size_t extra_body = item->has_body ? item->body_len : 0u;
        size_t projected = rt->out_records.len + extra_rec + body_bytes + extra_body + 64u;
        if (emitted >= room || projected > max_bytes) {
            if (emitted == 0) {
                /* Single item too large by itself: fail it cleanly. */
                rt->work_head = item->next;
                if (!rt->work_head) rt->work_tail = NULL;
                if (item->kind == EXACT_SEND) {
                    exact_pending_req_ *hit = NULL;
                    for (exact_pending_req_ **p = &rt->reqs; *p; p = &(*p)->next) {
                        if ((*p)->req_id == item->req_id) { hit = *p; *p = hit->next; break; }
                    }
                    if (hit) {
                        exact_call *c = hit->call_id == EXACT_SESSION ? NULL : exact_call_find_(rt, hit->call_id);
                        exact_http_reply rep;
                        memset(&rep, 0, sizeof(rep));
                        rep.ok = false;
                        rep.error = exact_str_lit("it is larger than Exact takes from a library at once");
                        rep.rt = rt;
                        if (hit->on_reply && (hit->call_id == EXACT_SESSION || c)) {
                            hit->on_reply(c, &rep, hit->userdata);
                        } else if (hit->on_drop) {
                            hit->on_drop(hit->userdata);
                        }
                        free(hit);
                    }
                } else {
                    exact_val_w_list(&rt->out_records, 4u);
                    exact_val_w_f64(&rt->out_records, (double)EXACT_FAIL);
                    exact_val_w_f64(&rt->out_records, (double)item->call_id);
                    exact_val_w_cstr(&rt->out_records, "E_TOO_LARGE");
                    exact_val_w_cstr(&rt->out_records, "it is larger than Exact takes from a library at once");
                    emitted++;
                }
                exact_buf_free(&item->record);
                free(item->body);
                free(item);
                continue;
            }
            more = true;
            break;
        }
        rt->work_head = item->next;
        if (!rt->work_head) rt->work_tail = NULL;

        exact_buf_append(&rt->out_records, item->record.data, item->record.len);
        if (item->kind == EXACT_SEND) {
            if (item->has_body) {
                if (rt->out_view_count == view_cap) {
                    view_cap = view_cap ? view_cap * 2u : 8u;
                    rt->out_views = (exact_view *)realloc(rt->out_views, view_cap * sizeof(exact_view));
                    rt->out_bodies = (uint8_t **)realloc(rt->out_bodies, view_cap * sizeof(uint8_t *));
                    if (!rt->out_views || !rt->out_bodies) abort();
                }
                size_t place = rt->out_view_count++;
                rt->out_views[place].handle = 0;
                rt->out_views[place].bytes.data = item->body;
                rt->out_views[place].bytes.length = item->body_len;
                rt->out_bodies[place] = item->body;
                item->body = NULL;
                body_bytes += item->body_len;
                exact_val_w_some(&rt->out_records);
                exact_val_w_f64(&rt->out_records, (double)place);
            } else {
                exact_val_w_none(&rt->out_records);
            }
            if (item->has_timeout) {
                exact_val_w_some(&rt->out_records);
                exact_val_w_f64(&rt->out_records, (double)item->timeout_ms);
            } else {
                exact_val_w_none(&rt->out_records);
            }
        }
        emitted++;
        exact_buf_free(&item->record);
        free(item->body);
        free(item);
    }

    if (rt->reopen) {
        exact_val_w_list(&rt->out_records, 1u);
        exact_val_w_f64(&rt->out_records, (double)EXACT_REOPEN);
        emitted++;
        rt->reopen = false;
    } else if (more) {
        exact_val_w_list(&rt->out_records, 1u);
        exact_val_w_f64(&rt->out_records, (double)EXACT_AGAIN);
        emitted++;
    }

    exact_lock_acquire_(&rt->shared->mu);
    rt->shared->turning = false;
    bool late_free = rt->shared->free_handles != NULL;
    exact_lock_release_(&rt->shared->mu);
    if (late_free && !more && emitted < max_records) {
        exact_val_w_list(&rt->out_records, 1u);
        exact_val_w_f64(&rt->out_records, (double)EXACT_AGAIN);
        emitted++;
    }

    rt->turn_seq++;
    exact_arena_clear_(rt);

    if (emitted > 0) {
        memcpy(rt->out_records.data + 1u, &emitted, 4u);
        work->records.data = rt->out_records.data;
        work->records.length = rt->out_records.len;
        work->views = rt->out_views;
        work->view_count = rt->out_view_count;
    } else {
        exact_buf_free(&rt->out_records);
    }
    return 0;
}

static inline void exact_rt_close_(void *raw) {
    exact_runtime *rt = (exact_runtime *)raw;
    if (!rt) return;
    while (rt->reqs) {
        exact_pending_req_ *p = rt->reqs;
        rt->reqs = p->next;
        if (p->on_drop) p->on_drop(p->userdata);
        free(p);
    }
    while (rt->keeps) {
        exact_pending_keep_ *k = rt->keeps;
        rt->keeps = k->next;
        if (k->on_drop) k->on_drop(k->userdata);
        free(k);
    }
    while (rt->calls) exact_call_unlink_(rt, rt->calls, true);
    while (rt->work_head) {
        exact_work_item_ *w = rt->work_head;
        rt->work_head = w->next;
        exact_buf_free(&w->record);
        free(w->body);
        free(w);
    }
    while (rt->keep_queue) {
        exact_u64_node_ *q = rt->keep_queue;
        rt->keep_queue = q->next;
        free(q);
    }
    if (rt->hooks.app_close && rt->app) rt->hooks.app_close(rt->app);
    free(rt->app);
    exact_arena_clear_(rt);
    exact_rt_release_(rt);
    exact_shared_ *sh = rt->shared;
#ifndef __wasm__
    exact_lock_acquire_(&sh->mu);
    while (sh->held_count > 0) exact_cond_wait_(&sh->cv, &sh->mu);
    exact_lock_release_(&sh->mu);
    exact_cond_destroy_(&sh->cv);
    exact_lock_destroy_(&sh->mu);
#endif
    while (sh->free_handles) {
        exact_u64_node_ *f = sh->free_handles;
        sh->free_handles = f->next;
        free(f);
    }
    free(sh);
    free(rt);
}

/* --- Export encoder (sources + direct functions with SHA-256 type digests) --- */
static inline void exact_app_encode_exports_all_(
    exact_library *lib,
    const char *const *sources, uint32_t source_count,
    const char *const *fn_names, const char *const *fn_digests,
    const exact_direct_fn *fn_ptrs, uint32_t fn_count
) {
    exact_buf b;
    exact_buf_init(&b);
    exact_val_w_list(&b, source_count + fn_count);
    for (uint32_t i = 0; i < source_count; i++) {
        exact_val_w_list(&b, 3u);
        exact_val_w_f64(&b, (double)EXACT_EXPORT_SOURCE);
        exact_val_w_cstr(&b, sources[i]);
        exact_val_w_cstr(&b, "");
    }
    for (uint32_t i = 0; i < fn_count; i++) {
        exact_val_w_list(&b, 3u);
        exact_val_w_f64(&b, (double)EXACT_EXPORT_FUNCTION);
        exact_val_w_cstr(&b, fn_names[i]);
        exact_val_w_cstr(&b, fn_digests[i]);
    }
    lib->exports.data = b.data;
    lib->exports.length = b.len;
    lib->functions = (const void *const *)fn_ptrs;
    lib->function_count = fn_count;
}

#ifndef EXACT_DROP_VIEW
#define EXACT_DROP_VIEW NULL
#endif

/* --- Internal entry emission macro used by generated `exact_types.h` --- */
#ifdef __wasm__
#define EXACT_EMIT_LIBRARY_NAMED_(SYM, OPEN_FN, TURN_FN, RELEASE_FN, CLOSE_FN, SRCS, NSRCS, FNNAMES, FNDIGESTS, FNPTRS, NFNS) \
    static exact_library exact_app_library_ = {                                                   \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                         \
        (OPEN_FN), (TURN_FN), (RELEASE_FN), (CLOSE_FN), (EXACT_DROP_VIEW)};                       \
    static uint8_t *exact_app_reserve_buf_;                                                       \
    static size_t exact_app_reserve_cap_;                                                         \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_library")))                                 \
    const exact_library *exact_wasm_library(void) {                                               \
        if (!exact_app_library_.exports.data) {                                                   \
            exact_app_encode_exports_all_(                                                        \
                &exact_app_library_, (SRCS), (NSRCS), (FNNAMES), (FNDIGESTS), (FNPTRS), (NFNS));  \
        }                                                                                         \
        return &exact_app_library_;                                                               \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_reserve")))                                 \
    void *exact_wasm_reserve(size_t length) {                                                     \
        size_t need = length ? length : 16u;                                                      \
        if (need > exact_app_reserve_cap_) {                                                      \
            uint8_t *grown = (uint8_t *)realloc(exact_app_reserve_buf_, need);                    \
            if (!grown) return NULL;                                                              \
            exact_app_reserve_buf_ = grown;                                                       \
            exact_app_reserve_cap_ = need;                                                        \
        }                                                                                         \
        return exact_app_reserve_buf_;                                                            \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_alloc")))                                   \
    void *exact_wasm_alloc(size_t length) {                                                       \
        return malloc(length ? length : 8u);                                                      \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_free")))                                    \
    void exact_wasm_free(void *ptr, size_t length) {                                              \
        (void)length;                                                                             \
        free(ptr);                                                                                \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_open")))                                    \
    void *exact_wasm_open(const exact_host *host) {                                               \
        if (!host) return (OPEN_FN)(NULL);                                                        \
        exact_host bridged = {host->opening, host->context, exact_wasm_wake_trampoline_};         \
        return (OPEN_FN)(&bridged);                                                               \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_turn")))                                    \
    int32_t exact_wasm_turn(void *app, const exact_batch *events, exact_batch *work) {            \
        return (TURN_FN)(app, events, work);                                                      \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_release")))                                 \
    void exact_wasm_release(void *app) { (RELEASE_FN)(app); }                                     \
    EXACT_EXTERN_C_ __attribute__((export_name("exact_close")))                                   \
    void exact_wasm_close(void *app) { (CLOSE_FN)(app); }                                         \
    extern int exact_app_export_end_(void)
#elif defined(_WIN32)
#define EXACT_EMIT_LIBRARY_NAMED_(SYM, OPEN_FN, TURN_FN, RELEASE_FN, CLOSE_FN, SRCS, NSRCS, FNNAMES, FNDIGESTS, FNPTRS, NFNS) \
    static exact_library exact_app_library_ = {                                                   \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                         \
        (OPEN_FN), (TURN_FN), (RELEASE_FN), (CLOSE_FN), (EXACT_DROP_VIEW)};                       \
    static BOOL CALLBACK exact_app_init_once_(PINIT_ONCE once, PVOID param, PVOID *ctx) {         \
        (void)once; (void)param; (void)ctx;                                                       \
        exact_app_encode_exports_all_(                                                            \
            &exact_app_library_, (SRCS), (NSRCS), (FNNAMES), (FNDIGESTS), (FNPTRS), (NFNS));      \
        return TRUE;                                                                              \
    }                                                                                             \
    EXACT_EXTERN_C_ const exact_library *SYM(const exact_platform *platform) {                    \
        (void)platform;                                                                           \
        static INIT_ONCE once = INIT_ONCE_STATIC_INIT;                                            \
        InitOnceExecuteOnce(&once, exact_app_init_once_, NULL, NULL);                             \
        return &exact_app_library_;                                                               \
    }                                                                                             \
    extern int exact_app_export_end_(void)
#else
#define EXACT_EMIT_LIBRARY_NAMED_(SYM, OPEN_FN, TURN_FN, RELEASE_FN, CLOSE_FN, SRCS, NSRCS, FNNAMES, FNDIGESTS, FNPTRS, NFNS) \
    static exact_library exact_app_library_ = {                                                   \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                         \
        (OPEN_FN), (TURN_FN), (RELEASE_FN), (CLOSE_FN), (EXACT_DROP_VIEW)};                       \
    static void exact_app_init_(void) {                                                           \
        exact_app_encode_exports_all_(                                                            \
            &exact_app_library_, (SRCS), (NSRCS), (FNNAMES), (FNDIGESTS), (FNPTRS), (NFNS));      \
    }                                                                                             \
    EXACT_EXTERN_C_ __attribute__((visibility("default"))) const exact_library *SYM(const exact_platform *platform) { \
        (void)platform;                                                                           \
        static pthread_once_t once = PTHREAD_ONCE_INIT;                                           \
        pthread_once(&once, exact_app_init_);                                                     \
        return &exact_app_library_;                                                               \
    }                                                                                             \
    extern int exact_app_export_end_(void)
#endif

#define EXACT_EMIT_LIBRARY_C_(OPEN_FN, TURN_FN, RELEASE_FN, CLOSE_FN, SRCS, NSRCS, FNNAMES, FNDIGESTS, FNPTRS, NFNS) \
    EXACT_EMIT_LIBRARY_NAMED_(exact_library_c, OPEN_FN, TURN_FN, RELEASE_FN, CLOSE_FN, SRCS, NSRCS, FNNAMES, FNDIGESTS, FNPTRS, NFNS)

#endif
