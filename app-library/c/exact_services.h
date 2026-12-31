/* C11 host services helpers (timers, clock, app life, secrets, files, background) built on
 * `exact_app.h` (LLP 1279 step 5). Included by `exact_app.h` after core runtime declarations;
 * compiles natively and on freestanding wasm32 in C11 and C++20. */
#ifndef EXACT_SERVICES_H
#define EXACT_SERVICES_H

typedef struct {
    bool valid;
    double wall_secs;
    double wall_nanos;
    double mono_secs;
    double mono_nanos;
    uint32_t entropy[8];
} exact_clock_sample;

typedef struct {
    bool ok;
    bool has_data;
    exact_bytes data;
    exact_bytes meta; /* encoded plan value bytes valid for the turn */
    exact_str code;
    exact_str message;
    uint64_t task_id; /* populated for EXACT_LIFE_TASK_RESULT */
    bool has_remaining_ms;
    double remaining_ms;
} exact_svc_reply;

typedef void (*exact_timer_cb)(exact_call *call, uint64_t timer_id, void *userdata);
typedef void (*exact_life_cb)(exact_runtime *rt, int kind, uint64_t task_id, void *userdata);
typedef void (*exact_svc_cb)(exact_call *call, const exact_svc_reply *reply, void *userdata);

typedef struct exact_svc_timer_ {
    uint64_t call_id;
    uint64_t timer_id;
    exact_timer_cb on_fire;
    exact_drop_cb on_drop;
    void *userdata;
    struct exact_svc_timer_ *next;
} exact_svc_timer_;

typedef struct exact_svc_op_ {
    uint8_t event_kind;
    uint64_t call_id;
    uint64_t req_id;
    exact_svc_cb on_reply;
    exact_drop_cb on_drop;
    void *userdata;
    struct exact_svc_op_ *next;
} exact_svc_op_;

struct exact_svc_state_ {
    exact_clock_sample clock;
    int life_state;
    exact_life_cb life_cb;
    void *life_ud;
    uint64_t next_timer;
    exact_svc_timer_ *timers;
    exact_svc_op_ *ops;
};

static inline struct exact_svc_state_ *exact_svc_ensure_(exact_runtime *rt) {
    if (!rt->svc) {
        rt->svc = (struct exact_svc_state_ *)calloc(1, sizeof(struct exact_svc_state_));
        if (!rt->svc) abort();
        rt->svc->life_state = EXACT_LIFE_FOREGROUND;
    }
    return rt->svc;
}

static inline void exact_svc_emit_timer_clear_(exact_runtime *rt, uint64_t timer_id) {
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = EXACT_SESSION;
    item->kind = EXACT_TIMER_CLEAR;
    exact_val_w_list(&item->record, 2u);
    exact_val_w_f64(&item->record, (double)EXACT_TIMER_CLEAR);
    exact_val_w_f64(&item->record, (double)timer_id);
    exact_work_push_(rt, item);
}

static inline exact_clock_sample exact_clock(exact_runtime *rt) {
    if (!rt->svc) {
        exact_clock_sample empty;
        memset(&empty, 0, sizeof(empty));
        return empty;
    }
    return rt->svc->clock;
}

static inline int exact_life_state(exact_runtime *rt) {
    return rt->svc ? rt->svc->life_state : EXACT_LIFE_FOREGROUND;
}

static inline void exact_life_on_event(exact_runtime *rt, exact_life_cb cb, void *userdata) {
    struct exact_svc_state_ *svc = exact_svc_ensure_(rt);
    svc->life_cb = cb;
    svc->life_ud = userdata;
}

static inline uint64_t exact_timer_set(
    exact_call *call, uint64_t delay_ms,
    exact_timer_cb on_fire, exact_drop_cb on_drop, void *userdata
) {
    exact_runtime *rt = call->rt;
    struct exact_svc_state_ *svc = exact_svc_ensure_(rt);
    uint64_t tid = ++svc->next_timer;
    exact_svc_timer_ *t = (exact_svc_timer_ *)calloc(1, sizeof(exact_svc_timer_));
    if (!t) abort();
    t->call_id = call->id;
    t->timer_id = tid;
    t->on_fire = on_fire;
    t->on_drop = on_drop;
    t->userdata = userdata;
    t->next = svc->timers;
    svc->timers = t;

    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->kind = EXACT_TIMER_SET;
    exact_val_w_list(&item->record, 5u);
    exact_val_w_f64(&item->record, (double)EXACT_TIMER_SET);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_val_w_f64(&item->record, (double)tid);
    exact_val_w_f64(&item->record, (double)(delay_ms / 1000u));
    exact_val_w_f64(&item->record, (double)((delay_ms % 1000u) * 1000000u));
    exact_work_push_(rt, item);
    return tid;
}

static inline void exact_timer_clear(exact_runtime *rt, uint64_t timer_id) {
    if (rt->svc) {
        for (exact_svc_timer_ **p = &rt->svc->timers; *p; p = &(*p)->next) {
            if ((*p)->timer_id == timer_id) {
                exact_svc_timer_ *hit = *p;
                *p = hit->next;
                if (hit->on_drop) hit->on_drop(hit->userdata);
                free(hit);
                break;
            }
        }
    }
    exact_svc_emit_timer_clear_(rt, timer_id);
}

static inline exact_svc_op_ *exact_svc_push_op_(
    exact_runtime *rt, uint8_t event_kind, uint64_t call_id, uint64_t req_id,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    struct exact_svc_state_ *svc = exact_svc_ensure_(rt);
    exact_svc_op_ *op = (exact_svc_op_ *)calloc(1, sizeof(exact_svc_op_));
    if (!op) abort();
    op->event_kind = event_kind;
    op->call_id = call_id;
    op->req_id = req_id;
    op->on_reply = on_reply;
    op->on_drop = on_drop;
    op->userdata = userdata;
    op->next = svc->ops;
    svc->ops = op;
    return op;
}

static inline void exact_life_begin_task(
    exact_call *call, const char *name,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    exact_runtime *rt = call->rt;
    uint64_t req_id = ++rt->next_req;
    exact_svc_push_op_(rt, EXACT_LIFE_TASK_RESULT, call->id, req_id, on_reply, on_drop, userdata);
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->req_id = req_id;
    item->kind = EXACT_LIFE_BEGIN_TASK;
    exact_val_w_list(&item->record, 4u);
    exact_val_w_f64(&item->record, (double)EXACT_LIFE_BEGIN_TASK);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_val_w_f64(&item->record, (double)req_id);
    exact_val_w_cstr(&item->record, name ? name : "");
    exact_work_push_(rt, item);
}

static inline void exact_life_end_task(exact_runtime *rt, uint64_t task_id) {
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = EXACT_SESSION;
    item->kind = EXACT_LIFE_END_TASK;
    exact_val_w_list(&item->record, 2u);
    exact_val_w_f64(&item->record, (double)EXACT_LIFE_END_TASK);
    exact_val_w_f64(&item->record, (double)task_id);
    exact_work_push_(rt, item);
}

static inline void exact_svc_send_view_op_(
    exact_call *call, uint8_t work_kind, uint8_t event_kind, int action, const char *arg,
    const uint8_t *data, size_t data_len, const uint8_t *tail, size_t tail_len,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    exact_runtime *rt = call->rt;
    uint64_t req_id = ++rt->next_req;
    exact_svc_push_op_(rt, event_kind, call->id, req_id, on_reply, on_drop, userdata);
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->req_id = req_id;
    item->kind = work_kind;
    exact_val_w_list(&item->record, 7u);
    exact_val_w_f64(&item->record, (double)work_kind);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_val_w_f64(&item->record, (double)req_id);
    exact_val_w_f64(&item->record, (double)action);
    exact_val_w_cstr(&item->record, arg ? arg : "");
    if (data != NULL) {
        item->has_body = true;
        item->body_len = data_len;
        if (data_len > 0) {
            item->body = (uint8_t *)malloc(data_len);
            if (!item->body) abort();
            memcpy(item->body, data, data_len);
        }
    }
    if (tail && tail_len > 0) {
        item->tail = (uint8_t *)malloc(tail_len);
        if (!item->tail) abort();
        memcpy(item->tail, tail, tail_len);
        item->tail_len = tail_len;
    }
    exact_work_push_(rt, item);
}

static inline void exact_secret_send(
    exact_call *call, int action, const char *key,
    const uint8_t *data, size_t data_len,
    const uint8_t *opts_encoded, size_t opts_len,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    static const uint8_t empty_list[5] = { EXACT_LIST, 0, 0, 0, 0 };
    const uint8_t *tail = (opts_encoded && opts_len > 0) ? opts_encoded : empty_list;
    size_t tail_len = (opts_encoded && opts_len > 0) ? opts_len : sizeof(empty_list);
    exact_svc_send_view_op_(
        call, EXACT_SECRET, EXACT_SECRET_RESULT, action, key, data, data_len,
        tail, tail_len, on_reply, on_drop, userdata);
}

static inline void exact_file_send(
    exact_call *call, int action, const char *arg,
    const uint8_t *data, size_t data_len,
    const uint8_t *extra_encoded, size_t extra_len,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    static const uint8_t unit_val[1] = { EXACT_UNIT };
    const uint8_t *tail = (extra_encoded && extra_len > 0) ? extra_encoded : unit_val;
    size_t tail_len = (extra_encoded && extra_len > 0) ? extra_len : sizeof(unit_val);
    exact_svc_send_view_op_(
        call, EXACT_FILE, EXACT_FILE_RESULT, action, arg, data, data_len,
        tail, tail_len, on_reply, on_drop, userdata);
}

static inline void exact_bg_send(
    exact_call *call, int action, const char *task_id,
    const uint8_t *extra_encoded, size_t extra_len,
    exact_svc_cb on_reply, exact_drop_cb on_drop, void *userdata
) {
    exact_runtime *rt = call->rt;
    uint64_t req_id = ++rt->next_req;
    exact_svc_push_op_(rt, EXACT_BG_RESULT, call->id, req_id, on_reply, on_drop, userdata);
    exact_work_item_ *item = (exact_work_item_ *)calloc(1, sizeof(exact_work_item_));
    if (!item) abort();
    item->call_id = call->id;
    item->req_id = req_id;
    item->kind = EXACT_BG;
    exact_val_w_list(&item->record, 6u);
    exact_val_w_f64(&item->record, (double)EXACT_BG);
    exact_val_w_f64(&item->record, (double)call->id);
    exact_val_w_f64(&item->record, (double)req_id);
    exact_val_w_f64(&item->record, (double)action);
    exact_val_w_cstr(&item->record, task_id ? task_id : "");
    if (extra_encoded && extra_len > 0) {
        exact_buf_append(&item->record, extra_encoded, extra_len);
    } else {
        exact_val_w_unit(&item->record);
    }
    exact_work_push_(rt, item);
}

static inline exact_svc_op_ *exact_svc_take_op_(exact_runtime *rt, uint8_t ev_kind, uint64_t req_id) {
    if (!rt->svc) return NULL;
    for (exact_svc_op_ **p = &rt->svc->ops; *p; p = &(*p)->next) {
        if ((*p)->event_kind == ev_kind && (*p)->req_id == req_id) {
            exact_svc_op_ *hit = *p;
            *p = hit->next;
            return hit;
        }
    }
    return NULL;
}

static inline void exact_svc_drop_call_(exact_runtime *rt, uint64_t call_id) {
    if (!rt->svc) return;
    for (exact_svc_timer_ **p = &rt->svc->timers; *p; ) {
        if ((*p)->call_id == call_id) {
            exact_svc_timer_ *d = *p;
            *p = d->next;
            exact_svc_emit_timer_clear_(rt, d->timer_id);
            if (d->on_drop) d->on_drop(d->userdata);
            free(d);
        } else {
            p = &(*p)->next;
        }
    }
    for (exact_svc_op_ **p = &rt->svc->ops; *p; ) {
        if ((*p)->call_id == call_id) {
            exact_svc_op_ *d = *p;
            *p = d->next;
            if (d->on_drop) d->on_drop(d->userdata);
            free(d);
        } else {
            p = &(*p)->next;
        }
    }
}

static inline void exact_svc_close_(exact_runtime *rt) {
    if (!rt->svc) return;
    while (rt->svc->timers) {
        exact_svc_timer_ *t = rt->svc->timers;
        rt->svc->timers = t->next;
        if (t->on_drop) t->on_drop(t->userdata);
        free(t);
    }
    while (rt->svc->ops) {
        exact_svc_op_ *op = rt->svc->ops;
        rt->svc->ops = op->next;
        if (op->on_drop) op->on_drop(op->userdata);
        free(op);
    }
    free(rt->svc);
    rt->svc = NULL;
}

static inline int exact_svc_handle_event_(
    exact_runtime *rt, const exact_batch *events, int kind, uint32_t fields, exact_val_r *r
) {
    if (kind == EXACT_CLOCK && fields == 6u) {
        double ws = 0.0, wn = 0.0, ms = 0.0, mn = 0.0;
        uint32_t wc = 0;
        if (!exact_val_r_f64(r, &ws) || !exact_val_r_f64(r, &wn)
            || !exact_val_r_f64(r, &ms) || !exact_val_r_f64(r, &mn)
            || !exact_val_r_list(r, &wc)) return -1;
        struct exact_svc_state_ *svc = exact_svc_ensure_(rt);
        svc->clock.wall_secs = ws;
        svc->clock.wall_nanos = wn;
        svc->clock.mono_secs = ms;
        svc->clock.mono_nanos = mn;
        for (uint32_t k = 0; k < wc; k++) {
            double w = 0.0;
            if (!exact_val_r_f64(r, &w)) return -1;
            if (k < 8u) svc->clock.entropy[k] = (uint32_t)w;
        }
        svc->clock.valid = true;
        return 1;
    }
    if (kind == EXACT_TIMER_FIRED && fields == 2u) {
        double tf = 0.0;
        if (!exact_val_r_f64(r, &tf)) return -1;
        uint64_t tid = (uint64_t)tf;
        exact_svc_timer_ *hit = NULL;
        if (rt->svc) {
            for (exact_svc_timer_ **p = &rt->svc->timers; *p; p = &(*p)->next) {
                if ((*p)->timer_id == tid) { hit = *p; *p = hit->next; break; }
            }
        }
        if (hit) {
            exact_call *c = hit->call_id == EXACT_SESSION ? NULL : exact_call_find_(rt, hit->call_id);
            if (hit->call_id == EXACT_SESSION || c != NULL) {
                if (hit->on_fire) hit->on_fire(c, tid, hit->userdata);
            } else if (hit->on_drop) {
                hit->on_drop(hit->userdata);
            }
            free(hit);
            return 1;
        }
        return 2;
    }
    if (kind == EXACT_LIFE && fields == 3u) {
        double lkf = 0.0, tidf = 0.0;
        if (!exact_val_r_f64(r, &lkf) || !exact_val_r_f64(r, &tidf)) return -1;
        int lk = (int)lkf;
        struct exact_svc_state_ *svc = exact_svc_ensure_(rt);
        if (lk == EXACT_LIFE_FOREGROUND || lk == EXACT_LIFE_BACKGROUND) svc->life_state = lk;
        if (svc->life_cb) svc->life_cb(rt, lk, (uint64_t)tidf, svc->life_ud);
        return 1;
    }
    if (kind == EXACT_LIFE_TASK_RESULT && fields == 7u) {
        double reqf = 0.0, tidf = 0.0;
        bool ok = false, has_rem = false;
        double rem = 0.0;
        exact_str code = { NULL, 0 }, msg = { NULL, 0 };
        if (!exact_val_r_f64(r, &reqf) || !exact_val_r_bool(r, &ok) || !exact_val_r_f64(r, &tidf)) return -1;
        if (r->pos < r->len && r->data[r->pos] == EXACT_SOME) {
            r->pos++; has_rem = true;
            if (!exact_val_r_f64(r, &rem)) return -1;
        } else if (r->pos < r->len && r->data[r->pos] == EXACT_NONE) {
            r->pos++;
        } else return -1;
        if (!exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return -1;
        exact_svc_op_ *hit = exact_svc_take_op_(rt, EXACT_LIFE_TASK_RESULT, (uint64_t)reqf);
        if (hit) {
            exact_call *c = hit->call_id == EXACT_SESSION ? NULL : exact_call_find_(rt, hit->call_id);
            if (hit->call_id == EXACT_SESSION || c != NULL) {
                exact_svc_reply rep;
                memset(&rep, 0, sizeof(rep));
                rep.ok = ok; rep.task_id = (uint64_t)tidf;
                rep.has_remaining_ms = has_rem; rep.remaining_ms = rem;
                rep.code = code; rep.message = msg;
                if (hit->on_reply) hit->on_reply(c, &rep, hit->userdata);
            } else if (hit->on_drop) hit->on_drop(hit->userdata);
            free(hit);
            return 1;
        }
        return 2;
    }
    if ((kind == EXACT_SECRET_RESULT || kind == EXACT_FILE_RESULT) && fields == 7u) {
        double reqf = 0.0, placef = 0.0;
        bool ok = false, has_data = false;
        exact_str code = { NULL, 0 }, msg = { NULL, 0 };
        if (!exact_val_r_f64(r, &reqf) || !exact_val_r_bool(r, &ok)) return -1;
        if (r->pos < r->len && r->data[r->pos] == EXACT_SOME) {
            r->pos++; has_data = true;
            if (!exact_val_r_f64(r, &placef) || (size_t)placef >= events->view_count) return -1;
        } else if (r->pos < r->len && r->data[r->pos] == EXACT_NONE) {
            r->pos++;
        } else return -1;
        size_t meta_start = r->pos;
        if (!exact_val_r_skip(r)) return -1;
        size_t meta_end = r->pos;
        if (!exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return -1;
        exact_svc_op_ *hit = exact_svc_take_op_(rt, (uint8_t)kind, (uint64_t)reqf);
        if (hit) {
            exact_call *c = hit->call_id == EXACT_SESSION ? NULL : exact_call_find_(rt, hit->call_id);
            if (hit->call_id == EXACT_SESSION || c != NULL) {
                exact_svc_reply rep;
                memset(&rep, 0, sizeof(rep));
                rep.ok = ok; rep.has_data = has_data;
                rep.meta.data = r->data + meta_start;
                rep.meta.length = meta_end - meta_start;
                rep.code = code; rep.message = msg;
                if (has_data) {
                    const exact_view *v = &events->views[(size_t)placef];
                    rep.data.length = v->bytes.length;
                    if (v->bytes.length > 0) {
#ifdef __wasm__
                        uint8_t *copy = (uint8_t *)exact_arena_alloc(rt, v->bytes.length);
                        if (!exact_view_read(v, 0, v->bytes.length, copy)) { free(hit); return -1; }
                        rep.data.data = copy;
#else
                        rep.data.data = v->bytes.data;
#endif
                    }
                }
                if (hit->on_reply) hit->on_reply(c, &rep, hit->userdata);
            } else if (hit->on_drop) hit->on_drop(hit->userdata);
            free(hit);
            return 1;
        }
        return 2;
    }
    if (kind == EXACT_BG_RESULT && fields == 6u) {
        double reqf = 0.0;
        bool ok = false;
        exact_str code = { NULL, 0 }, msg = { NULL, 0 };
        if (!exact_val_r_f64(r, &reqf) || !exact_val_r_bool(r, &ok)) return -1;
        size_t val_start = r->pos;
        if (!exact_val_r_skip(r)) return -1;
        size_t val_end = r->pos;
        if (!exact_val_r_str(r, &code) || !exact_val_r_str(r, &msg)) return -1;
        exact_svc_op_ *hit = exact_svc_take_op_(rt, EXACT_BG_RESULT, (uint64_t)reqf);
        if (hit) {
            exact_call *c = hit->call_id == EXACT_SESSION ? NULL : exact_call_find_(rt, hit->call_id);
            if (hit->call_id == EXACT_SESSION || c != NULL) {
                exact_svc_reply rep;
                memset(&rep, 0, sizeof(rep));
                rep.ok = ok;
                rep.meta.data = r->data + val_start;
                rep.meta.length = val_end - val_start;
                rep.code = code; rep.message = msg;
                if (hit->on_reply) hit->on_reply(c, &rep, hit->userdata);
            } else if (hit->on_drop) hit->on_drop(hit->userdata);
            free(hit);
            return 1;
        }
        return 2;
    }
    return 0;
}

#endif /* EXACT_SERVICES_H */
