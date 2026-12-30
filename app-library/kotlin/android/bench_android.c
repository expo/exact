/* Native timing harness driven by `AndroidBenchMainKt` under Android `app_process`
 * (LLP 1279, step 1, item 9). Compiles for `aarch64-linux-android` with the NDK and for macOS
 * host self-tests. */
#define _POSIX_C_SOURCE 200809L

#include "exact_kotlin_jni.h"
#include "exact_library.h"

#include <dlfcn.h>
#include <errno.h>
#include <jni.h>
#include <math.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef exact_library_entry *library_fn_t;
typedef int32_t (*best_fn_t)(const exact_view *, exact_kotlin_best *);
typedef double (*noop_fn_t)(uint64_t, int32_t);
typedef double (*in_jvm_fn_t)(const exact_view *, int32_t);
typedef int64_t (*refs_fn_t)(void);

static double now_us(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1e6 + (double)ts.tv_nsec * 1e-3;
}

static int cmp_double(const void *a, const void *b) {
    double da = *(const double *)a;
    double db = *(const double *)b;
    return (da > db) - (da < db);
}

/* ---------------- IBSL v1 slab builder matching `orders(rows)` ---------------- */

typedef struct {
    uint8_t *data;
    size_t len;
    exact_kotlin_best expected;
} orders_table_t;

static void write_u32(uint8_t *p, uint32_t v) { memcpy(p, &v, 4); }
static void write_f64(uint8_t *p, double v) { memcpy(p, &v, 8); }

static orders_table_t build_orders(uint32_t rows) {
    const uint32_t HEADER = 64, DIR = 24, STRIDE = 32;
    uint32_t rows_off = HEADER + rows * DIR;
    uint32_t pool_off = rows_off + rows * STRIDE;
    size_t pool_cap = (size_t)rows * 16 + 64;
    char *pool = (char *)malloc(pool_cap);
    uint32_t *name_off = (uint32_t *)malloc((size_t)(rows ? rows : 1) * sizeof(uint32_t));
    uint32_t *name_len = (uint32_t *)malloc((size_t)(rows ? rows : 1) * sizeof(uint32_t));
    double *prices = (double *)malloc((size_t)(rows ? rows : 1) * sizeof(double));
    double *qtys = (double *)malloc((size_t)(rows ? rows : 1) * sizeof(double));
    uint32_t *actives = (uint32_t *)malloc((size_t)(rows ? rows : 1) * sizeof(uint32_t));

    exact_kotlin_best exp = {0.0, 0, 0};
    double most = 0.0;
    uint32_t rnd = 1;
    uint32_t pool_len = 0;
    for (uint32_t i = 0; i < rows; i++) {
        rnd = rnd * 1664525u + 1013904223u;
        double price = (double)(rnd >> 16);
        double qty = (double)((rnd >> 8) & 0xffu);
        uint32_t active = (rnd >> 31) == 1u ? 1u : 0u;
        prices[i] = price;
        qtys[i] = qty;
        actives[i] = active;
        if (active) {
            double v = price * qty;
            exp.total += v;
            if (exp.active == 0 || v > most) {
                most = v;
                exp.row = i;
            }
            exp.active++;
        }
        int n = snprintf(pool + pool_len, pool_cap - pool_len, "order %u", i);
        name_off[i] = pool_len;
        name_len[i] = (uint32_t)n;
        pool_len += (uint32_t)n;
    }

    size_t total_len = (((size_t)pool_off + pool_len) + 7u) & ~(size_t)7u;
    uint8_t *buf = (uint8_t *)calloc(1, total_len);
    write_u32(buf + 0, 0x4c534249u);
    write_u32(buf + 4, 1u);
    write_u32(buf + 24, rows);
    write_u32(buf + 28, STRIDE);
    write_u32(buf + 32, 1u);
    write_u32(buf + 36, HEADER);
    write_u32(buf + 40, rows_off);
    write_u32(buf + 44, pool_off);
    write_u32(buf + 48, pool_len);
    write_u32(buf + 52, pool_len);

    for (uint32_t i = 0; i < rows; i++) {
        uint8_t *row = buf + rows_off + (size_t)i * STRIDE;
        write_f64(row + 0, prices[i]);
        write_f64(row + 8, qtys[i]);
        write_u32(row + 16, actives[i]);
        write_u32(row + 20, name_off[i]);
        write_u32(row + 24, name_len[i]);
    }
    memcpy(buf + pool_off, pool, pool_len);

    free(pool);
    free(name_off);
    free(name_len);
    free(prices);
    free(qtys);
    free(actives);

    orders_table_t out = {buf, total_len, exp};
    return out;
}

/* ---------------- Plan value writer/reader for minimal carrier ---------------- */

typedef struct {
    uint8_t *data;
    size_t len, cap;
} buf_t;

static void buf_put(buf_t *b, const void *src, size_t n) {
    if (b->len + n > b->cap) {
        size_t next = b->cap ? b->cap * 2 : 256;
        while (next < b->len + n) next *= 2;
        b->data = (uint8_t *)realloc(b->data, next);
        b->cap = next;
    }
    if (n) memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void put_u8(buf_t *b, uint8_t v) { buf_put(b, &v, 1); }
static void put_u32(buf_t *b, uint32_t v) { buf_put(b, &v, 4); }
static void put_num(buf_t *b, double v) { put_u8(b, EXACT_NUMBER); buf_put(b, &v, 8); }
static void put_bool(buf_t *b, bool v) { put_u8(b, EXACT_BOOL); put_u8(b, v ? 1 : 0); }
static void put_list(buf_t *b, uint32_t n) { put_u8(b, EXACT_LIST); put_u32(b, n); }
static void put_str(buf_t *b, const char *s) {
    uint32_t n = (uint32_t)strlen(s);
    put_u8(b, EXACT_TEXT);
    put_u32(b, n);
    buf_put(b, s, n);
}

typedef struct {
    const uint8_t *p, *end;
    bool err;
} rd_t;

static void rd_take(rd_t *r, void *dst, size_t n) {
    if ((size_t)(r->end - r->p) < n) {
        r->err = true;
        memset(dst, 0, n);
        return;
    }
    memcpy(dst, r->p, n);
    r->p += n;
}
static uint8_t rd_u8(rd_t *r) { uint8_t v = 0; rd_take(r, &v, 1); return v; }
static uint32_t rd_u32(rd_t *r) { uint32_t v = 0; rd_take(r, &v, 4); return v; }
static double rd_num(rd_t *r) {
    if (rd_u8(r) != EXACT_NUMBER) r->err = true;
    double v = 0;
    rd_take(r, &v, 8);
    return v;
}
static void rd_skip(rd_t *r) {
    uint8_t tag = rd_u8(r);
    if (tag == EXACT_NUMBER) { double d; rd_take(r, &d, 8); }
    else if (tag == EXACT_BOOL) { rd_u8(r); }
    else if (tag == EXACT_TEXT) {
        uint32_t n = rd_u32(r);
        if ((size_t)(r->end - r->p) < n) r->err = true; else r->p += n;
    } else if (tag == EXACT_UNIT || tag == EXACT_NONE) {
    } else if (tag == EXACT_SOME) { rd_skip(r); }
    else if (tag == EXACT_LIST || tag == EXACT_RECORD) {
        uint32_t n = rd_u32(r);
        for (uint32_t i = 0; i < n && !r->err; i++) rd_skip(r);
    } else {
        r->err = true;
    }
}

/* ---------------- Minimal worker-thread carrier for benchmark turns ---------------- */

typedef struct {
    const exact_library *lib;
    pthread_t thread;
    pthread_mutex_t mu;
    pthread_cond_t cv_worker;
    pthread_cond_t cv_caller;
    bool stop;
    bool woken;
    bool pending;
    uint32_t batch_calls;
    const char *source;
    const orders_table_t *table;
    double sum_rounds;
    uint32_t answered;
    double last_number;
    bool failed;
} mini_carrier_t;

static void mini_wake(void *ctx, uint64_t opening) {
    (void)opening;
    mini_carrier_t *c = (mini_carrier_t *)ctx;
    pthread_mutex_lock(&c->mu);
    c->woken = true;
    pthread_cond_signal(&c->cv_worker);
    pthread_mutex_unlock(&c->mu);
}

static void *worker_main(void *arg) {
    mini_carrier_t *c = (mini_carrier_t *)arg;
    exact_host host = {1, c, mini_wake};
    void *app = c->lib->open(&host);
    if (!app) {
        pthread_mutex_lock(&c->mu);
        c->failed = true;
        c->pending = false;
        pthread_cond_signal(&c->cv_caller);
        pthread_mutex_unlock(&c->mu);
        return NULL;
    }

    bool first_turn = true;
    uint64_t next_call = 1;
    uint64_t next_handle = 1;
    uint64_t pending_keep = 0;
    bool again = false;
    buf_t ev = {0};

    for (;;) {
        uint32_t want_calls = 0;
        const char *source = NULL;
        const orders_table_t *table = NULL;
        double sum_rounds = 1.0;

        pthread_mutex_lock(&c->mu);
        while (!c->stop && !c->pending && !c->woken && !again && pending_keep == 0) {
            pthread_cond_wait(&c->cv_worker, &c->mu);
        }
        if (c->stop && !c->pending) {
            pthread_mutex_unlock(&c->mu);
            break;
        }
        if (c->pending && c->batch_calls > 0) {
            want_calls = c->batch_calls;
            c->batch_calls = 0;
            source = c->source;
            table = c->table;
            sum_rounds = c->sum_rounds;
        }
        c->woken = false;
        pthread_mutex_unlock(&c->mu);

        ev.len = 0;
        uint32_t count = 0;
        put_list(&ev, 0);
        if (first_turn) {
            first_turn = false;
            count++;
            put_list(&ev, 2);
            put_num(&ev, EXACT_OPENED);
            put_bool(&ev, false);
        }
        if (pending_keep != 0) {
            count++;
            put_list(&ev, 3);
            put_num(&ev, EXACT_KEPT);
            put_num(&ev, (double)pending_keep);
            put_bool(&ev, true);
            pending_keep = 0;
        }

        exact_view view = {0, {NULL, 0}};
        size_t view_count = 0;
        for (uint32_t i = 0; i < want_calls; i++) {
            count++;
            put_list(&ev, 5);
            put_num(&ev, EXACT_CALL);
            put_num(&ev, (double)(next_call++));
            put_str(&ev, source);
            if (table != NULL) {
                put_list(&ev, 1);
                put_num(&ev, sum_rounds);
                put_list(&ev, 1);
                put_num(&ev, 0.0);
                view.handle = next_handle++;
                view.bytes.data = table->data;
                view.bytes.length = table->len;
                view_count = 1;
            } else {
                put_list(&ev, 0);
                put_list(&ev, 0);
            }
        }
        memcpy(ev.data + 1, &count, 4);

        exact_batch in_batch = {{ev.data, ev.len}, view_count ? &view : NULL, view_count};
        exact_batch out_batch = {{NULL, 0}, NULL, 0};
        again = false;
        int32_t rc = c->lib->turn(app, &in_batch, &out_batch);
        if (rc != 0) {
            pthread_mutex_lock(&c->mu);
            c->failed = true;
            c->pending = false;
            pthread_cond_signal(&c->cv_caller);
            pthread_mutex_unlock(&c->mu);
            break;
        }

        uint32_t got_answers = 0;
        double last_num = 0.0;
        if (out_batch.records.length > 0 && out_batch.records.data != NULL) {
            rd_t r = {out_batch.records.data, out_batch.records.data + out_batch.records.length, false};
            if (rd_u8(&r) == EXACT_LIST) {
                uint32_t nrec = rd_u32(&r);
                for (uint32_t i = 0; i < nrec && !r.err; i++) {
                    if (rd_u8(&r) != EXACT_LIST) { r.err = true; break; }
                    uint32_t nf = rd_u32(&r);
                    int kind = (int)rd_num(&r);
                    if (kind == EXACT_ANSWER && nf == 3) {
                        (void)rd_num(&r);
                        if (r.p < r.end && *r.p == EXACT_NUMBER) {
                            last_num = rd_num(&r);
                        } else {
                            rd_skip(&r);
                        }
                        got_answers++;
                    } else if (kind == EXACT_KEEP && nf == 2) {
                        pending_keep = (uint64_t)rd_num(&r);
                    } else if (kind == EXACT_RELEASE && nf == 2) {
                        (void)rd_num(&r);
                    } else if (kind == EXACT_AGAIN && nf == 1) {
                        again = true;
                    } else {
                        for (uint32_t f = 1; f < nf && !r.err; f++) rd_skip(&r);
                    }
                }
            }
        }
        c->lib->release(app);

        if (got_answers > 0) {
            pthread_mutex_lock(&c->mu);
            c->answered += got_answers;
            c->last_number = last_num;
            if (c->answered == 0 || c->batch_calls == 0) {
                pthread_cond_signal(&c->cv_caller);
            }
            pthread_mutex_unlock(&c->mu);
        }
    }

    c->lib->close(app);
    free(ev.data);
    return NULL;
}

static bool mini_run_calls(
    mini_carrier_t *c, const char *source, uint32_t n, const orders_table_t *table, double rounds,
    double *last_num_out
) {
    pthread_mutex_lock(&c->mu);
    c->source = source;
    c->batch_calls = n;
    c->table = table;
    c->sum_rounds = rounds;
    c->answered = 0;
    c->pending = true;
    pthread_cond_signal(&c->cv_worker);
    struct timespec deadline;
    clock_gettime(CLOCK_REALTIME, &deadline);
    deadline.tv_sec += 60;
    while (!c->failed && c->answered < n) {
        if (pthread_cond_timedwait(&c->cv_caller, &c->mu, &deadline) == ETIMEDOUT) {
            c->failed = true;
            break;
        }
    }
    c->pending = false;
    bool ok = !c->failed;
    if (last_num_out) *last_num_out = c->last_number;
    pthread_mutex_unlock(&c->mu);
    return ok;
}

typedef struct {
    best_fn_t best_direct;
    best_fn_t best_reused;
    noop_fn_t best_noop;
    in_jvm_fn_t best_in_jvm;
    const orders_table_t *t1;
    const orders_table_t *t4096;
    bool smoke;
    int rc;
} direct_args_t;

static void bench_direct_one(const char *label, best_fn_t fn, const orders_table_t *t, int samples, int batch) {
    exact_view view = {1, {t->data, t->len}};
    exact_kotlin_best found = {0};
    double *times = (double *)malloc((size_t)samples * sizeof(double));
    for (int w = 0; w < samples / 10 + 1; w++) {
        for (int j = 0; j < batch; j++) fn(&view, &found);
    }
    for (int i = 0; i < samples; i++) {
        double t0 = now_us();
        for (int j = 0; j < batch; j++) fn(&view, &found);
        times[i] = (now_us() - t0) / (double)batch;
    }
    qsort(times, (size_t)samples, sizeof(double), cmp_double);
    printf("%s: p50=%.3f us p95=%.3f us\n", label, times[samples / 2], times[samples * 95 / 100]);
    free(times);
}

static void *direct_thread_main(void *arg) {
    direct_args_t *a = (direct_args_t *)arg;
    const orders_table_t *tables[2] = {a->t1, a->t4096};
    const int row_counts[2] = {1, 4096};
    int samples = a->smoke ? 10 : 200;
    int batch = a->smoke ? 20 : 1000;

    for (int k = 0; k < 2; k++) {
        const orders_table_t *t = tables[k];
        exact_view view = {1, {t->data, t->len}};
        exact_kotlin_best d1 = {0}, d2 = {0};
        if (a->best_direct(&view, &d1) != 0 || a->best_reused(&view, &d2) != 0) {
            a->rc = 2;
            return NULL;
        }
        if (fabs(d1.total - t->expected.total) > 1e-6 || d1.active != t->expected.active ||
            d1.row != t->expected.row || d2.active != t->expected.active || d2.row != t->expected.row) {
            fprintf(stderr, "direct mismatch for %d rows\n", row_counts[k]);
            a->rc = 3;
            return NULL;
        }

        char label[128];
        snprintf(label, sizeof(label), "Kotlin bestDirect (%d rows)", row_counts[k]);
        bench_direct_one(label, a->best_direct, t, samples, batch);
        snprintf(label, sizeof(label), "Kotlin bestReused (%d rows)", row_counts[k]);
        bench_direct_one(label, a->best_reused, t, samples, batch);

        double *times = (double *)malloc((size_t)samples * sizeof(double));
        for (int w = 0; w < samples / 10 + 1; w++) (void)a->best_in_jvm(&view, batch);
        for (int i = 0; i < samples; i++) {
            double t0 = now_us();
            (void)a->best_in_jvm(&view, batch);
            times[i] = (now_us() - t0) / (double)batch;
        }
        qsort(times, (size_t)samples, sizeof(double), cmp_double);
        printf("Kotlin bestInJvm (%d rows): p50=%.3f us\n", row_counts[k], times[samples / 2]);

        for (int w = 0; w < samples / 10 + 1; w++) {
            for (int j = 0; j < batch; j++) (void)a->best_noop((uint64_t)j, row_counts[k]);
        }
        for (int i = 0; i < samples; i++) {
            double t0 = now_us();
            for (int j = 0; j < batch; j++) (void)a->best_noop((uint64_t)j, row_counts[k]);
            times[i] = (now_us() - t0) / (double)batch;
        }
        qsort(times, (size_t)samples, sizeof(double), cmp_double);
        printf("Kotlin bestNoop (%d rows): p50=%.3f us\n", row_counts[k], times[samples / 2]);
        free(times);
    }
    a->rc = 0;
    return NULL;
}

JNIEXPORT jint JNICALL Java_exact_notes_bench_BenchNative_runBench(
    JNIEnv *env, jclass cls, jstring jshim_path, jboolean smoke_flag
) {
    exact_platform platform = {NULL, NULL};
    jmethodID get_loader = (*env)->GetMethodID(
        env, (*env)->GetObjectClass(env, cls), "getClassLoader", "()Ljava/lang/ClassLoader;"
    );
    if (!get_loader || (*env)->GetJavaVM(env, (JavaVM **)&platform.java_vm) != JNI_OK) return 9;
    platform.class_loader = (*env)->NewGlobalRef(env, (*env)->CallObjectMethod(env, cls, get_loader));
    if (!platform.class_loader) return 9;

    const char *shim_path = (*env)->GetStringUTFChars(env, jshim_path, NULL);
    if (!shim_path) return 10;
    void *handle = dlopen(shim_path, RTLD_NOW | RTLD_GLOBAL);
    (*env)->ReleaseStringUTFChars(env, jshim_path, shim_path);
    if (!handle) {
        fprintf(stderr, "dlopen shim failed: %s\n", dlerror());
        return 11;
    }

    library_fn_t get_lib = (library_fn_t)dlsym(handle, "exact_library_notes_kotlin");
    best_fn_t best_direct = (best_fn_t)dlsym(handle, "kotlin_best_direct");
    best_fn_t best_reused = (best_fn_t)dlsym(handle, "kotlin_best_reused");
    noop_fn_t best_noop = (noop_fn_t)dlsym(handle, "kotlin_best_noop");
    in_jvm_fn_t best_in_jvm = (in_jvm_fn_t)dlsym(handle, "kotlin_best_in_jvm");
    refs_fn_t open_refs = (refs_fn_t)dlsym(handle, "kotlin_shim_open_global_refs");
    if (!get_lib || !best_direct || !best_reused || !best_noop || !best_in_jvm || !open_refs) {
        fprintf(stderr, "dlsym failed: %s\n", dlerror());
        return 12;
    }

    bool smoke = smoke_flag != JNI_FALSE;
    orders_table_t t1 = build_orders(1);
    orders_table_t t4096 = build_orders(4096);

    /* 1. Start worker thread and time the very first turn. */
    mini_carrier_t carrier;
    memset(&carrier, 0, sizeof(carrier));
    carrier.lib = get_lib(&platform);
    pthread_mutex_init(&carrier.mu, NULL);
    pthread_cond_init(&carrier.cv_worker, NULL);
    pthread_cond_init(&carrier.cv_caller, NULL);
    pthread_create(&carrier.thread, NULL, worker_main, &carrier);

    double t_first0 = now_us();
    if (!mini_run_calls(&carrier, "count", 1, NULL, 0.0, NULL)) return 20;
    double first_us = now_us() - t_first0;
    printf("Kotlin first turn: %.2f ms (%.0f us)\n", first_us / 1000.0, first_us);

    /* 2. Direct function timings on a separate non-Java pthread. */
    direct_args_t da = {best_direct, best_reused, best_noop, best_in_jvm, &t1, &t4096, smoke, 0};
    pthread_t dt;
    pthread_create(&dt, NULL, direct_thread_main, &da);
    pthread_join(dt, NULL);
    if (da.rc != 0) return 30 + da.rc;

    /* 3. Turn timings: single call, 1,000 calls at once, keep + thread. */
    int one_samples = smoke ? 50 : 5000;
    int many_samples = smoke ? 5 : 200;
    int kept_samples = smoke ? 10 : 500;
    double *times = (double *)malloc((size_t)one_samples * sizeof(double));

    for (int w = 0; w < one_samples / 10 + 1; w++) mini_run_calls(&carrier, "count", 1, NULL, 0.0, NULL);
    for (int i = 0; i < one_samples; i++) {
        double t0 = now_us();
        if (!mini_run_calls(&carrier, "count", 1, NULL, 0.0, NULL)) return 40;
        times[i] = now_us() - t0;
    }
    qsort(times, (size_t)one_samples, sizeof(double), cmp_double);
    printf("Kotlin count: p50=%.1f us p95=%.1f us\n", times[one_samples / 2], times[one_samples * 95 / 100]);

    for (int w = 0; w < many_samples / 5 + 1; w++) mini_run_calls(&carrier, "count", 1000, NULL, 0.0, NULL);
    for (int i = 0; i < many_samples; i++) {
        double t0 = now_us();
        if (!mini_run_calls(&carrier, "count", 1000, NULL, 0.0, NULL)) return 41;
        times[i] = (now_us() - t0) / 1000.0;
    }
    qsort(times, (size_t)many_samples, sizeof(double), cmp_double);
    printf("Kotlin 1000 calls at once: p50=%.2f us/call\n", times[many_samples / 2]);

    double sum_got = 0.0;
    for (int w = 0; w < kept_samples / 10 + 1; w++) {
        if (!mini_run_calls(&carrier, "sum", 1, &t4096, 1.0, &sum_got)) return 42;
    }
    if (fabs(sum_got - t4096.expected.total) > 1e-6) {
        fprintf(stderr, "sum mismatch: got %.2f expected %.2f\n", sum_got, t4096.expected.total);
        return 43;
    }
    for (int i = 0; i < kept_samples; i++) {
        double t0 = now_us();
        if (!mini_run_calls(&carrier, "sum", 1, &t4096, 1.0, &sum_got)) return 44;
        times[i] = now_us() - t0;
    }
    qsort(times, (size_t)kept_samples, sizeof(double), cmp_double);
    printf("Kotlin keep + thread (4096 rows): p50=%.1f us p95=%.1f us\n",
           times[kept_samples / 2], times[kept_samples * 95 / 100]);

    free(times);

    pthread_mutex_lock(&carrier.mu);
    carrier.stop = true;
    pthread_cond_signal(&carrier.cv_worker);
    pthread_mutex_unlock(&carrier.mu);
    pthread_join(carrier.thread, NULL);
    pthread_cond_destroy(&carrier.cv_caller);
    pthread_cond_destroy(&carrier.cv_worker);
    pthread_mutex_destroy(&carrier.mu);

    free(t1.data);
    free(t4096.data);

    int64_t leaked = open_refs();
    printf("Kotlin open global refs after close: %lld\n", (long long)leaked);
    fflush(stdout);
    return leaked == 0 ? 0 : 50;
}
