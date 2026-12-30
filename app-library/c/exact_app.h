/* Helpers and export macro for C app code beside `app.contract` (LLP 1279 D1, D6).
 *
 * Name the app's callbacks and exported sources once:
 *     EXACT_EXPORT(app_open, app_turn, app_release, app_close, "greeting", "addNote");
 * The same file compiles natively (macOS, iOS, Android, Linux, Windows) and to freestanding wasm32 on the web. */
#ifndef EXACT_APP_H
#define EXACT_APP_H

#include "exact_library.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __wasm__
__attribute__((import_module("exact"), import_name("read")))
extern int32_t exact_wasm_read(uint64_t handle, size_t from, size_t length, uint8_t *into);

__attribute__((import_module("exact"), import_name("wake")))
extern void exact_wasm_wake(uint64_t opening);

static void exact_wasm_wake_trampoline_(void *context, uint64_t opening) {
    (void)context;
    exact_wasm_wake(opening);
}

static _Noreturn void abort(void) { __builtin_trap(); }

__attribute__((weak, no_builtin("memcpy")))
void *memcpy(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    for (size_t i = 0; i < n; i++) d[i] = s[i];
    return dst;
}

__attribute__((weak, no_builtin("memmove")))
void *memmove(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    if ((uintptr_t)d < (uintptr_t)s) {
        for (size_t i = 0; i < n; i++) d[i] = s[i];
    } else if ((uintptr_t)d > (uintptr_t)s) {
        for (size_t i = n; i > 0; i--) d[i - 1] = s[i - 1];
    }
    return dst;
}

__attribute__((weak, no_builtin("memset")))
void *memset(void *dst, int c, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    for (size_t i = 0; i < n; i++) d[i] = (uint8_t)c;
    return dst;
}

__attribute__((no_builtin("memcmp")))
static int memcmp(const void *a, const void *b, size_t n) {
    const uint8_t *p = (const uint8_t *)a, *q = (const uint8_t *)b;
    for (size_t i = 0; i < n; i++) {
        if (p[i] != q[i]) return (int)p[i] - (int)q[i];
    }
    return 0;
}

static size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}

extern unsigned char __heap_base;

typedef struct exact_wasm_block_ {
    size_t size;
    struct exact_wasm_block_ *next;
    uint32_t free;
    uint32_t pad;
} exact_wasm_block_t_;

static uintptr_t exact_wasm_brk_;
static exact_wasm_block_t_ *exact_wasm_free_;

static void *malloc(size_t n) {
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

static void free(void *p) {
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

static void *calloc(size_t count, size_t size) {
    if (count && size > SIZE_MAX / count) return NULL;
    size_t total = count * size;
    void *p = malloc(total);
    if (p) memset(p, 0, total);
    return p;
}

static void *realloc(void *p, size_t size) {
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

/* Copies a range of a view on both native hosts and WebAssembly. */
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

static inline void exact_app_encode_exports_(exact_library *lib, const char *const *names, uint32_t count) {
    size_t total = 5;
    for (uint32_t i = 0; i < count; i++) {
        total += 24 + strlen(names[i]);
    }
    uint8_t *buf = (uint8_t *)malloc(total);
    if (!buf) abort();
    size_t at = 0;
    buf[at++] = EXACT_LIST;
    memcpy(buf + at, &count, 4);
    at += 4;
    for (uint32_t i = 0; i < count; i++) {
        uint32_t fields = 3;
        double kind = (double)EXACT_EXPORT_SOURCE;
        uint32_t len = (uint32_t)strlen(names[i]);
        uint32_t zero = 0;
        buf[at++] = EXACT_LIST;
        memcpy(buf + at, &fields, 4);
        at += 4;
        buf[at++] = EXACT_NUMBER;
        memcpy(buf + at, &kind, 8);
        at += 8;
        buf[at++] = EXACT_TEXT;
        memcpy(buf + at, &len, 4);
        at += 4;
        if (len) {
            memcpy(buf + at, names[i], len);
            at += len;
        }
        buf[at++] = EXACT_TEXT;
        memcpy(buf + at, &zero, 4);
        at += 4;
    }
    lib->exports.data = buf;
    lib->exports.length = at;
}

#ifndef EXACT_DROP_VIEW
#define EXACT_DROP_VIEW NULL
#endif

#ifdef __wasm__
#define EXACT_EXPORT(OPEN, TURN, RELEASE, CLOSE, ...)                                       \
    static const char *const exact_app_names_[] = {__VA_ARGS__};                            \
    static exact_library exact_app_library_ = {                                             \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                   \
        (OPEN), (TURN), (RELEASE), (CLOSE), (EXACT_DROP_VIEW)};                             \
    static uint8_t *exact_app_reserve_buf_;                                                 \
    static size_t exact_app_reserve_cap_;                                                   \
    __attribute__((export_name("exact_library")))                                           \
    const exact_library *exact_wasm_library(void) {                                         \
        if (!exact_app_library_.exports.data) {                                             \
            exact_app_encode_exports_(                                                      \
                &exact_app_library_, exact_app_names_,                                      \
                (uint32_t)(sizeof exact_app_names_ / sizeof *exact_app_names_));            \
        }                                                                                   \
        return &exact_app_library_;                                                         \
    }                                                                                       \
    __attribute__((export_name("exact_reserve")))                                           \
    void *exact_wasm_reserve(size_t length) {                                               \
        size_t need = length ? length : 16u;                                                \
        if (need > exact_app_reserve_cap_) {                                                \
            uint8_t *grown = (uint8_t *)realloc(exact_app_reserve_buf_, need);              \
            if (!grown) return NULL;                                                        \
            exact_app_reserve_buf_ = grown;                                                 \
            exact_app_reserve_cap_ = need;                                                  \
        }                                                                                   \
        return exact_app_reserve_buf_;                                                      \
    }                                                                                       \
    __attribute__((export_name("exact_open")))                                              \
    void *exact_wasm_open(const exact_host *host) {                                         \
        if (!host) return (OPEN)(NULL);                                                     \
        exact_host bridged = {host->opening, host->context, exact_wasm_wake_trampoline_};   \
        return (OPEN)(&bridged);                                                            \
    }                                                                                       \
    __attribute__((export_name("exact_turn")))                                              \
    int32_t exact_wasm_turn(void *app, const exact_batch *events, exact_batch *work) {      \
        return (TURN)(app, events, work);                                                   \
    }                                                                                       \
    __attribute__((export_name("exact_release")))                                           \
    void exact_wasm_release(void *app) { (RELEASE)(app); }                                  \
    __attribute__((export_name("exact_close")))                                             \
    void exact_wasm_close(void *app) { (CLOSE)(app); }                                      \
    extern int exact_app_export_end_(void)
#elif defined(_WIN32)
#define EXACT_EXPORT(OPEN, TURN, RELEASE, CLOSE, ...)                                       \
    static const char *const exact_app_names_[] = {__VA_ARGS__};                            \
    static exact_library exact_app_library_ = {                                             \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                   \
        (OPEN), (TURN), (RELEASE), (CLOSE)};                                                \
    static BOOL CALLBACK exact_app_init_once_(PINIT_ONCE once, PVOID param, PVOID *ctx) {   \
        (void)once;                                                                         \
        (void)param;                                                                        \
        (void)ctx;                                                                          \
        exact_app_encode_exports_(                                                          \
            &exact_app_library_, exact_app_names_,                                          \
            (uint32_t)(sizeof exact_app_names_ / sizeof *exact_app_names_));                \
        return TRUE;                                                                        \
    }                                                                                       \
    const exact_library *exact_library_app(const exact_platform *platform) {                \
        (void)platform;                                                                     \
        static INIT_ONCE once = INIT_ONCE_STATIC_INIT;                                      \
        InitOnceExecuteOnce(&once, exact_app_init_once_, NULL, NULL);                       \
        return &exact_app_library_;                                                         \
    }                                                                                       \
    extern int exact_app_export_end_(void)
#else
#define EXACT_EXPORT(OPEN, TURN, RELEASE, CLOSE, ...)                                       \
    static const char *const exact_app_names_[] = {__VA_ARGS__};                            \
    static exact_library exact_app_library_ = {                                             \
        EXACT_LIBRARY_VERSION, sizeof(exact_library), {NULL, 0}, NULL, 0,                   \
        (OPEN), (TURN), (RELEASE), (CLOSE), (EXACT_DROP_VIEW)};                             \
    static void exact_app_init_(void) {                                                     \
        exact_app_encode_exports_(                                                          \
            &exact_app_library_, exact_app_names_,                                          \
            (uint32_t)(sizeof exact_app_names_ / sizeof *exact_app_names_));                \
    }                                                                                       \
    const exact_library *exact_library_app(const exact_platform *platform) {                \
        (void)platform;                                                                     \
        static pthread_once_t once = PTHREAD_ONCE_INIT;                                     \
        pthread_once(&once, exact_app_init_);                                               \
        return &exact_app_library_;                                                         \
    }                                                                                       \
    extern int exact_app_export_end_(void)
#endif

#endif
