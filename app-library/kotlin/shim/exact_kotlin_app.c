/* Production JNI shim implementing `exact_library_app` for user `app.kt` on Android ART and JVM
 * (LLP 1279 D1, D2, D6). Links against the build-generated `exact_kotlin_app_class` and
 * `exact_kotlin_sources` symbols with no fixture code. */
#include "exact_library.h"

#include <jni.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

#define OUT_SHRINK_THRESHOLD 262144

extern const char *const exact_kotlin_app_class;
extern const char *const exact_kotlin_sources[];
extern const size_t exact_kotlin_source_count;

static _Atomic(JavaVM *) g_loaded_vm = NULL;
static _Atomic(jobject) g_class_loader = NULL;
static _Atomic(bool) g_bridge_natives_registered = false;

static void JNICALL jni_native_wake(
    JNIEnv *env, jclass cls, jlong wake_fn, jlong ctx, jlong opening
) {
    (void)env;
    (void)cls;
    void (*fn)(void *, uint64_t) = (void (*)(void *, uint64_t))(uintptr_t)wake_fn;
    if (fn) {
        fn((void *)(uintptr_t)ctx, (uint64_t)opening);
    }
}

static void take_platform(const exact_platform *platform) {
    if (platform == NULL) return;
    if (platform->class_loader != NULL) {
        atomic_store_explicit(&g_class_loader, (jobject)platform->class_loader, memory_order_release);
    }
    if (platform->java_vm != NULL) {
        atomic_store_explicit(&g_loaded_vm, (JavaVM *)platform->java_vm, memory_order_release);
    }
}

static JavaVM *get_java_vm(void) {
    JavaVM *vm = atomic_load_explicit(&g_loaded_vm, memory_order_acquire);
    if (vm != NULL) return vm;
#ifndef __ANDROID__
    jsize count = 0;
    if (JNI_GetCreatedJavaVMs(&vm, 1, &count) == JNI_OK && count > 0 && vm != NULL) {
        return vm;
    }
#endif
    return NULL;
}

static jint attach_current_thread(JavaVM *vm, JNIEnv **env) {
#ifdef __ANDROID__
    return (*vm)->AttachCurrentThread(vm, env, NULL);
#else
    void *raw = NULL;
    jint rc = (*vm)->AttachCurrentThread(vm, &raw, NULL);
    *env = (JNIEnv *)raw;
    return rc;
#endif
}

static bool get_or_attach_env(JavaVM *vm, JNIEnv **env_out, bool *attached_out) {
    *attached_out = false;
    void *raw = NULL;
    jint rc = (*vm)->GetEnv(vm, &raw, JNI_VERSION_1_6);
    if (rc == JNI_OK) {
        *env_out = (JNIEnv *)raw;
        return true;
    }
    if (rc == JNI_EDETACHED && attach_current_thread(vm, env_out) == JNI_OK) {
        *attached_out = true;
        return true;
    }
    return false;
}

static bool clear_if_exception(JNIEnv *env) {
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        return true;
    }
    return false;
}

static jmethodID get_method_id(JNIEnv *env, jclass cls, const char *name, const char *sig) {
    if (cls == NULL) return NULL;
    jmethodID mid = (*env)->GetMethodID(env, cls, name, sig);
    return clear_if_exception(env) ? NULL : mid;
}

static jmethodID get_static_method_id(JNIEnv *env, jclass cls, const char *name, const char *sig) {
    if (cls == NULL) return NULL;
    jmethodID mid = (*env)->GetStaticMethodID(env, cls, name, sig);
    return clear_if_exception(env) ? NULL : mid;
}

static jclass find_app_class(JNIEnv *env, jobject loader, const char *slash_name, const char *dot_name) {
    if (loader == NULL) {
        jclass cls = (*env)->FindClass(env, slash_name);
        return clear_if_exception(env) ? NULL : cls;
    }
    jclass loader_cls = (*env)->GetObjectClass(env, loader);
    if (clear_if_exception(env) || loader_cls == NULL) return NULL;
    jmethodID load = get_method_id(env, loader_cls, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
    if (load == NULL) return NULL;
    jstring name = (*env)->NewStringUTF(env, dot_name);
    if (clear_if_exception(env) || name == NULL) return NULL;
    jobject loaded = (*env)->CallObjectMethod(env, loader, load, name);
    return clear_if_exception(env) ? NULL : (jclass)loaded;
}

static bool ensure_bridge_natives(JNIEnv *env, jclass bridge_cls) {
    if (atomic_load_explicit(&g_bridge_natives_registered, memory_order_acquire)) {
        return true;
    }
    static const JNINativeMethod method = {
        "nativeWake",
        "(JJJ)V",
        (void *)jni_native_wake,
    };
    if ((*env)->RegisterNatives(env, bridge_cls, &method, 1) != JNI_OK) {
        clear_if_exception(env);
        return false;
    }
    atomic_store_explicit(&g_bridge_natives_registered, true, memory_order_release);
    return true;
}

typedef struct {
    JavaVM *vm;
    bool attached;
    jobject session_ref;
    jmethodID turn_mid;
    jmethodID release_mid;
    jmethodID close_mid;
    exact_view *out_views;
    size_t out_views_cap;
    jlong last_out_cap;
} kotlin_app_t;

static void *kotlin_open(const exact_host *host) {
    if (host == NULL) return NULL;
    JavaVM *vm = get_java_vm();
    if (vm == NULL) return NULL;

    JNIEnv *env = NULL;
    bool attached = false;
    if (!get_or_attach_env(vm, &env, &attached)) return NULL;

    if ((*env)->PushLocalFrame(env, 32) < 0) {
        clear_if_exception(env);
        if (attached) (*vm)->DetachCurrentThread(vm);
        return NULL;
    }

    kotlin_app_t *app = NULL;
    jobject loader = atomic_load_explicit(&g_class_loader, memory_order_acquire);
    jclass bridge_cls = find_app_class(env, loader, "exact/app/JniBridge", "exact.app.JniBridge");
    if (bridge_cls == NULL || !ensure_bridge_natives(env, bridge_cls)) goto done;

    jmethodID open_mid = get_static_method_id(
        env,
        bridge_cls,
        "openWithLoader",
        "(Ljava/lang/String;Ljava/lang/ClassLoader;JJJ)Lexact/app/JniSession;"
    );
    if (open_mid == NULL) goto done;

    jstring cls_name = (*env)->NewStringUTF(env, exact_kotlin_app_class);
    if (clear_if_exception(env) || cls_name == NULL) goto done;

    jobject session = (*env)->CallStaticObjectMethod(
        env,
        bridge_cls,
        open_mid,
        cls_name,
        loader,
        (jlong)host->opening,
        (jlong)(uintptr_t)host->context,
        (jlong)(uintptr_t)host->wake
    );
    if (clear_if_exception(env) || session == NULL) goto done;

    jclass session_cls = (*env)->GetObjectClass(env, session);
    if (clear_if_exception(env) || session_cls == NULL) goto done;

    jmethodID turn_mid = get_method_id(
        env,
        session_cls,
        "turn",
        "(Ljava/nio/ByteBuffer;[J[Ljava/nio/ByteBuffer;)Ljava/nio/ByteBuffer;"
    );
    jmethodID release_mid = get_method_id(env, session_cls, "release", "()V");
    jmethodID close_mid = get_method_id(env, session_cls, "close", "()V");
    if (turn_mid == NULL || release_mid == NULL || close_mid == NULL) goto done;

    jobject session_ref = (*env)->NewGlobalRef(env, session);
    if (clear_if_exception(env) || session_ref == NULL) goto done;

    app = (kotlin_app_t *)calloc(1, sizeof(kotlin_app_t));
    if (app == NULL) {
        (*env)->DeleteGlobalRef(env, session_ref);
        goto done;
    }
    app->vm = vm;
    app->attached = attached;
    app->session_ref = session_ref;
    app->turn_mid = turn_mid;
    app->release_mid = release_mid;
    app->close_mid = close_mid;

done:
    (*env)->PopLocalFrame(env, NULL);
    if (app == NULL && attached) {
        (*vm)->DetachCurrentThread(vm);
    }
    return app;
}

static uint32_t read_u32_le(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

static int32_t kotlin_turn(void *open, const exact_batch *events, exact_batch *work) {
    kotlin_app_t *app = (kotlin_app_t *)open;
    if (app == NULL || events == NULL || work == NULL) return 2;

    JNIEnv *env = NULL;
    void *raw = NULL;
    if ((*app->vm)->GetEnv(app->vm, &raw, JNI_VERSION_1_6) != JNI_OK) return 1;
    env = (JNIEnv *)raw;

    jint frame_cap = (jint)(16 + (events->view_count < 4096 ? events->view_count : 4096));
    if ((*env)->PushLocalFrame(env, frame_cap) < 0) {
        clear_if_exception(env);
        return 1;
    }

    int32_t status = 1;
    jobject rec_bb = NULL;
    if (events->records.length > 0 && events->records.data != NULL) {
        rec_bb = (*env)->NewDirectByteBuffer(
            env, (void *)events->records.data, (jlong)events->records.length
        );
        if (clear_if_exception(env) || rec_bb == NULL) goto fail;
    }

    jlongArray handles_arr = NULL;
    jobjectArray views_arr = NULL;
    if (events->view_count > 0 && events->views != NULL) {
        jsize n = (jsize)events->view_count;
        handles_arr = (*env)->NewLongArray(env, n);
        if (clear_if_exception(env) || handles_arr == NULL) goto fail;

        jclass bb_cls = (*env)->FindClass(env, "java/nio/ByteBuffer");
        if (clear_if_exception(env) || bb_cls == NULL) goto fail;

        views_arr = (*env)->NewObjectArray(env, n, bb_cls, NULL);
        if (clear_if_exception(env) || views_arr == NULL) goto fail;

        jlong stack_handles[16];
        jlong *handles_buf = (events->view_count <= 16)
            ? stack_handles
            : (jlong *)malloc(events->view_count * sizeof(jlong));
        if (handles_buf == NULL) goto fail;

        for (size_t i = 0; i < events->view_count; i++) {
            handles_buf[i] = (jlong)events->views[i].handle;
            const exact_bytes *vb = &events->views[i].bytes;
            if (vb->length > 0 && vb->data != NULL) {
                jobject vbb = (*env)->NewDirectByteBuffer(env, (void *)vb->data, (jlong)vb->length);
                if (clear_if_exception(env) || vbb == NULL) {
                    if (handles_buf != stack_handles) free(handles_buf);
                    goto fail;
                }
                (*env)->SetObjectArrayElement(env, views_arr, (jsize)i, vbb);
                (*env)->DeleteLocalRef(env, vbb);
                if (clear_if_exception(env)) {
                    if (handles_buf != stack_handles) free(handles_buf);
                    goto fail;
                }
            }
        }
        (*env)->SetLongArrayRegion(env, handles_arr, 0, n, handles_buf);
        if (handles_buf != stack_handles) free(handles_buf);
        if (clear_if_exception(env)) goto fail;
    }

    jobject out_bb = (*env)->CallObjectMethod(
        env, app->session_ref, app->turn_mid, rec_bb, handles_arr, views_arr
    );
    if (clear_if_exception(env) || out_bb == NULL) goto fail;

    const uint8_t *base = (const uint8_t *)(*env)->GetDirectBufferAddress(env, out_bb);
    jlong cap = (*env)->GetDirectBufferCapacity(env, out_bb);
    if (base == NULL || cap < 12) goto fail;

    int32_t turn_status = (int32_t)read_u32_le(base);
    if (turn_status != 0) {
        status = turn_status;
        goto fail;
    }

    uint32_t rec_len = read_u32_le(base + 4);
    uint32_t view_count = read_u32_le(base + 8);
    if (view_count > EXACT_RECORDS) goto fail;

    size_t header_len = 12u + (size_t)view_count * 4u;
    if ((size_t)cap < header_len || (size_t)cap - header_len < rec_len) goto fail;

    if (view_count > app->out_views_cap) {
        exact_view *grown =
            (exact_view *)realloc(app->out_views, (size_t)view_count * sizeof(exact_view));
        if (grown == NULL) goto fail;
        app->out_views = grown;
        app->out_views_cap = view_count;
    }

    size_t offset = header_len + rec_len;
    for (uint32_t i = 0; i < view_count; i++) {
        uint32_t vlen = read_u32_le(base + 12u + (size_t)i * 4u);
        if ((size_t)cap - offset < vlen) goto fail;
        app->out_views[i].handle = 0;
        app->out_views[i].bytes.data = vlen > 0 ? (base + offset) : NULL;
        app->out_views[i].bytes.length = vlen;
        offset += vlen;
    }

    app->last_out_cap = cap;
    work->records.data = rec_len > 0 ? (base + header_len) : NULL;
    work->records.length = rec_len;
    work->views = view_count > 0 ? app->out_views : NULL;
    work->view_count = view_count;
    status = 0;

fail:
    (*env)->PopLocalFrame(env, NULL);
    return status;
}

static void kotlin_release(void *open) {
    kotlin_app_t *app = (kotlin_app_t *)open;
    if (app == NULL || app->last_out_cap <= OUT_SHRINK_THRESHOLD) return;

    void *raw = NULL;
    if ((*app->vm)->GetEnv(app->vm, &raw, JNI_VERSION_1_6) != JNI_OK) return;
    JNIEnv *env = (JNIEnv *)raw;
    if ((*env)->PushLocalFrame(env, 8) < 0) {
        clear_if_exception(env);
        return;
    }
    (*env)->CallVoidMethod(env, app->session_ref, app->release_mid);
    clear_if_exception(env);
    app->last_out_cap = 0;
    (*env)->PopLocalFrame(env, NULL);
}

static void kotlin_close(void *open) {
    kotlin_app_t *app = (kotlin_app_t *)open;
    if (app == NULL) return;

    JNIEnv *env = NULL;
    bool temp_attached = false;
    if (get_or_attach_env(app->vm, &env, &temp_attached)) {
        (*env)->CallVoidMethod(env, app->session_ref, app->close_mid);
        clear_if_exception(env);
        (*env)->DeleteGlobalRef(env, app->session_ref);
    }
    if (app->attached || temp_attached) {
        (*app->vm)->DetachCurrentThread(app->vm);
    }
    free(app->out_views);
    free(app);
}

static pthread_once_t g_exports_once = PTHREAD_ONCE_INIT;
static exact_library g_library;

static void init_library(void) {
    size_t count = exact_kotlin_source_count;
    size_t total = 5;
    for (size_t i = 0; i < count; i++) {
        total += 5 + 9 + 5 + strlen(exact_kotlin_sources[i]) + 5;
    }
    uint8_t *buf = (uint8_t *)malloc(total);
    if (buf == NULL) abort();
    size_t at = 0;
    uint32_t c32 = (uint32_t)count;
    buf[at++] = EXACT_LIST;
    memcpy(buf + at, &c32, 4);
    at += 4;
    for (size_t i = 0; i < count; i++) {
        uint32_t fields = 3;
        double kind = (double)EXACT_EXPORT_SOURCE;
        size_t len = strlen(exact_kotlin_sources[i]);
        uint32_t len32 = (uint32_t)len;
        uint32_t empty = 0;
        buf[at++] = EXACT_LIST;
        memcpy(buf + at, &fields, 4);
        at += 4;
        buf[at++] = EXACT_NUMBER;
        memcpy(buf + at, &kind, 8);
        at += 8;
        buf[at++] = EXACT_TEXT;
        memcpy(buf + at, &len32, 4);
        at += 4;
        memcpy(buf + at, exact_kotlin_sources[i], len);
        at += len;
        buf[at++] = EXACT_TEXT;
        memcpy(buf + at, &empty, 4);
        at += 4;
    }
    g_library.version = EXACT_LIBRARY_VERSION;
    g_library.size = (uint32_t)sizeof(exact_library);
    g_library.exports.data = buf;
    g_library.exports.length = at;
    g_library.functions = NULL;
    g_library.function_count = 0;
    g_library.open = kotlin_open;
    g_library.turn = kotlin_turn;
    g_library.release = kotlin_release;
    g_library.close = kotlin_close;
}

const exact_library *exact_library_app(const exact_platform *platform) {
    take_platform(platform);
    pthread_once(&g_exports_once, init_library);
    return &g_library;
}
