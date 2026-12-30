#ifndef __wasm__
#include <stdlib.h>
static void large_drop_view(uint64_t handle) {
    free((void *)(uintptr_t)handle);
}
#define EXACT_DROP_VIEW large_drop_view
#endif

#include "exact_app.h"

#define ONE_MIB (1024u * 1024u)

typedef struct {
    uint8_t *data;
    size_t len, cap;
} buf_t;

static void put(buf_t *b, const void *src, size_t n) {
    if (b->len + n > b->cap) {
        size_t next = b->cap ? b->cap * 2 : 256;
        while (next < b->len + n) next *= 2;
        uint8_t *p = (uint8_t *)realloc(b->data, next);
        if (!p) abort();
        b->data = p;
        b->cap = next;
    }
    if (n) memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void put_u8(buf_t *b, uint8_t v) { put(b, &v, 1); }
static void put_u32(buf_t *b, uint32_t v) { put(b, &v, 4); }
static void put_num(buf_t *b, double v) { put_u8(b, EXACT_NUMBER); put(b, &v, 8); }
static void put_list(buf_t *b, uint32_t n) { put_u8(b, EXACT_LIST); put_u32(b, n); }
static void put_text(buf_t *b, const void *s, size_t n) {
    put_u8(b, EXACT_TEXT);
    put_u32(b, (uint32_t)n);
    put(b, s, n);
}

typedef struct {
    const uint8_t *at, *end;
    bool bad;
} in_t;

static void take(in_t *in, void *dst, size_t n) {
    if ((size_t)(in->end - in->at) < n) {
        in->bad = true;
        memset(dst, 0, n);
        return;
    }
    memcpy(dst, in->at, n);
    in->at += n;
}

static uint32_t take_count(in_t *in, uint8_t tag) {
    uint8_t t = 0;
    uint32_t n = 0;
    take(in, &t, 1);
    in->bad |= (t != tag);
    take(in, &n, 4);
    return in->bad ? 0 : n;
}

static double take_num(in_t *in) {
    uint8_t t = 0;
    double v = 0;
    take(in, &t, 1);
    in->bad |= (t != EXACT_NUMBER);
    take(in, &v, 8);
    return v;
}

static exact_bytes take_text(in_t *in) {
    uint32_t n = take_count(in, EXACT_TEXT);
    exact_bytes b = {in->at, n};
    if ((size_t)(in->end - in->at) < n) {
        in->bad = true;
        b.length = 0;
    }
    in->at += b.length;
    return b;
}

static bool eq_str(exact_bytes s, const char *lit) {
    size_t n = strlen(lit);
    return s.length == n && memcmp(s.data, lit, n) == 0;
}

static size_t fmt_u64(char *out, uint64_t v) {
    char tmp[24];
    size_t n = 0;
    do {
        tmp[n++] = (char)('0' + (v % 10u));
        v /= 10u;
    } while (v != 0);
    for (size_t i = 0; i < n; i++) out[i] = tmp[n - 1 - i];
    return n;
}

static uint64_t fnv_bytes(uint64_t h, const void *data, size_t len) {
    const uint8_t *p = (const uint8_t *)data;
    for (size_t i = 0; i < len; i++) {
        h = (h ^ (uint64_t)p[i]) * 0x100000001b3ULL;
    }
    return h;
}

static uint64_t chunk_schema_id(void) {
    uint64_t h = 0xcbf29ce484222325ULL;
    uint32_t count = 2;
    h = fnv_bytes(h, &count, 4);
    const char *names[2] = {"id", "body"};
    const uint8_t kinds[2] = {1, 5}; /* F64, Str */
    for (int i = 0; i < 2; i++) {
        uint8_t meta[2] = {kinds[i], 0};
        uint32_t nlen = (uint32_t)strlen(names[i]);
        h = fnv_bytes(h, meta, 2);
        h = fnv_bytes(h, &nlen, 4);
        h = fnv_bytes(h, names[i], nlen);
    }
    return h;
}

static void wr_u32(uint8_t *p, uint32_t v) { memcpy(p, &v, 4); }
static void wr_u64(uint8_t *p, uint64_t v) { memcpy(p, &v, 8); }
static void wr_f64(uint8_t *p, double v) { memcpy(p, &v, 8); }
static uint32_t rd_u32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static double rd_f64(const uint8_t *p) { double v; memcpy(&v, p, 8); return v; }

typedef struct {
    buf_t rec;
    uint32_t rec_count;
    exact_view view;
    bool has_view;
    void *wasm_buf;
} app_t;

static void *app_open(const exact_host *host) {
    (void)host;
    return calloc(1, sizeof(app_t));
}

static int32_t app_turn(void *open, const exact_batch *events, exact_batch *work) {
    app_t *app = (app_t *)open;
    app->rec.len = 0;
    app->rec_count = 0;
    app->has_view = false;
    put_list(&app->rec, 0);

    in_t in = {events->records.data, events->records.data + events->records.length, false};
    uint32_t n = take_count(&in, EXACT_LIST);
    for (uint32_t i = 0; i < n; i++) {
        uint32_t fields = take_count(&in, EXACT_LIST);
        if (fields == 0 || in.bad) return 2;
        int kind = (int)take_num(&in);
        if (kind == EXACT_OPENED) {
            uint8_t tag = 0, b = 0;
            take(&in, &tag, 1);
            take(&in, &b, 1);
        } else if (kind == EXACT_DROPPED) {
            (void)take_num(&in);
        } else if (kind == EXACT_CALL) {
            double call = take_num(&in);
            exact_bytes source = take_text(&in);
            uint32_t argc = take_count(&in, EXACT_LIST);
            double num0 = 0;
            if (argc >= 1) num0 = take_num(&in);
            uint32_t tcount = take_count(&in, EXACT_LIST);
            exact_view view = {0, {NULL, 0}};
            if (tcount == 1) {
                size_t place = (size_t)take_num(&in);
                if (place >= events->view_count) return 2;
                view = events->views[place];
            }
            if (in.bad) return 2;

            if (eq_str(source, "makeLarge")) {
                size_t count = (size_t)num0;
                size_t rows_off = 64u + count * 24u;
                size_t pool_off = rows_off + count * 16u;
                size_t pool_len = count * (size_t)ONE_MIB;
                size_t total = (pool_off + pool_len + 7u) & ~(size_t)7u;
                uint8_t *buf = (uint8_t *)malloc(total);
                if (!buf) return 1;
                memset(buf, 0, pool_off);
                wr_u32(buf + 0, 0x4c534249u);
                wr_u32(buf + 4, 1u);
                wr_u64(buf + 8, chunk_schema_id());
                wr_u64(buf + 16, 1u);
                wr_u32(buf + 24, (uint32_t)count);
                wr_u32(buf + 28, 16u);
                wr_u32(buf + 32, 1u); /* FLAG_ASCII_ONLY */
                wr_u32(buf + 36, 64u);
                wr_u32(buf + 40, (uint32_t)rows_off);
                wr_u32(buf + 44, (uint32_t)pool_off);
                wr_u32(buf + 48, (uint32_t)pool_len);
                wr_u32(buf + 52, 0u);
                wr_u64(buf + 56, (uint64_t)total);

                for (size_t r = 0; r < count; r++) {
                    wr_u64(buf + 64u + r * 24u + 8u, 1u);
                    uint8_t *row = buf + rows_off + r * 16u;
                    uint32_t off = (uint32_t)(r * (size_t)ONE_MIB);
                    wr_f64(row + 0, (double)r);
                    wr_u32(row + 8, off);
                    wr_u32(row + 12, ONE_MIB);
                    memset(buf + pool_off + off, (int)('A' + (r % 26u)), ONE_MIB);
                }
                if (total > pool_off + pool_len) {
                    memset(buf + pool_off + pool_len, 0, total - (pool_off + pool_len));
                }
#ifdef __wasm__
                free(app->wasm_buf);
                app->wasm_buf = buf;
                app->view.handle = 0;
#else
                app->view.handle = (uint64_t)(uintptr_t)buf;
#endif
                app->view.bytes = (exact_bytes){buf, total};
                app->has_view = true;
                app->rec_count++;
                put_list(&app->rec, 3);
                put_num(&app->rec, EXACT_ANSWER_VIEW);
                put_num(&app->rec, call);
                put_num(&app->rec, 0.0);
            } else if (eq_str(source, "measureLarge")) {
#ifdef __wasm__
                size_t blen = view.bytes.length;
                uint8_t *raw = (uint8_t *)malloc(blen ? blen : 1);
                if (!raw || !exact_view_read(&view, 0, blen, raw)) {
                    free(raw);
                    return 2;
                }
                const uint8_t *bytes = raw;
#else
                const uint8_t *bytes = view.bytes.data;
#endif
                uint32_t rows = rd_u32(bytes + 24);
                uint32_t stride = rd_u32(bytes + 28);
                uint32_t rows_off = rd_u32(bytes + 40);
                uint32_t pool_off = rd_u32(bytes + 44);
                uint64_t id_sum = 0;
                uint64_t total_bytes = 0;
                bool ok = true;
                for (uint32_t r = 0; r < rows; r++) {
                    const uint8_t *row = bytes + rows_off + (size_t)r * stride;
                    id_sum += (uint64_t)rd_f64(row + 0);
                    uint32_t s_off = rd_u32(row + 8);
                    uint32_t s_len = rd_u32(row + 12);
                    total_bytes += s_len;
                    uint8_t want = (uint8_t)('A' + (r % 26u));
                    const uint8_t *s = bytes + pool_off + s_off;
                    if (s_len == 0 || s[0] != want || s[s_len - 1] != want) ok = false;
                }
#ifdef __wasm__
                free(raw);
#endif
                app->rec_count++;
                put_list(&app->rec, 3);
                put_num(&app->rec, EXACT_ANSWER);
                put_num(&app->rec, call);
                if (!ok) {
                    put_text(&app->rec, "bad", 3);
                } else {
                    char msg[96];
                    size_t m = fmt_u64(msg, id_sum);
                    msg[m++] = ':';
                    m += fmt_u64(msg + m, total_bytes);
                    memcpy(msg + m, ":ok", 3);
                    m += 3;
                    put_text(&app->rec, msg, m);
                }
            }
        }
    }

    memcpy(app->rec.data + 1, &app->rec_count, 4);
    work->records = (exact_bytes){app->rec.data, app->rec.len};
    work->views = app->has_view ? &app->view : NULL;
    work->view_count = app->has_view ? 1 : 0;
    return 0;
}

static void app_release(void *open) {
    app_t *app = (app_t *)open;
    free(app->wasm_buf);
    app->wasm_buf = NULL;
}

static void app_close(void *open) {
    app_t *app = (app_t *)open;
    app_release(app);
    free(app->rec.data);
    free(app);
}

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "makeLarge", "measureLarge");
