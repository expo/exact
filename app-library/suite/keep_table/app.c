#ifndef __wasm__
#include <stdlib.h>
static void keep_drop_view(uint64_t handle) {
    free((void *)(uintptr_t)handle);
}
#define EXACT_DROP_VIEW keep_drop_view
#endif

#include "exact_app.h"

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
static void put_cstr(buf_t *b, const char *s) { put_text(b, s, strlen(s)); }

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

static bool take_bool(in_t *in) {
    uint8_t t = 0, v = 0;
    take(in, &t, 1);
    in->bad |= (t != EXACT_BOOL);
    take(in, &v, 1);
    return v != 0;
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

static uint64_t item_schema_id(void) {
    uint64_t h = 0xcbf29ce484222325ULL;
    uint32_t count = 3;
    h = fnv_bytes(h, &count, 4);
    const char *names[3] = {"id", "active", "label"};
    const uint8_t kinds[3] = {1, 4, 5}; /* F64, Bool, Str */
    for (int i = 0; i < 3; i++) {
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
    exact_view *views;
    size_t view_count, view_cap;
    void **turn_bufs;
    size_t turn_buf_count, turn_buf_cap;
    bool has_kept;
    exact_view kept_view;
    bool pending_keep;
    double pending_keep_call;
    exact_view pending_keep_view;
} app_t;

static size_t push_view(app_t *app, uint64_t handle, const uint8_t *data, size_t len) {
    if (app->view_count == app->view_cap) {
        size_t next = app->view_cap ? app->view_cap * 2 : 4;
        app->views = (exact_view *)realloc(app->views, next * sizeof *app->views);
        if (!app->views) abort();
        app->view_cap = next;
    }
    size_t idx = app->view_count++;
    app->views[idx].handle = handle;
    app->views[idx].bytes = (exact_bytes){data, len};
    return idx;
}

#ifdef __wasm__
static void track_turn_buf(app_t *app, void *p) {
    if (!p) return;
    if (app->turn_buf_count == app->turn_buf_cap) {
        size_t next = app->turn_buf_cap ? app->turn_buf_cap * 2 : 4;
        app->turn_bufs = (void **)realloc(app->turn_bufs, next * sizeof *app->turn_bufs);
        if (!app->turn_bufs) abort();
        app->turn_buf_cap = next;
    }
    app->turn_bufs[app->turn_buf_count++] = p;
}
#endif

static void emit_answer_text(app_t *app, double call, const char *s, size_t len) {
    app->rec_count++;
    put_list(&app->rec, 3);
    put_num(&app->rec, EXACT_ANSWER);
    put_num(&app->rec, call);
    put_text(&app->rec, s, len);
}

static uint8_t *build_items_ibsl(size_t count, exact_bytes tag, size_t *out_len) {
    size_t pool_len = 0;
    char num[24];
    for (size_t i = 0; i < count; i++) {
        pool_len += tag.length + 1 + fmt_u64(num, (uint64_t)i);
    }
    size_t rows_off = 64u + count * 24u;
    size_t pool_off = rows_off + count * 24u;
    size_t total = (pool_off + pool_len + 7u) & ~(size_t)7u;
    uint8_t *buf = (uint8_t *)calloc(1, total ? total : 64u);
    if (!buf) abort();

    wr_u32(buf + 0, 0x4c534249u);
    wr_u32(buf + 4, 1u);
    wr_u64(buf + 8, item_schema_id());
    wr_u64(buf + 16, 1u);
    wr_u32(buf + 24, (uint32_t)count);
    wr_u32(buf + 28, 24u);
    wr_u32(buf + 32, 1u); /* FLAG_ASCII_ONLY */
    wr_u32(buf + 36, 64u);
    wr_u32(buf + 40, (uint32_t)rows_off);
    wr_u32(buf + 44, (uint32_t)pool_off);
    wr_u32(buf + 48, (uint32_t)pool_len);
    wr_u32(buf + 52, 0u);
    wr_u64(buf + 56, (uint64_t)total);

    size_t pool_at = 0;
    for (size_t i = 0; i < count; i++) {
        wr_u64(buf + 64u + i * 24u + 8u, 1u);
        uint8_t *row = buf + rows_off + i * 24u;
        wr_f64(row + 0, (double)i);
        wr_u32(row + 8, (i % 2u == 0u) ? 1u : 0u);
        size_t nlen = fmt_u64(num, (uint64_t)i);
        size_t slen = tag.length + 1 + nlen;
        wr_u32(row + 12, (uint32_t)pool_at);
        wr_u32(row + 16, (uint32_t)slen);
        if (tag.length) memcpy(buf + pool_off + pool_at, tag.data, tag.length);
        buf[pool_off + pool_at + tag.length] = '-';
        memcpy(buf + pool_off + pool_at + tag.length + 1, num, nlen);
        pool_at += slen;
    }
    *out_len = total;
    return buf;
}

static void *app_open(const exact_host *host) {
    (void)host;
    return calloc(1, sizeof(app_t));
}

static int32_t app_turn(void *open, const exact_batch *events, exact_batch *work) {
    app_t *app = (app_t *)open;
    app->rec.len = 0;
    app->rec_count = 0;
    app->view_count = 0;
    put_list(&app->rec, 0);

    in_t in = {events->records.data, events->records.data + events->records.length, false};
    uint32_t n = take_count(&in, EXACT_LIST);
    for (uint32_t i = 0; i < n; i++) {
        uint32_t fields = take_count(&in, EXACT_LIST);
        if (fields == 0 || in.bad) return 2;
        int kind = (int)take_num(&in);
        if (kind == EXACT_OPENED) {
            (void)take_bool(&in);
        } else if (kind == EXACT_DROPPED) {
            double call = take_num(&in);
            if (app->pending_keep && app->pending_keep_call == call) {
                app->pending_keep = false;
            }
        } else if (kind == EXACT_KEPT) {
            uint64_t handle = (uint64_t)take_num(&in);
            bool ok = take_bool(&in);
            if (app->pending_keep && app->pending_keep_view.handle == handle) {
                app->pending_keep = false;
                if (ok) {
                    if (app->has_kept) {
                        app->rec_count++;
                        put_list(&app->rec, 2);
                        put_num(&app->rec, EXACT_RELEASE);
                        put_num(&app->rec, (double)app->kept_view.handle);
                    }
                    app->has_kept = true;
                    app->kept_view = app->pending_keep_view;
                    uint8_t hdr[64];
                    uint32_t rows = 0;
                    if (exact_view_read(&app->kept_view, 0, 64, hdr)) rows = rd_u32(hdr + 24);
                    char msg[64];
                    memcpy(msg, "kept:", 5);
                    size_t mlen = 5 + fmt_u64(msg + 5, rows);
                    emit_answer_text(app, app->pending_keep_call, msg, mlen);
                } else {
                    app->rec_count++;
                    put_list(&app->rec, 4);
                    put_num(&app->rec, EXACT_FAIL);
                    put_num(&app->rec, app->pending_keep_call);
                    put_cstr(&app->rec, "E_MEMORY");
                    put_cstr(&app->rec, "cannot keep table");
                }
            }
        } else if (kind == EXACT_CALL) {
            double call = take_num(&in);
            exact_bytes source = take_text(&in);
            uint32_t argc = take_count(&in, EXACT_LIST);
            double num0 = 0;
            exact_bytes str1 = {NULL, 0};
            if (argc >= 1) num0 = take_num(&in);
            if (argc >= 2) str1 = take_text(&in);
            uint32_t tcount = take_count(&in, EXACT_LIST);
            exact_view view = {0, {NULL, 0}};
            if (tcount == 1) {
                size_t place = (size_t)take_num(&in);
                if (place >= events->view_count) return 2;
                view = events->views[place];
            }
            if (in.bad) return 2;

            if (eq_str(source, "makeItems")) {
                size_t len = 0;
                uint8_t *buf = build_items_ibsl((size_t)num0, str1, &len);
#ifdef __wasm__
                track_turn_buf(app, buf);
                size_t place = push_view(app, 0, buf, len);
#else
                size_t place = push_view(app, (uint64_t)(uintptr_t)buf, buf, len);
#endif
                app->rec_count++;
                put_list(&app->rec, 3);
                put_num(&app->rec, EXACT_ANSWER_VIEW);
                put_num(&app->rec, call);
                put_num(&app->rec, (double)place);
            } else if (eq_str(source, "rememberItems")) {
                app->pending_keep = true;
                app->pending_keep_call = call;
                app->pending_keep_view = view;
                app->rec_count++;
                put_list(&app->rec, 2);
                put_num(&app->rec, EXACT_KEEP);
                put_num(&app->rec, (double)view.handle);
            } else if (eq_str(source, "readKept")) {
                if (!app->has_kept) {
                    emit_answer_text(app, call, "empty", 5);
                } else {
                    size_t blen = app->kept_view.bytes.length;
                    uint8_t *raw = (uint8_t *)malloc(blen ? blen : 1);
                    if (!raw || !exact_view_read(&app->kept_view, 0, blen, raw)) {
                        free(raw);
                        return 2;
                    }
                    uint32_t rows = rd_u32(raw + 24);
                    uint32_t stride = rd_u32(raw + 28);
                    uint32_t rows_off = rd_u32(raw + 40);
                    uint32_t pool_off = rd_u32(raw + 44);
                    if (rows == 0) {
                        free(raw);
                        emit_answer_text(app, call, "empty", 5);
                    } else {
                        double sum = 0;
                        for (uint32_t r = 0; r < rows; r++) {
                            sum += rd_f64(raw + rows_off + (size_t)r * stride);
                        }
                        const uint8_t *r0 = raw + rows_off;
                        const uint8_t *rl = raw + rows_off + (size_t)(rows - 1) * stride;
                        uint32_t f_off = rd_u32(r0 + 12), f_len = rd_u32(r0 + 16);
                        uint32_t l_off = rd_u32(rl + 12), l_len = rd_u32(rl + 16);
                        buf_t out = {NULL, 0, 0};
                        char nb[24];
                        put(&out, nb, fmt_u64(nb, rows));
                        put(&out, ":", 1);
                        put(&out, nb, fmt_u64(nb, (uint64_t)sum));
                        put(&out, ":", 1);
                        put(&out, raw + pool_off + f_off, f_len);
                        put(&out, ":", 1);
                        put(&out, raw + pool_off + l_off, l_len);
                        emit_answer_text(app, call, (const char *)out.data, out.len);
                        free(out.data);
                        free(raw);
                    }
                }
            }
        }
    }

    memcpy(app->rec.data + 1, &app->rec_count, 4);
    work->records = (exact_bytes){app->rec.data, app->rec.len};
    work->views = app->view_count ? app->views : NULL;
    work->view_count = app->view_count;
    return 0;
}

static void app_release(void *open) {
    app_t *app = (app_t *)open;
    for (size_t i = 0; i < app->turn_buf_count; i++) free(app->turn_bufs[i]);
    app->turn_buf_count = 0;
}

static void app_close(void *open) {
    app_t *app = (app_t *)open;
    app_release(app);
    free(app->turn_bufs);
    free(app->views);
    free(app->rec.data);
    free(app);
}

EXACT_EXPORT(app_open, app_turn, app_release, app_close,
             "makeItems", "rememberItems", "readKept");
