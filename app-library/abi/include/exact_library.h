/* The interface between Exact and a library of an app's code (LLP 1279 D1).
 *
 * A batch is one list in the plan's value encoding, and each record in it is a list that starts
 * with a number from the enums below. Every number in the encoding is little-endian. */
#ifndef EXACT_LIBRARY_H
#define EXACT_LIBRARY_H

#include <stddef.h>
#include <stdint.h>

#define EXACT_LIBRARY_VERSION 1

typedef struct {
    const uint8_t *data;
    size_t length;
} exact_bytes;

typedef struct {
    uint64_t handle; /* 0 in work: bytes that Exact copies */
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
    void (*wake)(void *context, uint64_t opening); /* any thread, at any time */
} exact_host;

typedef struct {
    uint32_t version; /* EXACT_LIBRARY_VERSION */
    uint32_t size;    /* sizeof(exact_library) */
    exact_bytes exports;          /* a list of [kind, name, digest of the types] */
    const void *const *functions; /* the direct ones, in the order of exports */
    void *(*open)(const exact_host *host);
    int32_t (*turn)(void *app, const exact_batch *events, exact_batch *work);
    void (*release)(void *app);
    void (*close)(void *app);
} exact_library;

enum { EXACT_EXPORT_SOURCE = 1, EXACT_EXPORT_FUNCTION = 2 };

enum {
    EXACT_OPENED = 1,       /* whether an earlier library failed */
    EXACT_CALL = 2,         /* call, source, arguments, places of its views */
    EXACT_DROPPED = 3,      /* call. Nobody waits for it any more */
    EXACT_REPLY = 4,        /* request, status, place of the body */
    EXACT_REPLY_FAILED = 5, /* request, reason */
    EXACT_KEPT = 6          /* handle, whether Exact keeps it */
};

enum {
    EXACT_ANSWER = 1,  /* call, value */
    EXACT_FAIL = 2,    /* call, code, message */
    EXACT_SEND = 3,    /* call, request, method, url, place of the body or none */
    EXACT_KEEP = 4,    /* handle */
    EXACT_RELEASE = 5, /* handle */
    EXACT_AGAIN = 6,   /* another turn, after the events that wait */
    EXACT_REOPEN = 7   /* close this library, and open a new one at the next call */
};

enum {
    EXACT_NUMBER = 0, /* f64 */
    EXACT_BOOL = 1,   /* u8 */
    EXACT_TEXT = 2,   /* u32 length, UTF-8 */
    EXACT_UNIT = 3,
    EXACT_NONE = 4,
    EXACT_SOME = 5,   /* a value */
    EXACT_LIST = 6,   /* u32 count, values */
    EXACT_RECORD = 7  /* u32 count, values */
};

#endif
