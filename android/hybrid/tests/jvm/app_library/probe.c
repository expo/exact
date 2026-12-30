/* Probe app library compiled directly against exact_library.h and JNI.
 * On a call to `probe`, spawns its own POSIX thread, attaches to `platform->java_vm`,
 * confirms plain `FindClass` cannot see an app-only class, then loads that class via
 * `platform->class_loader` (`ClassLoader.loadClass`) and returns its static string. */
#include "exact_library.h"
#include <jni.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_grow(Buf *b, size_t extra) {
    if (b->len + extra <= b->cap) return;
    size_t cap = b->cap ? b->cap * 2 : 256;
    while (cap < b->len + extra) cap *= 2;
    b->data = (uint8_t *)realloc(b->data, cap);
    b->cap = cap;
}

static void buf_push(Buf *b, const void *p, size_t n) {
    buf_grow(b, n);
    memcpy(b->data + b->len, p, n);
    b->len += n;
}

static void buf_u8(Buf *b, uint8_t v) { buf_push(b, &v, 1); }
static void buf_u32(Buf *b, uint32_t v) { buf_push(b, &v, 4); }
static void buf_f64(Buf *b, double v) { buf_push(b, &v, 8); }

static void encode_number(Buf *b, double v) {
    buf_u8(b, EXACT_NUMBER);
    buf_f64(b, v);
}

static void encode_text(Buf *b, const char *s, size_t n) {
    buf_u8(b, EXACT_TEXT);
    buf_u32(b, (uint32_t)n);
    if (n) buf_push(b, s, n);
}

static void encode_list_header(Buf *b, uint32_t count) {
    buf_u8(b, EXACT_LIST);
    buf_u32(b, count);
}

static int decode_u32(const uint8_t *p, size_t len, size_t *at, uint32_t *out) {
    if (*at + 4 > len) return 0;
    memcpy(out, p + *at, 4);
    *at += 4;
    return 1;
}

static int decode_f64(const uint8_t *p, size_t len, size_t *at, double *out) {
    if (*at + 8 > len) return 0;
    memcpy(out, p + *at, 8);
    *at += 8;
    return 1;
}

static int skip_value(const uint8_t *p, size_t len, size_t *at);

static int skip_value(const uint8_t *p, size_t len, size_t *at) {
    if (*at >= len) return 0;
    uint8_t tag = p[(*at)++];
    switch (tag) {
    case EXACT_NUMBER:
        if (*at + 8 > len) return 0;
        *at += 8;
        return 1;
    case EXACT_BOOL:
        if (*at + 1 > len) return 0;
        *at += 1;
        return 1;
    case EXACT_TEXT: {
        uint32_t n = 0;
        if (!decode_u32(p, len, at, &n) || *at + n > len) return 0;
        *at += n;
        return 1;
    }
    case EXACT_UNIT:
    case EXACT_NONE:
        return 1;
    case EXACT_SOME:
        return skip_value(p, len, at);
    case EXACT_LIST:
    case EXACT_RECORD: {
        uint32_t n = 0;
        if (!decode_u32(p, len, at, &n)) return 0;
        for (uint32_t i = 0; i < n; i++) {
            if (!skip_value(p, len, at)) return 0;
        }
        return 1;
    }
    default:
        return 0;
    }
}

typedef struct {
    exact_host host;
    const exact_platform *platform;
    pthread_mutex_t mu;
    int started;
    int done;
    int ok;
    double call_id;
    char result[256];
    pthread_t thread;
    Buf out;
} State;

static const exact_platform *g_platform = NULL;
static Buf g_exports = {0};

static void *worker(void *arg) {
    State *st = (State *)arg;
    const exact_platform *plat = st->platform;
    char msg[256];
    int ok = 0;

    if (!plat || !plat->java_vm || !plat->class_loader) {
        snprintf(msg, sizeof(msg), "missing exact_platform pointers");
        goto finish;
    }

    JavaVM *vm = (JavaVM *)plat->java_vm;
    jobject loader = (jobject)plat->class_loader;
    JNIEnv *env = NULL;
    if ((*vm)->AttachCurrentThread(vm, (void **)&env, NULL) != JNI_OK || !env) {
        snprintf(msg, sizeof(msg), "AttachCurrentThread failed");
        goto finish;
    }

    /* Plain FindClass on a native thread must fail for an app-only classloader. */
    jclass plain = (*env)->FindClass(env, "exact/testonly/AppOnlySecret");
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
    }
    if (plain != NULL) {
        (*env)->DeleteLocalRef(env, plain);
        snprintf(msg, sizeof(msg), "unexpectedly found class without app ClassLoader");
        (*vm)->DetachCurrentThread(vm);
        goto finish;
    }

    jclass loader_cls = (*env)->GetObjectClass(env, loader);
    jmethodID load_class = (*env)->GetMethodID(
        env, loader_cls, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
    jstring class_name = (*env)->NewStringUTF(env, "exact.testonly.AppOnlySecret");
    jclass found = (jclass)(*env)->CallObjectMethod(env, loader, load_class, class_name);
    if ((*env)->ExceptionCheck(env) || !found) {
        (*env)->ExceptionClear(env);
        snprintf(msg, sizeof(msg), "ClassLoader.loadClass failed");
        (*vm)->DetachCurrentThread(vm);
        goto finish;
    }

    jmethodID read_mid = (*env)->GetStaticMethodID(env, found, "read", "()Ljava/lang/String;");
    jstring value = (jstring)(*env)->CallStaticObjectMethod(env, found, read_mid);
    if ((*env)->ExceptionCheck(env) || !value) {
        (*env)->ExceptionClear(env);
        snprintf(msg, sizeof(msg), "AppOnlySecret.read failed");
        (*vm)->DetachCurrentThread(vm);
        goto finish;
    }

    const char *utf = (*env)->GetStringUTFChars(env, value, NULL);
    if (utf) {
        snprintf(msg, sizeof(msg), "%s", utf);
        (*env)->ReleaseStringUTFChars(env, value, utf);
        ok = 1;
    } else {
        snprintf(msg, sizeof(msg), "GetStringUTFChars returned null");
    }

    (*env)->DeleteLocalRef(env, value);
    (*env)->DeleteLocalRef(env, found);
    (*env)->DeleteLocalRef(env, class_name);
    (*env)->DeleteLocalRef(env, loader_cls);
    (*vm)->DetachCurrentThread(vm);

finish:
    pthread_mutex_lock(&st->mu);
    st->ok = ok;
    snprintf(st->result, sizeof(st->result), "%s", msg);
    st->done = 1;
    pthread_mutex_unlock(&st->mu);
    st->host.wake(st->host.context, st->host.opening);
    return NULL;
}

static void *probe_open(const exact_host *host) {
    State *st = (State *)calloc(1, sizeof(State));
    st->host = *host;
    st->platform = g_platform;
    pthread_mutex_init(&st->mu, NULL);
    return st;
}

static int32_t probe_turn(void *app, const exact_batch *events, exact_batch *work) {
    State *st = (State *)app;
    const uint8_t *p = events->records.data;
    size_t len = events->records.length;
    size_t at = 0;

    if (len > 0 && p[at++] == EXACT_LIST) {
        uint32_t count = 0;
        if (decode_u32(p, len, &at, &count)) {
            for (uint32_t i = 0; i < count; i++) {
                if (at >= len || p[at++] != EXACT_LIST) break;
                uint32_t fields = 0;
                if (!decode_u32(p, len, &at, &fields) || fields == 0) break;
                if (at >= len || p[at++] != EXACT_NUMBER) break;
                double kind = 0;
                if (!decode_f64(p, len, &at, &kind)) break;
                if ((int)kind == EXACT_CALL && fields >= 2 && p[at] == EXACT_NUMBER) {
                    at++;
                    double cid = 0;
                    if (decode_f64(p, len, &at, &cid)) {
                        pthread_mutex_lock(&st->mu);
                        if (!st->started) {
                            st->started = 1;
                            st->call_id = cid;
                            pthread_create(&st->thread, NULL, worker, st);
                        }
                        pthread_mutex_unlock(&st->mu);
                    }
                    for (uint32_t f = 2; f < fields; f++) skip_value(p, len, &at);
                } else {
                    for (uint32_t f = 1; f < fields; f++) skip_value(p, len, &at);
                }
            }
        }
    }

    st->out.len = 0;
    pthread_mutex_lock(&st->mu);
    if (st->done == 1) {
        st->done = 2;
        encode_list_header(&st->out, 1);
        if (st->ok) {
            encode_list_header(&st->out, 3);
            encode_number(&st->out, EXACT_ANSWER);
            encode_number(&st->out, st->call_id);
            encode_text(&st->out, st->result, strlen(st->result));
        } else {
            encode_list_header(&st->out, 4);
            encode_number(&st->out, EXACT_FAIL);
            encode_number(&st->out, st->call_id);
            encode_text(&st->out, "E_PROBE", 7);
            encode_text(&st->out, st->result, strlen(st->result));
        }
    } else {
        encode_list_header(&st->out, 0);
    }
    pthread_mutex_unlock(&st->mu);

    work->records.data = st->out.data;
    work->records.length = st->out.len;
    work->views = NULL;
    work->view_count = 0;
    return 0;
}

static void probe_release(void *app) {
    State *st = (State *)app;
    st->out.len = 0;
}

static void probe_close(void *app) {
    State *st = (State *)app;
    int join = 0;
    pthread_mutex_lock(&st->mu);
    join = st->started;
    pthread_mutex_unlock(&st->mu);
    if (join) pthread_join(st->thread, NULL);
    pthread_mutex_destroy(&st->mu);
    free(st->out.data);
    free(st);
}

static exact_library g_lib;

const exact_library *exact_library_probe(const exact_platform *platform) {
    g_platform = platform;
    if (g_exports.len == 0) {
        encode_list_header(&g_exports, 1);
        encode_list_header(&g_exports, 3);
        encode_number(&g_exports, EXACT_EXPORT_SOURCE);
        encode_text(&g_exports, "probe", 5);
        encode_text(&g_exports, "", 0);
    }
    g_lib.version = EXACT_LIBRARY_VERSION;
    g_lib.size = (uint32_t)sizeof(exact_library);
    g_lib.exports.data = g_exports.data;
    g_lib.exports.length = g_exports.len;
    g_lib.functions = NULL;
    g_lib.function_count = 0;
    g_lib.open = probe_open;
    g_lib.turn = probe_turn;
    g_lib.release = probe_release;
    g_lib.close = probe_close;
    return &g_lib;
}

typedef const exact_library *(*entry_fn)(const exact_platform *);
static const entry_fn entries[] = {exact_library_probe};
static const uint8_t grants[] = {0};
static const struct {
    const entry_fn *entries;
    size_t count;
    const uint8_t *grants;
    size_t length;
    const uint8_t *sources;
    size_t sources_length;
} libraries = {entries, 1, grants, 0, NULL, 0};

const void *exact_app_libraries(void) { return &libraries; }
