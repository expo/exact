/* JNI shim implementing `exact_library` for Kotlin on HotSpot JVM and Android ART
 * (LLP 1279 D1, D6).
 *
 * Each open library attaches Exact's worker thread on `open`, crosses JNI once per `turn` with
 * direct ByteBuffers, catches all Java exceptions so none cross the ABI, frees all local refs per
 * turn via `PushLocalFrame`/`PopLocalFrame`, and releases its single global ref and detaches on
 * `close`. */
#include "exact_kotlin_jni.h"

#include <jni.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

#define TYPES "notes-1"
#define OUT_SHRINK_THRESHOLD 262144

/* What Exact passes on Android. A process has one Java machine at most, and one app. On a desktop
 * both stay null, and JNI finds them. */
static _Atomic(JavaVM *) g_loaded_vm = NULL;
static _Atomic(jobject) g_class_loader = NULL;

/* Tracks global refs created by open libraries (open increments, close decrements; must return to
 * 0 once all open libraries close). */
static _Atomic(int64_t) g_open_global_refs = 0;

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
        jobject expected = NULL;
        atomic_compare_exchange_strong_explicit(
            &g_class_loader, &expected, (jobject)platform->class_loader,
            memory_order_release, memory_order_relaxed
        );
    }
    if (platform->java_vm != NULL) {
        JavaVM *expected = NULL;
        atomic_compare_exchange_strong_explicit(
            &g_loaded_vm, &expected, (JavaVM *)platform->java_vm,
            memory_order_release, memory_order_relaxed
        );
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

static jint attach_current_thread(JavaVM *vm, JNIEnv **env, bool daemon) {
#ifdef __ANDROID__
    return daemon ? (*vm)->AttachCurrentThreadAsDaemon(vm, env, NULL)
                  : (*vm)->AttachCurrentThread(vm, env, NULL);
#else
    void *raw = NULL;
    jint rc = daemon ? (*vm)->AttachCurrentThreadAsDaemon(vm, &raw, NULL)
                     : (*vm)->AttachCurrentThread(vm, &raw, NULL);
    *env = (JNIEnv *)raw;
    return rc;
#endif
}

static bool get_or_attach_env(JavaVM *vm, JNIEnv **env_out, bool daemon, bool *attached_out) {
    *attached_out = false;
    void *raw = NULL;
    jint rc = (*vm)->GetEnv(vm, &raw, JNI_VERSION_1_6);
    if (rc == JNI_OK) {
        *env_out = (JNIEnv *)raw;
        return true;
    }
    if (rc == JNI_EDETACHED) {
        if (attach_current_thread(vm, env_out, daemon) == JNI_OK) {
            *attached_out = true;
            return true;
        }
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

/* On a thread without a Java frame, Android's `FindClass` sees only the system's classes, so the
 * app's own loader finds the app's. */
static jclass find_app_class(JNIEnv *env, const char *slash_name, const char *dot_name) {
    jobject loader = atomic_load_explicit(&g_class_loader, memory_order_acquire);
    if (loader == NULL) {
        jclass cls = (*env)->FindClass(env, slash_name);
        if (clear_if_exception(env)) return NULL;
        return cls;
    }
    jclass loader_cls = (*env)->GetObjectClass(env, loader);
    if (clear_if_exception(env) || loader_cls == NULL) return NULL;
    jmethodID load = get_method_id(
        env, loader_cls, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;"
    );
    if (load == NULL) return NULL;
    jstring name = (*env)->NewStringUTF(env, dot_name);
    if (clear_if_exception(env) || name == NULL) return NULL;
    jobject loaded = (*env)->CallObjectMethod(env, loader, load, name);
    if (clear_if_exception(env)) return NULL;
    return (jclass)loaded;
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

/* ---------------- Open library session ---------------- */

typedef struct {
    JavaVM *vm;
    bool attached;
    jobject session_ref; /* single GlobalRef owned by this opening; deleted on close */
    jmethodID turn_mid;
    jmethodID release_mid;
    jmethodID close_mid;
    exact_view *out_views;
    size_t out_views_cap;
    jlong last_out_cap;
} kotlin_app_t;

static void *kotlin_open_class(const exact_host *host, const char *app_class_dot_name) {
    if (host == NULL) return NULL;
    JavaVM *vm = get_java_vm();
    if (vm == NULL) return NULL;

    JNIEnv *env = NULL;
    bool attached = false;
    if (!get_or_attach_env(vm, &env, false, &attached)) return NULL;

    if ((*env)->PushLocalFrame(env, 32) < 0) {
        clear_if_exception(env);
        if (attached) (*vm)->DetachCurrentThread(vm);
        return NULL;
    }

    kotlin_app_t *app = NULL;
    jclass bridge_cls = find_app_class(env, "exact/app/JniBridge", "exact.app.JniBridge");
    if (bridge_cls == NULL || !ensure_bridge_natives(env, bridge_cls)) goto done;

    jmethodID open_mid = get_static_method_id(
        env, bridge_cls, "open", "(Ljava/lang/String;JJJ)Lexact/app/JniSession;"
    );
    if (open_mid == NULL) goto done;

    jstring cls_name = (*env)->NewStringUTF(env, app_class_dot_name);
    if (clear_if_exception(env) || cls_name == NULL) goto done;

    jobject session = (*env)->CallStaticObjectMethod(
        env,
        bridge_cls,
        open_mid,
        cls_name,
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
    if (turn_mid == NULL) goto done;
    jmethodID release_mid = get_method_id(env, session_cls, "release", "()V");
    if (release_mid == NULL) goto done;
    jmethodID close_mid = get_method_id(env, session_cls, "close", "()V");
    if (close_mid == NULL) goto done;

    jobject session_ref = (*env)->NewGlobalRef(env, session);
    if (clear_if_exception(env) || session_ref == NULL) goto done;
    atomic_fetch_add_explicit(&g_open_global_refs, 1, memory_order_relaxed);

    app = (kotlin_app_t *)calloc(1, sizeof(kotlin_app_t));
    if (app == NULL) {
        (*env)->DeleteGlobalRef(env, session_ref);
        atomic_fetch_sub_explicit(&g_open_global_refs, 1, memory_order_relaxed);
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
        jlong *handles_buf =
            (events->view_count <= 16) ? stack_handles : (jlong *)malloc(events->view_count * sizeof(jlong));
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
        exact_view *grown = (exact_view *)realloc(app->out_views, (size_t)view_count * sizeof(exact_view));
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
    if (get_or_attach_env(app->vm, &env, false, &temp_attached)) {
        /* Invoke close() directly without gating on PushLocalFrame: close() takes no arguments
         * and returns void, and must always run so kept tables are never freed prematurely. */
        (*env)->CallVoidMethod(env, app->session_ref, app->close_mid);
        clear_if_exception(env);
        (*env)->DeleteGlobalRef(env, app->session_ref);
        atomic_fetch_sub_explicit(&g_open_global_refs, 1, memory_order_relaxed);
    }
    if (app->attached || temp_attached) {
        (*app->vm)->DetachCurrentThread(app->vm);
    }
    free(app->out_views);
    free(app);
}

int64_t kotlin_shim_open_global_refs(void) {
    return atomic_load_explicit(&g_open_global_refs, memory_order_acquire);
}

/* ---------------- Direct function `best` & JNI fast paths ---------------- */

typedef struct {
    JavaVM *vm;
    bool attached;
    jobject out_bb; /* 16-byte direct ByteBuffer reused across direct calls on this thread */
    uint8_t *out_ptr;
    jobject in_bb; /* reused direct input ByteBuffer for the `bestReused` comparison variant */
    uint8_t *in_ptr;
    size_t in_cap;
} direct_tls_t;

static pthread_mutex_t g_direct_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_once_t g_direct_key_once = PTHREAD_ONCE_INIT;
static pthread_key_t g_direct_key;
static bool g_direct_key_ready = false;
static _Atomic(jclass) g_notes_best_cls = NULL;
static jmethodID g_mid_best_direct = NULL;
static jmethodID g_mid_best_reused = NULL;
static jmethodID g_mid_best_noop = NULL;
static jmethodID g_mid_best_in_jvm = NULL;
static _Atomic(jclass) g_notes_unsafe_cls = NULL;
static jmethodID g_mid_best_primitive = NULL;

static void destroy_direct_tls(void *raw) {
    direct_tls_t *tls = (direct_tls_t *)raw;
    if (tls == NULL) return;
    JNIEnv *env = NULL;
    bool temp_attached = false;
    if ((tls->out_bb != NULL || tls->in_bb != NULL) &&
        get_or_attach_env(tls->vm, &env, true, &temp_attached)) {
        if (tls->out_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->out_bb);
            atomic_fetch_sub_explicit(&g_open_global_refs, 1, memory_order_relaxed);
        }
        if (tls->in_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->in_bb);
            atomic_fetch_sub_explicit(&g_open_global_refs, 1, memory_order_relaxed);
        }
    }
    if (tls->attached || temp_attached) {
        (*tls->vm)->DetachCurrentThread(tls->vm);
    }
    free(tls->in_ptr);
    free(tls->out_ptr);
    free(tls);
}

static void init_direct_key(void) {
    g_direct_key_ready = (pthread_key_create(&g_direct_key, destroy_direct_tls) == 0);
}

static bool ensure_direct_ready(JNIEnv **env_out, direct_tls_t **tls_out, jclass *cls_out) {
    JavaVM *vm = get_java_vm();
    if (vm == NULL) return false;

    pthread_once(&g_direct_key_once, init_direct_key);
    if (!g_direct_key_ready) return false;

    direct_tls_t *tls = (direct_tls_t *)pthread_getspecific(g_direct_key);
    JNIEnv *env = NULL;
    if (tls == NULL) {
        bool attached = false;
        if (!get_or_attach_env(vm, &env, true, &attached)) return false;

        tls = (direct_tls_t *)calloc(1, sizeof(direct_tls_t));
        if (tls == NULL) {
            if (attached) (*vm)->DetachCurrentThread(vm);
            return false;
        }
        tls->vm = vm;
        tls->attached = attached;
        tls->out_ptr = (uint8_t *)calloc(1, sizeof(exact_kotlin_best));
        if (tls->out_ptr == NULL) {
            destroy_direct_tls(tls);
            return false;
        }
        jobject local_out = (*env)->NewDirectByteBuffer(env, tls->out_ptr, sizeof(exact_kotlin_best));
        if (clear_if_exception(env) || local_out == NULL) {
            destroy_direct_tls(tls);
            return false;
        }
        tls->out_bb = (*env)->NewGlobalRef(env, local_out);
        (*env)->DeleteLocalRef(env, local_out);
        if (clear_if_exception(env) || tls->out_bb == NULL) {
            destroy_direct_tls(tls);
            return false;
        }
        atomic_fetch_add_explicit(&g_open_global_refs, 1, memory_order_relaxed);
        pthread_setspecific(g_direct_key, tls);
    } else {
        bool attached = false;
        if (!get_or_attach_env(vm, &env, true, &attached)) return false;
        if (attached) tls->attached = true;
    }

    jclass best_cls = atomic_load_explicit(&g_notes_best_cls, memory_order_acquire);
    if (best_cls == NULL) {
        pthread_mutex_lock(&g_direct_lock);
        best_cls = atomic_load_explicit(&g_notes_best_cls, memory_order_relaxed);
        if (best_cls == NULL) {
            if ((*env)->PushLocalFrame(env, 16) == 0) {
                jclass cls = find_app_class(
                    env, "exact/notes/NotesBest", "exact.notes.NotesBest"
                );
                jmethodID m_direct = get_static_method_id(
                    env, cls, "bestDirect", "(Ljava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)I"
                );
                jmethodID m_reused = m_direct
                    ? get_static_method_id(
                          env, cls, "bestReused", "(Ljava/nio/ByteBuffer;ILjava/nio/ByteBuffer;)I"
                      )
                    : NULL;
                jmethodID m_noop = m_reused
                    ? get_static_method_id(env, cls, "bestNoop", "(JI)D")
                    : NULL;
                jmethodID m_in_jvm = m_noop
                    ? get_static_method_id(env, cls, "bestInJvm", "(Ljava/nio/ByteBuffer;I)D")
                    : NULL;
                if (m_in_jvm != NULL) {
                    jclass global_cls = (jclass)(*env)->NewGlobalRef(env, cls);
                    if (!clear_if_exception(env) && global_cls != NULL) {
                        g_mid_best_direct = m_direct;
                        g_mid_best_reused = m_reused;
                        g_mid_best_noop = m_noop;
                        g_mid_best_in_jvm = m_in_jvm;
                        atomic_store_explicit(&g_notes_best_cls, global_cls, memory_order_release);
                        best_cls = global_cls;
                    }
                }
                (*env)->PopLocalFrame(env, NULL);
            } else {
                clear_if_exception(env);
            }
        }
        pthread_mutex_unlock(&g_direct_lock);
    }

    if (best_cls == NULL) return false;
    *env_out = env;
    *tls_out = tls;
    *cls_out = best_cls;
    return true;
}

int32_t kotlin_best_direct(const exact_view *table, exact_kotlin_best *out) {
    if (table == NULL || out == NULL) return 1;
    JNIEnv *env = NULL;
    direct_tls_t *tls = NULL;
    jclass best_cls = NULL;
    if (!ensure_direct_ready(&env, &tls, &best_cls)) return 1;

    jobject in_bb = NULL;
    if (table->bytes.length > 0 && table->bytes.data != NULL) {
        in_bb = (*env)->NewDirectByteBuffer(
            env, (void *)table->bytes.data, (jlong)table->bytes.length
        );
        if (clear_if_exception(env) || in_bb == NULL) return 1;
    }
    jint rc = (*env)->CallStaticIntMethod(
        env, best_cls, g_mid_best_direct, in_bb, tls->out_bb
    );
    if (in_bb != NULL) (*env)->DeleteLocalRef(env, in_bb);
    if (clear_if_exception(env) || rc != 0) return 1;

    memcpy(out, tls->out_ptr, sizeof(exact_kotlin_best));
    return 0;
}

int32_t kotlin_best_reused(const exact_view *table, exact_kotlin_best *out) {
    if (table == NULL || out == NULL) return 1;
    JNIEnv *env = NULL;
    direct_tls_t *tls = NULL;
    jclass best_cls = NULL;
    if (!ensure_direct_ready(&env, &tls, &best_cls)) return 1;

    size_t len = table->bytes.length;
    if (len > tls->in_cap) {
        size_t new_cap = len < 4096 ? 4096 : len;
        uint8_t *new_ptr = (uint8_t *)malloc(new_cap);
        if (new_ptr == NULL) return 1;
        jobject local_in = (*env)->NewDirectByteBuffer(env, new_ptr, (jlong)new_cap);
        if (clear_if_exception(env) || local_in == NULL) {
            free(new_ptr);
            return 1;
        }
        jobject global_in = (*env)->NewGlobalRef(env, local_in);
        (*env)->DeleteLocalRef(env, local_in);
        if (clear_if_exception(env) || global_in == NULL) {
            free(new_ptr);
            return 1;
        }
        atomic_fetch_add_explicit(&g_open_global_refs, 1, memory_order_relaxed);
        if (tls->in_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->in_bb);
            atomic_fetch_sub_explicit(&g_open_global_refs, 1, memory_order_relaxed);
        }
        free(tls->in_ptr);
        tls->in_bb = global_in;
        tls->in_ptr = new_ptr;
        tls->in_cap = new_cap;
    }
    if (len > 0 && table->bytes.data != NULL) {
        memcpy(tls->in_ptr, table->bytes.data, len);
    }

    jint rc = (*env)->CallStaticIntMethod(
        env, best_cls, g_mid_best_reused, tls->in_bb, (jint)len, tls->out_bb
    );
    if (clear_if_exception(env) || rc != 0) return 1;

    memcpy(out, tls->out_ptr, sizeof(exact_kotlin_best));
    return 0;
}

int32_t kotlin_best_primitive(const exact_view *table, exact_kotlin_best *out) {
    if (table == NULL || out == NULL) return 1;
    JNIEnv *env = NULL;
    direct_tls_t *tls = NULL;
    jclass best_cls = NULL;
    if (!ensure_direct_ready(&env, &tls, &best_cls)) return 1;

    jclass unsafe_cls = atomic_load_explicit(&g_notes_unsafe_cls, memory_order_acquire);
    if (unsafe_cls == NULL) {
        pthread_mutex_lock(&g_direct_lock);
        unsafe_cls = atomic_load_explicit(&g_notes_unsafe_cls, memory_order_relaxed);
        if (unsafe_cls == NULL) {
            if ((*env)->PushLocalFrame(env, 8) == 0) {
                jclass cls = find_app_class(
                    env, "exact/notes/NotesUnsafeBest", "exact.notes.NotesUnsafeBest"
                );
                jmethodID mid = get_static_method_id(env, cls, "bestPrimitive", "(JIJ)I");
                if (mid != NULL) {
                    jclass global_cls = (jclass)(*env)->NewGlobalRef(env, cls);
                    if (!clear_if_exception(env) && global_cls != NULL) {
                        g_mid_best_primitive = mid;
                        atomic_store_explicit(
                            &g_notes_unsafe_cls, global_cls, memory_order_release
                        );
                        unsafe_cls = global_cls;
                    }
                }
                (*env)->PopLocalFrame(env, NULL);
            } else {
                clear_if_exception(env);
            }
        }
        pthread_mutex_unlock(&g_direct_lock);
    }
    if (unsafe_cls == NULL) return 1;

    jint rc = (*env)->CallStaticIntMethod(
        env,
        unsafe_cls,
        g_mid_best_primitive,
        (jlong)(uintptr_t)table->bytes.data,
        (jint)table->bytes.length,
        (jlong)(uintptr_t)out
    );
    if (clear_if_exception(env) || rc != 0) return 1;
    return 0;
}

double kotlin_best_noop(uint64_t a, int32_t b) {
    JNIEnv *env = NULL;
    direct_tls_t *tls = NULL;
    jclass best_cls = NULL;
    if (!ensure_direct_ready(&env, &tls, &best_cls)) return -1.0;
    jdouble v = (*env)->CallStaticDoubleMethod(
        env, best_cls, g_mid_best_noop, (jlong)a, (jint)b
    );
    if (clear_if_exception(env)) return -1.0;
    return (double)v;
}

double kotlin_best_in_jvm(const exact_view *table, int32_t calls) {
    if (table == NULL) return -1.0;
    JNIEnv *env = NULL;
    direct_tls_t *tls = NULL;
    jclass best_cls = NULL;
    if (!ensure_direct_ready(&env, &tls, &best_cls)) return -1.0;
    jobject in_bb = (*env)->NewDirectByteBuffer(
        env, (void *)table->bytes.data, (jlong)table->bytes.length
    );
    if (clear_if_exception(env) || in_bb == NULL) return -1.0;
    jdouble v = (*env)->CallStaticDoubleMethod(
        env, best_cls, g_mid_best_in_jvm, in_bb, (jint)calls
    );
    (*env)->DeleteLocalRef(env, in_bb);
    if (clear_if_exception(env)) return -1.0;
    return (double)v;
}

/* ---------------- Library tables ---------------- */

static void put_u8(uint8_t *buf, size_t *pos, uint8_t v) { buf[(*pos)++] = v; }

static void put_u32(uint8_t *buf, size_t *pos, uint32_t v) {
    memcpy(buf + *pos, &v, 4);
    *pos += 4;
}

static void put_f64(uint8_t *buf, size_t *pos, double v) {
    put_u8(buf, pos, EXACT_NUMBER);
    memcpy(buf + *pos, &v, 8);
    *pos += 8;
}

static void put_str(uint8_t *buf, size_t *pos, const char *s) {
    uint32_t len = (uint32_t)strlen(s);
    put_u8(buf, pos, EXACT_TEXT);
    put_u32(buf, pos, len);
    memcpy(buf + *pos, s, len);
    *pos += len;
}

static void *open_notes(const exact_host *host) {
    return kotlin_open_class(host, "exact.notes.Notes");
}

static void *open_careless(const exact_host *host) {
    return kotlin_open_class(host, "exact.notes.Careless");
}

static void *open_waiting(const exact_host *host) {
    return kotlin_open_class(host, "exact.notes.Waiting");
}

static uint8_t g_notes_exports[1024];
static const void *const g_notes_functions[] = {(const void *)kotlin_best_direct};
static exact_library g_notes_library = {
    EXACT_LIBRARY_VERSION,
    sizeof(exact_library),
    {g_notes_exports, 0},
    g_notes_functions,
    1,
    open_notes,
    kotlin_turn,
    kotlin_release,
    kotlin_close,
};

static void init_notes_exports(void) {
    static const char *const names[] = {
        "addNote", "putNote", "readNotes", "count", "sum", "crash", "addThenCrash", "signOut", "reading", "best"
    };
    const uint32_t count = (uint32_t)(sizeof(names) / sizeof(names[0]));
    size_t pos = 0;
    put_u8(g_notes_exports, &pos, EXACT_LIST);
    put_u32(g_notes_exports, &pos, count);
    for (uint32_t i = 0; i < count; i++) {
        put_u8(g_notes_exports, &pos, EXACT_LIST);
        put_u32(g_notes_exports, &pos, 3);
        put_f64(g_notes_exports, &pos, (i + 1 == count) ? EXACT_EXPORT_FUNCTION : EXACT_EXPORT_SOURCE);
        put_str(g_notes_exports, &pos, names[i]);
        put_str(g_notes_exports, &pos, TYPES);
    }
    g_notes_library.exports.length = pos;
}

const exact_library *exact_library_notes_kotlin(const exact_platform *platform) {
    take_platform(platform);
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, init_notes_exports);
    return &g_notes_library;
}

static const uint8_t g_empty_exports[5] = {EXACT_LIST, 0, 0, 0, 0};

static const exact_library g_careless_library = {
    EXACT_LIBRARY_VERSION,
    sizeof(exact_library),
    {g_empty_exports, sizeof(g_empty_exports)},
    NULL,
    0,
    open_careless,
    kotlin_turn,
    kotlin_release,
    kotlin_close,
};

static const exact_library g_waiting_library = {
    EXACT_LIBRARY_VERSION,
    sizeof(exact_library),
    {g_empty_exports, sizeof(g_empty_exports)},
    NULL,
    0,
    open_waiting,
    kotlin_turn,
    kotlin_release,
    kotlin_close,
};

const exact_library *exact_library_careless_kotlin(const exact_platform *platform) {
    take_platform(platform);
    return &g_careless_library;
}
const exact_library *exact_library_waiting_kotlin(const exact_platform *platform) {
    take_platform(platform);
    return &g_waiting_library;
}

/* ---------------- Test probes (Careless, Waiting, Value codec, faults) ---------------- */

static bool call_probe_env(JNIEnv **env_out, bool *attached_out) {
    JavaVM *vm = get_java_vm();
    if (vm == NULL) return false;
    return get_or_attach_env(vm, env_out, true, attached_out);
}

static void end_probe_env(bool attached) {
    if (attached) {
        JavaVM *vm = get_java_vm();
        if (vm != NULL) (*vm)->DetachCurrentThread(vm);
    }
}

int32_t kotlin_careless_take_read_at_close(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -2;
    int32_t res = -2;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "takeReadAtClose", "()I");
            if (!clear_if_exception(env) && mid != NULL) {
                jint v = (*env)->CallStaticIntMethod(env, cls, mid);
                if (!clear_if_exception(env)) res = (int32_t)v;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return res;
}

void kotlin_careless_reset_bg_status(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "resetBgStatus", "()V");
            if (!clear_if_exception(env) && mid != NULL) {
                (*env)->CallStaticVoidMethod(env, cls, mid);
                clear_if_exception(env);
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
}

int32_t kotlin_careless_load_bg_status(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    int32_t res = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "loadBgStatus", "()I");
            if (!clear_if_exception(env) && mid != NULL) {
                jint v = (*env)->CallStaticIntMethod(env, cls, mid);
                if (!clear_if_exception(env)) res = (int32_t)v;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return res;
}

ptrdiff_t kotlin_value_roundtrip(
    const uint8_t *input, size_t input_len, uint8_t *out, size_t out_cap
) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    ptrdiff_t written = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        jmethodID mid = get_static_method_id(env, cls, "valueRoundtrip", "([B)[B");
        if (mid != NULL) {
            jbyteArray in_arr = (*env)->NewByteArray(env, (jsize)input_len);
            if (!clear_if_exception(env) && in_arr != NULL) {
                bool copied = true;
                if (input_len > 0 && input != NULL) {
                    (*env)->SetByteArrayRegion(
                        env, in_arr, 0, (jsize)input_len, (const jbyte *)input
                    );
                    copied = !clear_if_exception(env);
                }
                if (copied) {
                    jbyteArray res = (jbyteArray)(*env)->CallStaticObjectMethod(env, cls, mid, in_arr);
                    if (!clear_if_exception(env) && res != NULL) {
                        jsize len = (*env)->GetArrayLength(env, res);
                        if (len >= 0 && (size_t)len <= out_cap) {
                            if (len > 0 && out != NULL) {
                                (*env)->GetByteArrayRegion(env, res, 0, len, (jbyte *)out);
                            }
                            if (!clear_if_exception(env)) written = (ptrdiff_t)len;
                        }
                    }
                }
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return written;
}

ptrdiff_t kotlin_value_encode_sample(uint8_t *out, size_t out_cap) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    ptrdiff_t written = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "valueEncodeSample", "()[B");
            if (!clear_if_exception(env) && mid != NULL) {
                jbyteArray res = (jbyteArray)(*env)->CallStaticObjectMethod(env, cls, mid);
                if (!clear_if_exception(env) && res != NULL) {
                    jsize len = (*env)->GetArrayLength(env, res);
                    if (len >= 0 && (size_t)len <= out_cap) {
                        if (len > 0 && out != NULL) {
                            (*env)->GetByteArrayRegion(env, res, 0, len, (jbyte *)out);
                        }
                        if (!clear_if_exception(env)) written = (ptrdiff_t)len;
                    }
                }
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return written;
}

int32_t kotlin_recover_faults(int32_t warmup_iterations) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "recoverFaults", "(I)I");
            if (!clear_if_exception(env) && mid != NULL) {
                jint v = (*env)->CallStaticIntMethod(env, cls, mid, (jint)warmup_iterations);
                if (!clear_if_exception(env)) rc = (int32_t)v;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return rc;
}

int32_t kotlin_test_check_jni_bridge_private(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "checkJniBridgePrivate", "()I");
            if (!clear_if_exception(env) && mid != NULL) {
                jint v = (*env)->CallStaticIntMethod(env, cls, mid);
                if (!clear_if_exception(env)) rc = (int32_t)v;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return rc;
}

void *kotlin_test_get_java_vm(void) {
    return (void *)get_java_vm();
}

void *kotlin_test_make_counting_loader(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return NULL;
    jobject global_loader = NULL;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(
                env, cls, "makeCountingClassLoader", "()Ljava/lang/ClassLoader;"
            );
            if (!clear_if_exception(env) && mid != NULL) {
                jobject local_loader = (*env)->CallStaticObjectMethod(env, cls, mid);
                if (!clear_if_exception(env) && local_loader != NULL) {
                    global_loader = (*env)->NewGlobalRef(env, local_loader);
                    if (clear_if_exception(env)) global_loader = NULL;
                }
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return (void *)global_loader;
}

int32_t kotlin_test_counting_loader_hits(void) {
    JNIEnv *env = NULL;
    bool attached = false;
    if (!call_probe_env(&env, &attached)) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_app_class(env, "exact/notes/TestProbes", "exact.notes.TestProbes");
        if (cls != NULL) {
            jmethodID mid = (*env)->GetStaticMethodID(env, cls, "countingClassLoaderHits", "()I");
            if (!clear_if_exception(env) && mid != NULL) {
                jint v = (*env)->CallStaticIntMethod(env, cls, mid);
                if (!clear_if_exception(env)) rc = (int32_t)v;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    end_probe_env(attached);
    return rc;
}

#ifndef __ANDROID__
int32_t kotlin_create_jvm(const char *classpath, int32_t check_jni) {
    if (get_java_vm() != NULL) return 0;
    if (classpath == NULL) return -1;

    const char *prefix = "-Djava.class.path=";
    size_t cp_opt_len = strlen(prefix) + strlen(classpath) + 1;
    char *cp_opt = (char *)malloc(cp_opt_len);
    if (cp_opt == NULL) return -1;
    memcpy(cp_opt, prefix, strlen(prefix));
    memcpy(cp_opt + strlen(prefix), classpath, strlen(classpath) + 1);

    JavaVMOption options[3];
    jint n_opts = 0;
    options[n_opts++].optionString = cp_opt;
    options[n_opts++].optionString = (char *)"-Djava.awt.headless=true";
    if (check_jni) {
        options[n_opts++].optionString = (char *)"-Xcheck:jni";
    }

    JavaVMInitArgs args;
    memset(&args, 0, sizeof(args));
    args.version = JNI_VERSION_1_6;
    args.nOptions = n_opts;
    args.options = options;
    args.ignoreUnrecognized = JNI_FALSE;

    JavaVM *vm = NULL;
    void *env = NULL;
    jint rc = JNI_CreateJavaVM(&vm, &env, &args);
    free(cp_opt);
    if (rc != JNI_OK || vm == NULL) return (int32_t)rc;
    atomic_store_explicit(&g_loaded_vm, vm, memory_order_release);
    return 0;
}
#endif
