/* Native C11 bridge for ordinary Alien v0.1.1 compiled app code (`app.aln`) (LLP 1279 D1, D4, D6).
 *
 * Provides:
 * - Atomic-refcounted raw IBSL v1 slab buffers (`exact_alien_slab_*`) and thread-safe
 *   `exact_alien_drop_view(handle)` callable from any thread, including after `close`.
 * - Unbounded raw heap allocations (`exact_alien_raw_*`) so native tables are bounded only by
 *   IBSL v1's 4 GiB offsets and host memory, with zero GC heap pressure.
 * - `exact_library` vtable wrappers forwarding `open`/`turn`/`release`/`close` to Alien's
 *   `export-c` entry points with fault containment via `exact_alien_alien_last_error()`. */
#ifndef EXACT_ALIEN_BRIDGE_H
#define EXACT_ALIEN_BRIDGE_H

#include "exact_library.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(_MSC_VER) && !defined(__clang__)
#define EXACT_ALIEN_HIDDEN_
#include <windows.h>
#else
#define EXACT_ALIEN_HIDDEN_ __attribute__((visibility("hidden")))
#include <stdatomic.h>
#endif
#if defined(_MSC_VER) && !defined(__clang__)
typedef volatile long exact_alien_atomic_u32_;
static inline void exact_alien_rc_init_(exact_alien_atomic_u32_ *p, uint32_t v) { *p = (long)v; }
static inline uint32_t exact_alien_rc_inc_(exact_alien_atomic_u32_ *p) {
    return (uint32_t)InterlockedIncrement(p) - 1u;
}
static inline uint32_t exact_alien_rc_dec_(exact_alien_atomic_u32_ *p) {
    return (uint32_t)InterlockedDecrement(p) + 1u;
}
static inline uint32_t exact_alien_rc_load_(const exact_alien_atomic_u32_ *p) {
    return (uint32_t)InterlockedCompareExchange((volatile long *)p, 0, 0);
}
#else
typedef _Atomic uint32_t exact_alien_atomic_u32_;
static inline void exact_alien_rc_init_(exact_alien_atomic_u32_ *p, uint32_t v) {
    atomic_init(p, v);
}
static inline uint32_t exact_alien_rc_inc_(exact_alien_atomic_u32_ *p) {
    return atomic_fetch_add_explicit(p, 1u, memory_order_relaxed);
}
static inline uint32_t exact_alien_rc_dec_(exact_alien_atomic_u32_ *p) {
    return atomic_fetch_sub_explicit(p, 1u, memory_order_acq_rel);
}
static inline uint32_t exact_alien_rc_load_(const exact_alien_atomic_u32_ *p) {
    return atomic_load_explicit(p, memory_order_acquire);
}
#endif

#define EXACT_ALIEN_ERR_PANIC (-1)
#define EXACT_ALIEN_ERR_INVALID (-2)
#define EXACT_ALIEN_ERR_TABLE (-3)
#define EXACT_ALIEN_ERR_UTF8 (-4)

/* Prefixed Alien runtime lifecycle symbols (--lib-prefix exact_alien_). */
extern int32_t exact_alien_alien_lib_init(void);
extern const char *exact_alien_alien_last_error(void);

/* Generated Alien entry exports. */
extern void *exact_alien_exports_ptr(void);
extern uint64_t exact_alien_exports_len(void);
extern void *exact_alien_entry_open(const void *host);
extern int32_t exact_alien_entry_turn(void *app, const void *events, void *work);
extern void exact_alien_entry_release(void *app);
extern void exact_alien_entry_close(void *app);

#define EXACT_ALIEN_SLAB_MAGIC_ 0x4541534Cu

typedef struct {
    exact_alien_atomic_u32_ refcount;
    uint32_t magic;
    uint64_t byte_len;
    /* Followed immediately by 8-byte-aligned IBSL v1 payload bytes. */
} exact_alien_slab_hdr_;

EXACT_ALIEN_HIDDEN_ uint64_t exact_alien_slab_alloc(uint64_t byte_len) {
    size_t sz = (size_t)byte_len;
    if ((uint64_t)sz != byte_len || sz > SIZE_MAX - sizeof(exact_alien_slab_hdr_)) {
        return 0u;
    }
    exact_alien_slab_hdr_ *h =
        (exact_alien_slab_hdr_ *)calloc(1u, sizeof(exact_alien_slab_hdr_) + sz);
    if (!h) return 0u;
    exact_alien_rc_init_(&h->refcount, 1u);
    h->magic = EXACT_ALIEN_SLAB_MAGIC_;
    h->byte_len = byte_len;
    return (uint64_t)(uintptr_t)h;
}

EXACT_ALIEN_HIDDEN_ void *exact_alien_slab_ptr(uint64_t handle) {
    if (handle == 0u) return NULL;
    exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)handle;
    return (void *)(h + 1);
}

EXACT_ALIEN_HIDDEN_ uint64_t exact_alien_slab_len(uint64_t handle) {
    if (handle == 0u) return 0u;
    exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)handle;
    return h->byte_len;
}

EXACT_ALIEN_HIDDEN_ uint64_t exact_alien_slab_retain(uint64_t handle) {
    if (handle == 0u) return 0u;
    exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)handle;
    exact_alien_rc_inc_(&h->refcount);
    return handle;
}

EXACT_ALIEN_HIDDEN_ void exact_alien_slab_release(uint64_t handle) {
    if (handle == 0u) return;
    exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)handle;
    if (exact_alien_rc_dec_(&h->refcount) == 1u) {
        h->magic = 0u;
        free(h);
    }
}

/* Prepares an owned direct-function table argument in C so its refcount is always released
 * by the C wrapper even if the Alien direct function traps before returning. */
static inline int32_t exact_alien_prepare_owned_view_(
    const exact_view *in_v, exact_view *out_v, uint64_t *owned_h
) {
    *out_v = *in_v;
    *owned_h = 0u;
    if (!in_v->bytes.data || in_v->bytes.length < 64u) {
        return 0;
    }
    if (in_v->handle != 0u
        && (uintptr_t)in_v->handle + sizeof(exact_alien_slab_hdr_) == (uintptr_t)in_v->bytes.data) {
        exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)in_v->handle;
        if (h->magic == EXACT_ALIEN_SLAB_MAGIC_ && h->byte_len == in_v->bytes.length) {
            exact_alien_slab_retain(in_v->handle);
            *owned_h = in_v->handle;
            return 0;
        }
    }
    uint64_t sh = exact_alien_slab_alloc((uint64_t)in_v->bytes.length);
    if (sh == 0u) return EXACT_ALIEN_ERR_PANIC;
    void *dst = exact_alien_slab_ptr(sh);
    memcpy(dst, in_v->bytes.data, in_v->bytes.length);
    out_v->handle = sh;
    out_v->bytes.data = (const uint8_t *)dst;
    out_v->bytes.length = in_v->bytes.length;
    *owned_h = sh;
    return 0;
}

EXACT_ALIEN_HIDDEN_ uint32_t exact_alien_slab_refcount(uint64_t handle) {
    if (handle == 0u) return 0u;
    exact_alien_slab_hdr_ *h = (exact_alien_slab_hdr_ *)(uintptr_t)handle;
    return exact_alien_rc_load_(&h->refcount);
}

static void exact_alien_drop_view_(uint64_t handle) {
    exact_alien_slab_release(handle);
}

EXACT_ALIEN_HIDDEN_ void *exact_alien_raw_alloc(uint64_t byte_len) {
    size_t sz = (size_t)byte_len;
    if ((uint64_t)sz != byte_len) return NULL;
    if (sz == 0u) sz = 8u;
    return calloc(1u, sz);
}

EXACT_ALIEN_HIDDEN_ void *exact_alien_raw_realloc(void *ptr, uint64_t byte_len) {
    size_t sz = (size_t)byte_len;
    if ((uint64_t)sz != byte_len) return NULL;
    if (sz == 0u) sz = 8u;
    return realloc(ptr, sz);
}

EXACT_ALIEN_HIDDEN_ void exact_alien_raw_free(void *ptr) {
    free(ptr);
}

EXACT_ALIEN_HIDDEN_ void exact_alien_call_wake(void *wake_fn, void *ctx, uint64_t opening) {
    if (!wake_fn) return;
    typedef void (*wake_t)(void *, uint64_t);
    ((wake_t)wake_fn)(ctx, opening);
}

static void *exact_alien_open_(const exact_host *host) {
    if (exact_alien_alien_lib_init() != 0) return NULL;
    void *app = exact_alien_entry_open(host);
    if (!app || exact_alien_alien_last_error() != NULL) {
        return NULL;
    }
    return app;
}

static int32_t exact_alien_turn_(void *app, const exact_batch *events, exact_batch *work) {
    int32_t rc = exact_alien_entry_turn(app, events, work);
    if (rc != 0 || exact_alien_alien_last_error() != NULL) {
        return rc != 0 ? rc : EXACT_ALIEN_ERR_PANIC;
    }
    return 0;
}

static void exact_alien_release_(void *app) {
    exact_alien_entry_release(app);
}

static void exact_alien_close_(void *app) {
    exact_alien_entry_close(app);
}

#endif
