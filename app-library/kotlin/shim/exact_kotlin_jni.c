/* Test fixture JNI shim for Kotlin (`Notes`, `Careless`, `Waiting`, direct-function benchmarks,
 * and test probes, LLP 1279, step 1). Shares the core JNI lifecycle with `exact_kotlin_app.c`. */
#define EXACT_KOTLIN_SHIM_CORE_ONLY
#include "exact_kotlin_app.c"
#include "exact_kotlin_jni.h"

#define TYPES "notes-1"

static kotlin_library_slot_t g_notes_slot = KOTLIN_LIBRARY_SLOT_INIT;
static kotlin_library_slot_t g_careless_slot = KOTLIN_LIBRARY_SLOT_INIT;
static kotlin_library_slot_t g_waiting_slot = KOTLIN_LIBRARY_SLOT_INIT;

int64_t kotlin_shim_open_global_refs(void) {
    return atomic_load_explicit(&g_open_global_refs, memory_order_acquire);
}

/* ---------------- Direct function `best` & JNI fast paths ---------------- */

typedef struct {
    JavaVM *vm;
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
    if (tls->out_bb != NULL || tls->in_bb != NULL) {
        void *existing = NULL;
        jint rc = (*tls->vm)->GetEnv(tls->vm, &existing, JNI_VERSION_1_6);
        if (rc == JNI_OK) {
            env = (JNIEnv *)existing;
        } else if (rc == JNI_EDETACHED && attach_as_daemon(tls->vm, &env) == JNI_OK) {
            temp_attached = true;
        }
    }
    if (env != NULL) {
        if (tls->out_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->out_bb);
            TRACK_GLOBAL_REF_SUB();
        }
        if (tls->in_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->in_bb);
            TRACK_GLOBAL_REF_SUB();
        }
        if (temp_attached) {
            (*tls->vm)->DetachCurrentThread(tls->vm);
        }
    }
    free(tls->in_ptr);
    free(tls->out_ptr);
    free(tls);
}

static void init_direct_key(void) {
    g_direct_key_ready = (pthread_key_create(&g_direct_key, destroy_direct_tls) == 0);
}

static bool ensure_direct_ready(JNIEnv **env_out, direct_tls_t **tls_out, jclass *cls_out) {
    JavaVM *vm = kotlin_slot_vm(&g_notes_slot);
    JNIEnv *env = ensure_thread_attached(vm);
    if (env == NULL || (*env)->ExceptionCheck(env)) return false;

    pthread_once(&g_direct_key_once, init_direct_key);
    if (!g_direct_key_ready) return false;

    direct_tls_t *tls = (direct_tls_t *)pthread_getspecific(g_direct_key);
    if (tls == NULL) {
        tls = (direct_tls_t *)calloc(1, sizeof(direct_tls_t));
        if (tls == NULL) return false;
        tls->vm = vm;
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
        TRACK_GLOBAL_REF_ADD();
        pthread_setspecific(g_direct_key, tls);
    }

    jclass best_cls = atomic_load_explicit(&g_notes_best_cls, memory_order_acquire);
    if (best_cls == NULL) {
        pthread_mutex_lock(&g_direct_lock);
        best_cls = atomic_load_explicit(&g_notes_best_cls, memory_order_relaxed);
        if (best_cls == NULL) {
            if ((*env)->PushLocalFrame(env, 16) == 0) {
                jobject loader = kotlin_slot_local_loader(&g_notes_slot, env);
                jclass cls = find_app_class(
                    env, loader, "exact/notes/NotesBest", "exact.notes.NotesBest"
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
    jint rc = (*env)->CallStaticIntMethod(env, best_cls, g_mid_best_direct, in_bb, tls->out_bb);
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
        TRACK_GLOBAL_REF_ADD();
        if (tls->in_bb != NULL) {
            (*env)->DeleteGlobalRef(env, tls->in_bb);
            TRACK_GLOBAL_REF_SUB();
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
                jobject loader = kotlin_slot_local_loader(&g_notes_slot, env);
                jclass cls = find_app_class(
                    env, loader, "exact/notes/NotesUnsafeBest", "exact.notes.NotesUnsafeBest"
                );
                jmethodID mid = get_static_method_id(env, cls, "bestPrimitive", "(JIJ)I");
                if (mid != NULL) {
                    jclass global_cls = (jclass)(*env)->NewGlobalRef(env, cls);
                    if (!clear_if_exception(env) && global_cls != NULL) {
                        g_mid_best_primitive = mid;
                        atomic_store_explicit(&g_notes_unsafe_cls, global_cls, memory_order_release);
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
    jdouble v = (*env)->CallStaticDoubleMethod(env, best_cls, g_mid_best_noop, (jlong)a, (jint)b);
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
    jdouble v = (*env)->CallStaticDoubleMethod(env, best_cls, g_mid_best_in_jvm, in_bb, (jint)calls);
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
    return kotlin_open_impl(&g_notes_slot, host, "exact.notes.Notes", false, false);
}

static void *open_careless(const exact_host *host) {
    return kotlin_open_impl(&g_careless_slot, host, "exact.notes.Careless", false, false);
}

static void *open_waiting(const exact_host *host) {
    return kotlin_open_impl(&g_waiting_slot, host, "exact.notes.Waiting", false, false);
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
    kotlin_slot_take_platform(&g_notes_slot, platform);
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
    kotlin_slot_take_platform(&g_careless_slot, platform);
    return &g_careless_library;
}
const exact_library *exact_library_waiting_kotlin(const exact_platform *platform) {
    kotlin_slot_take_platform(&g_waiting_slot, platform);
    return &g_waiting_library;
}

/* ---------------- Test probes (Careless, Waiting, Value codec, faults) ---------------- */

static JNIEnv *probe_env(void) {
    JNIEnv *env = ensure_thread_attached(get_default_vm());
    return (env != NULL && !(*env)->ExceptionCheck(env)) ? env : NULL;
}

static jclass find_test_probes(JNIEnv *env) {
    return find_app_class(env, NULL, "exact/notes/TestProbes", "exact.notes.TestProbes");
}

int32_t kotlin_careless_take_read_at_close(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -2;
    int32_t res = -2;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "takeReadAtClose", "()I");
        if (mid != NULL) {
            jint v = (*env)->CallStaticIntMethod(env, cls, mid);
            if (!clear_if_exception(env)) res = (int32_t)v;
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return res;
}

void kotlin_careless_reset_bg_status(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "resetBgStatus", "()V");
        if (mid != NULL) {
            (*env)->CallStaticVoidMethod(env, cls, mid);
            clear_if_exception(env);
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
}

int32_t kotlin_careless_load_bg_status(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    int32_t res = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "loadBgStatus", "()I");
        if (mid != NULL) {
            jint v = (*env)->CallStaticIntMethod(env, cls, mid);
            if (!clear_if_exception(env)) res = (int32_t)v;
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return res;
}

ptrdiff_t kotlin_value_roundtrip(
    const uint8_t *input, size_t input_len, uint8_t *out, size_t out_cap
) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    ptrdiff_t written = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "valueRoundtrip", "([B)[B");
        if (mid != NULL) {
            jbyteArray in_arr = (*env)->NewByteArray(env, (jsize)input_len);
            if (!clear_if_exception(env) && in_arr != NULL) {
                bool copied = true;
                if (input_len > 0 && input != NULL) {
                    (*env)->SetByteArrayRegion(env, in_arr, 0, (jsize)input_len, (const jbyte *)input);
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
    return written;
}

ptrdiff_t kotlin_value_encode_sample(uint8_t *out, size_t out_cap) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    ptrdiff_t written = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "valueEncodeSample", "()[B");
        if (mid != NULL) {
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
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return written;
}

int32_t kotlin_recover_faults(int32_t warmup_iterations) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "recoverFaults", "(I)I");
        if (mid != NULL) {
            jint v = (*env)->CallStaticIntMethod(env, cls, mid, (jint)warmup_iterations);
            if (!clear_if_exception(env)) rc = (int32_t)v;
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return rc;
}

int32_t kotlin_test_check_jni_bridge_private(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "checkJniBridgePrivate", "()I");
        if (mid != NULL) {
            jint v = (*env)->CallStaticIntMethod(env, cls, mid);
            if (!clear_if_exception(env)) rc = (int32_t)v;
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return rc;
}

void *kotlin_test_get_java_vm(void) {
    return (void *)get_default_vm();
}

void *kotlin_test_make_counting_loader(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return NULL;
    jobject global_loader = NULL;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(
            env, cls, "makeCountingClassLoader", "()Ljava/lang/ClassLoader;"
        );
        if (mid != NULL) {
            jobject local_loader = (*env)->CallStaticObjectMethod(env, cls, mid);
            if (!clear_if_exception(env) && local_loader != NULL) {
                global_loader = (*env)->NewGlobalRef(env, local_loader);
                if (clear_if_exception(env)) global_loader = NULL;
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return (void *)global_loader;
}

int32_t kotlin_test_counting_loader_hits(void) {
    JNIEnv *env = probe_env();
    if (env == NULL) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 16) == 0) {
        jclass cls = find_test_probes(env);
        jmethodID mid = get_static_method_id(env, cls, "countingClassLoaderHits", "()I");
        if (mid != NULL) {
            jint v = (*env)->CallStaticIntMethod(env, cls, mid);
            if (!clear_if_exception(env)) rc = (int32_t)v;
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return rc;
}

/* Exercises mid-open failure cleanup: `open` succeeds in Java then aborts before returning. */
int32_t kotlin_test_open_mid_failure_closes(const exact_host *host) {
    atomic_store_explicit(&g_last_mid_open_closed, -1, memory_order_release);
    void *res = kotlin_open_impl(&g_careless_slot, host, "exact.notes.Careless", false, true);
    int32_t closed = atomic_load_explicit(&g_last_mid_open_closed, memory_order_acquire);
    return (res == NULL && closed == 1) ? 0 : 1;
}

/* Registers natives on a second `JniBridge` class loaded by an isolated child-first loader. */
int32_t kotlin_test_second_loader_registers_natives(
    const char *jar_path, const exact_host *host
) {
    JNIEnv *env = probe_env();
    if (env == NULL || jar_path == NULL || host == NULL) return -1;
    int32_t rc = -1;
    if ((*env)->PushLocalFrame(env, 24) == 0) {
        jclass file_cls = (*env)->FindClass(env, "java/io/File");
        jmethodID file_init = get_method_id(env, file_cls, "<init>", "(Ljava/lang/String;)V");
        jmethodID to_uri = get_method_id(env, file_cls, "toURI", "()Ljava/net/URI;");
        jclass uri_cls = (*env)->FindClass(env, "java/net/URI");
        jmethodID to_url = get_method_id(env, uri_cls, "toURL", "()Ljava/net/URL;");
        jclass url_cls = (*env)->FindClass(env, "java/net/URL");
        jclass ucl_cls = (*env)->FindClass(env, "java/net/URLClassLoader");
        jmethodID ucl_init = get_method_id(
            env, ucl_cls, "<init>", "([Ljava/net/URL;Ljava/lang/ClassLoader;)V"
        );
        jstring path_str = (*env)->NewStringUTF(env, jar_path);
        if (!clear_if_exception(env) && file_init && to_uri && to_url && ucl_init && path_str) {
            jobject file_obj = (*env)->NewObject(env, file_cls, file_init, path_str);
            jobject uri_obj = (!clear_if_exception(env) && file_obj)
                ? (*env)->CallObjectMethod(env, file_obj, to_uri) : NULL;
            jobject url_obj = (!clear_if_exception(env) && uri_obj)
                ? (*env)->CallObjectMethod(env, uri_obj, to_url) : NULL;
            jobjectArray urls = (!clear_if_exception(env) && url_obj)
                ? (*env)->NewObjectArray(env, 1, url_cls, url_obj) : NULL;
            jobject isolated = (!clear_if_exception(env) && urls)
                ? (*env)->NewObject(env, ucl_cls, ucl_init, urls, NULL) : NULL;
            if (!clear_if_exception(env) && isolated != NULL) {
                jclass bridge2 = find_app_class(
                    env, isolated, "exact/app/JniBridge", "exact.app.JniBridge"
                );
                if (bridge2 != NULL && register_bridge_natives(env, bridge2)) {
                    jmethodID wake_mid = get_static_method_id(env, bridge2, "nativeWake", "(JJJ)V");
                    if (wake_mid != NULL) {
                        (*env)->CallStaticVoidMethod(
                            env,
                            bridge2,
                            wake_mid,
                            (jlong)(uintptr_t)host->wake,
                            (jlong)(uintptr_t)host->context,
                            (jlong)host->opening
                        );
                        if (!clear_if_exception(env)) rc = 0;
                    }
                }
            }
        }
        (*env)->PopLocalFrame(env, NULL);
    } else {
        clear_if_exception(env);
    }
    return rc;
}

#ifndef __ANDROID__
int32_t kotlin_create_jvm(const char *classpath, int32_t check_jni) {
    if (get_default_vm() != NULL) return 0;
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
