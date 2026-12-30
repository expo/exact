#include "exact_app.h"

typedef struct {
    uint8_t buf[256];
    size_t len;
} c_app_t;

static void *app_open(const exact_host *host) {
    (void)host;
    return calloc(1, sizeof(c_app_t));
}

static int32_t app_turn(void *open, const exact_batch *events, exact_batch *work) {
    c_app_t *app = (c_app_t *)open;
    const uint8_t *at = events->records.data;
    const uint8_t *end = at + events->records.length;
    app->len = 0;
    work->views = NULL;
    work->view_count = 0;
    if (events->records.length < 5 || at[0] != EXACT_LIST) return 1;
    uint32_t count = 0;
    memcpy(&count, at + 1, 4);
    at += 5;

    uint32_t out_count = 0;
    app->buf[0] = EXACT_LIST;
    app->len = 5;

    for (uint32_t i = 0; i < count; i++) {
        if ((size_t)(end - at) < 5 || at[0] != EXACT_LIST) return 1;
        uint32_t fields = 0;
        memcpy(&fields, at + 1, 4);
        at += 5;
        if (fields == 0 || (size_t)(end - at) < 9 || at[0] != EXACT_NUMBER) return 1;
        double kind = 0;
        memcpy(&kind, at + 1, 8);
        at += 9;
        if ((int)kind == EXACT_OPENED) {
            if ((size_t)(end - at) < 2 || at[0] != EXACT_BOOL) return 1;
            at += 2;
        } else if ((int)kind == EXACT_CALL) {
            if ((size_t)(end - at) < 9 || at[0] != EXACT_NUMBER) return 1;
            double call_id = 0;
            memcpy(&call_id, at + 1, 8);
            at += 9;
            /* Skip source text, args list, and tables list. */
            if ((size_t)(end - at) < 5 || at[0] != EXACT_TEXT) return 1;
            uint32_t slen = 0;
            memcpy(&slen, at + 1, 4);
            at += 5 + slen;
            if ((size_t)(end - at) < 5 || at[0] != EXACT_LIST) return 1;
            at += 5;
            if ((size_t)(end - at) < 5 || at[0] != EXACT_LIST) return 1;
            at += 5;

            /* Emit [EXACT_ANSWER, call_id, "hello from app.c"] */
            static const char msg[] = "hello from app.c";
            uint32_t mlen = (uint32_t)(sizeof(msg) - 1);
            uint32_t rec_fields = 3;
            double ans_kind = (double)EXACT_ANSWER;
            app->buf[app->len++] = EXACT_LIST;
            memcpy(app->buf + app->len, &rec_fields, 4);
            app->len += 4;
            app->buf[app->len++] = EXACT_NUMBER;
            memcpy(app->buf + app->len, &ans_kind, 8);
            app->len += 8;
            app->buf[app->len++] = EXACT_NUMBER;
            memcpy(app->buf + app->len, &call_id, 8);
            app->len += 8;
            app->buf[app->len++] = EXACT_TEXT;
            memcpy(app->buf + app->len, &mlen, 4);
            app->len += 4;
            memcpy(app->buf + app->len, msg, mlen);
            app->len += mlen;
            out_count++;
        } else {
            return 1;
        }
    }
    memcpy(app->buf + 1, &out_count, 4);
    work->records.data = app->buf;
    work->records.length = app->len;
    return 0;
}

static void app_release(void *app) { (void)app; }
static void app_close(void *app) { free(app); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "hello");
