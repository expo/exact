/* The interface between Exact and a library of an app's code (LLP 1279 D1).
 *
 * A batch is one list in the plan's value encoding, and each record in it is a list that starts
 * with a number from the enums below. Every number in the encoding is little-endian. */
#ifndef EXACT_LIBRARY_H
#define EXACT_LIBRARY_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const uint8_t *data;
    size_t length;
} exact_bytes;

typedef struct {
    uint64_t handle; /* 0 in work: Exact copies; nonzero in work: Exact borrows until drop_view(handle) */
    exact_bytes bytes;
} exact_view;

typedef struct {
    exact_bytes records;
    const exact_view *views;
    size_t view_count;
} exact_batch;

typedef struct {
    uint64_t opening; /* never used twice for one context */
    void *context;    /* valid until the process ends */
    /* Any thread can call it at any time. The turn that follows sees what the thread wrote. */
    void (*wake)(void *context, uint64_t opening);
} exact_host;

typedef struct {
    uint32_t version; /* EXACT_LIBRARY_VERSION */
    uint32_t size;    /* sizeof(exact_library) */
    exact_bytes exports;          /* a list of [kind, name, digest of the types] */
    const void *const *functions; /* the direct ones, in the order of exports */
    size_t function_count;
    void *(*open)(const exact_host *host);
    int32_t (*turn)(void *app, const exact_batch *events, exact_batch *work);
    void (*release)(void *app);
    void (*close)(void *app);
    /* Called once, from any thread, also after close, for each nonzero work view handle.
     * Null when the library only gives handle 0. */
    void (*drop_view)(uint64_t handle);
} exact_library;

/* What a language needs from the system. Null except on Android. Valid until the process ends. */
typedef struct {
    void *java_vm;      /* JavaVM * */
    void *class_loader; /* a global reference to the app's own */
} exact_platform;

/* The one function that a library exports, as exact_library_<name>. */
typedef const exact_library *exact_library_entry(const exact_platform *platform);

/* One argument slot passed by address to a synchronous direct function (LLP 1279 D1). */
typedef union {
    exact_view view;
    exact_bytes bytes;
    double number;
    uint8_t boolean;
} exact_direct_arg;

/* Calling convention of build-generated direct functions (0 = ok, non-zero = exception). */
typedef int32_t (*exact_direct_fn)(const exact_direct_arg *args, void *out);

/* BEGIN GENERATED FROM app-library/tables/capabilities.toml (P15) */
#define EXACT_LIBRARY_VERSION 1
#define EXACT_SESSION 0 /* Cause of a request that belongs to the library rather than to a single call (LLP 1279.000 D3). */

#ifdef __wasm__
#define EXACT_WASM_RECORDS 4096 /* The most records one WebAssembly batch of work holds. More ends the library, so split with EXACT_AGAIN. */
#define EXACT_WASM_BYTES 16777216 /* The most bytes of records and all views together in one WebAssembly batch. */
#define EXACT_WASM_KEPT_BYTES 268435456 /* The most bytes one open WebAssembly library may keep at a time. */
#endif

enum {
    EXACT_EXPORT_SOURCE = 1,
    EXACT_EXPORT_FUNCTION = 2
};

enum {
    EXACT_OPENED = 1, /* whether an earlier library failed */
    EXACT_CALL = 2, /* call, source, arguments, places of its views */
    EXACT_DROPPED = 3, /* call. Nobody waits for it any more */
    EXACT_REPLY = 4, /* request, status, headers (list of [name, value]), place of the body */
    EXACT_REPLY_FAILED = 5, /* request, reason */
    EXACT_KEPT = 6 /* handle, whether Exact keeps it */
};

enum {
    EXACT_ANSWER = 1, /* call, value */
    EXACT_FAIL = 2, /* call, code, message */
    EXACT_SEND = 3, /* call (or EXACT_SESSION), request, method, url, headers (list of [name, value]), place of the body or none, timeout in ms or none (0 means no limit) */
    EXACT_KEEP = 4, /* a handle from this turn's events */
    EXACT_RELEASE = 5, /* handle, once however often it was kept */
    EXACT_AGAIN = 6, /* another turn, after the events that wait */
    EXACT_REOPEN = 7, /* close this library, and open a new one at the next call. Of the same batch, only answers and failures still count */
    EXACT_ANSWER_VIEW = 8, /* call, place of the table */
    EXACT_ANSWER_HANDLE = 9 /* call, handle of a table Exact holds */
};

enum {
    EXACT_NUMBER = 0, /* f64 */
    EXACT_BOOL = 1, /* u8 */
    EXACT_TEXT = 2, /* u32 length, UTF-8 */
    EXACT_UNIT = 3,
    EXACT_NONE = 4,
    EXACT_SOME = 5, /* a value */
    EXACT_LIST = 6, /* u32 count, values */
    EXACT_RECORD = 7 /* u32 count, values */
};
/* END GENERATED */

#ifdef __cplusplus
}
#endif

#endif
