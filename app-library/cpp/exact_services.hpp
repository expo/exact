/* C++20 host services (timers, clock, random, app life, secrets, files, background, packages,
 * platform handles, streams, refresh) over the single C `exact_services.h` interface
 * (LLP 1279 step 5 / step 6d). Included automatically by `exact_app.hpp`. */
#ifndef EXACT_SERVICES_HPP
#define EXACT_SERVICES_HPP

namespace exact {

namespace detail {

inline exact_call *resolve_call(
    exact_runtime *rt, uint64_t call_id, exact_call *session_scratch
) noexcept {
    if (call_id != EXACT_SESSION) {
        if (exact_call *c = exact_call_find_(rt, call_id)) return c;
    }
    session_scratch->id = EXACT_SESSION;
    session_scratch->rt = rt;
    session_scratch->answered = false;
    session_scratch->drops = nullptr;
    session_scratch->next = nullptr;
    return session_scratch;
}

template <class T> struct Queue {
    std::vector<std::optional<T>> items;
    size_t head = 0;

    bool empty() const noexcept { return head >= items.size(); }
    void push(T v) { items.emplace_back(std::move(v)); }
    T pop() {
        T out = std::move(*items[head]);
        items[head].reset();
        head++;
        if (head == items.size()) {
            items.clear();
            head = 0;
        }
        return out;
    }
};

struct SvcReply {
    bool has_data = false;
    std::vector<uint8_t> data;
    std::vector<uint8_t> meta;
    uint64_t task_id = 0;
    std::optional<double> remaining_ms;
};

struct SvcSlot {
    int refs = 2;
    bool active = true;
    bool unwrap_error = true;
    PromiseBase *parent = nullptr;
    std::coroutine_handle<> caller{};
    std::optional<Result<SvcReply>> *outcome = nullptr;
    void release() noexcept { if (--refs == 0) delete this; }
};

inline void svc_on_reply_(exact_call *, const exact_svc_reply *r, void *ud) {
    auto *slot = static_cast<SvcSlot *>(ud);
    if (!slot->active) { slot->release(); return; }
    slot->active = false;
    PromiseBase *parent = slot->parent;
    auto caller = slot->caller;
    bool unwrap = slot->unwrap_error;
    auto *out = slot->outcome;
    slot->release();
    if (!r->ok) {
        Error err = Error::code(from_exact_str(r->code), from_exact_str(r->message));
        if (unwrap) {
            parent->error = std::move(err);
            auto next = parent->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        *out = Result<SvcReply>::err(std::move(err));
        caller.resume();
        return;
    }
    SvcReply rep;
    rep.has_data = r->has_data;
    if (r->has_data && r->data.length > 0 && r->data.data) {
        rep.data = std::vector<uint8_t>(r->data.data, r->data.data + r->data.length);
    }
    if (r->meta.length > 0 && r->meta.data) {
        rep.meta = std::vector<uint8_t>(r->meta.data, r->meta.data + r->meta.length);
    }
    rep.task_id = r->task_id;
    if (r->has_remaining_ms) rep.remaining_ms = r->remaining_ms;
    *out = Result<SvcReply>::ok(std::move(rep));
    caller.resume();
}

inline void svc_on_drop_(void *ud) {
    auto *slot = static_cast<SvcSlot *>(ud);
    slot->active = false;
    slot->release();
}

template <class StartFn> struct SvcAwaitable {
    StartFn start;
    bool unwrap_error = true;
    SvcSlot *slot = nullptr;
    std::optional<Result<SvcReply>> outcome;

    SvcAwaitable(StartFn s, bool unwrap = true) : start(std::move(s)), unwrap_error(unwrap) {}
    SvcAwaitable(const SvcAwaitable &) = delete;
    SvcAwaitable(SvcAwaitable &&o) noexcept
        : start(std::move(o.start)), unwrap_error(o.unwrap_error),
          slot(std::exchange(o.slot, nullptr)), outcome(std::move(o.outcome)) {
        if (slot) slot->outcome = &outcome;
    }
    ~SvcAwaitable() noexcept {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, PromiseBase *p) {
        slot = new SvcSlot{ 2, true, unwrap_error, p, h, &outcome };
        exact_call scratch{};
        exact_call *call = resolve_call(p->rt, p->call_id, &scratch);
        start(call, &svc_on_reply_, &svc_on_drop_, slot);
        return std::noop_coroutine();
    }
    SvcReply await_resume() {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
        return outcome->take_value();
    }
};

template <class StartFn> SvcAwaitable<StartFn> make_svc_await(StartFn fn) {
    return SvcAwaitable<StartFn>(std::move(fn), true);
}

inline exact_bytes as_exact_bytes(const std::vector<uint8_t> &v) noexcept {
    return exact_bytes{ v.empty() ? nullptr : v.data(), v.size() };
}

} /* namespace detail */

/* --- Clock, random, sleep, and timeout --- */
inline uint64_t now_ms() noexcept {
    exact_runtime *rt = detail::active_rt_slot();
    return rt ? exact_now_ms(rt) : 0u;
}

inline uint64_t mono_ns() noexcept {
    exact_runtime *rt = detail::active_rt_slot();
    return rt ? exact_mono_ns(rt) : 0u;
}

struct Instant {
    uint64_t ns = 0;

    static Instant now() noexcept { return Instant{ mono_ns() }; }
    uint64_t elapsed_ns() const noexcept {
        uint64_t cur = mono_ns();
        return cur >= ns ? (cur - ns) : 0u;
    }
    uint64_t elapsed_ms() const noexcept { return elapsed_ns() / 1000000u; }
};

inline std::vector<uint8_t> random_bytes(size_t n) {
    std::vector<uint8_t> out(n);
    if (exact_runtime *rt = detail::active_rt_slot()) {
        if (n > 0) exact_random_bytes(rt, out.data(), n);
    }
    return out;
}

struct SleepAwaitable {
    struct Slot {
        int refs = 2;
        bool active = true;
        exact_runtime *rt = nullptr;
        uint64_t tid = 0;
        std::coroutine_handle<> caller{};
        void release() noexcept { if (--refs == 0) delete this; }
    };
    uint64_t ms = 0;
    Slot *slot = nullptr;

    explicit SleepAwaitable(uint64_t delay_ms) noexcept : ms(delay_ms) {}
    SleepAwaitable(const SleepAwaitable &) = delete;
    SleepAwaitable(SleepAwaitable &&o) noexcept
        : ms(o.ms), slot(std::exchange(o.slot, nullptr)) {}
    ~SleepAwaitable() noexcept {
        if (slot) {
            Slot *s = std::exchange(slot, nullptr);
            if (s->active) {
                s->active = false;
                exact_timer_clear(s->rt, s->tid);
            }
            s->release();
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, detail::PromiseBase *p) {
        slot = new Slot{ 2, true, p->rt, 0u, h };
        slot->tid = exact_timer_set_rt(p->rt, p->call_id, ms, &on_fire, &on_drop, slot);
        return std::noop_coroutine();
    }
    void await_resume() noexcept {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
    }

    static void on_fire(exact_call *, uint64_t, void *ud) {
        auto *s = static_cast<Slot *>(ud);
        if (!s->active) { s->release(); return; }
        s->active = false;
        auto h = s->caller;
        s->release();
        h.resume();
    }
    static void on_drop(void *ud) {
        auto *s = static_cast<Slot *>(ud);
        s->active = false;
        s->release();
    }
};

inline SleepAwaitable sleep(uint64_t ms) noexcept { return SleepAwaitable(ms); }
inline SleepAwaitable sleep_ms(uint64_t ms) noexcept { return SleepAwaitable(ms); }

template <class T> struct TimeoutAwaitable {
    struct TimerSlot {
        TimeoutAwaitable *owner = nullptr;
    };
    uint64_t ms = 0;
    Task<T> task;
    detail::PromiseBase *parent = nullptr;
    std::coroutine_handle<> caller{};
    exact_runtime *rt = nullptr;
    uint64_t tid = 0;
    TimerSlot *tslot = nullptr;
    bool settled = false;
    bool timed_out = false;
    bool launching = false;

    TimeoutAwaitable(uint64_t delay_ms, Task<T> t) noexcept : ms(delay_ms), task(std::move(t)) {}
    TimeoutAwaitable(const TimeoutAwaitable &) = delete;
    TimeoutAwaitable(TimeoutAwaitable &&o) noexcept
        : ms(o.ms), task(std::move(o.task)), parent(o.parent), caller(o.caller), rt(o.rt),
          tid(o.tid), tslot(std::exchange(o.tslot, nullptr)), settled(o.settled),
          timed_out(o.timed_out), launching(o.launching) {
        if (tslot) tslot->owner = this;
    }
    ~TimeoutAwaitable() noexcept {
        if (tslot) {
            tslot->owner = nullptr;
            uint64_t id = tid;
            exact_runtime *r = rt;
            tslot = nullptr;
            if (r && id) exact_timer_clear(r, id);
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, detail::PromiseBase *p) {
        parent = p;
        caller = h;
        rt = p->rt;
        launching = true;
        auto &pr = task.raw_handle().promise();
        pr.rt = p->rt;
        pr.call_id = p->call_id;
        pr.on_done = &on_task_done;
        pr.done_ctx = this;
        task.raw_handle().resume();
        launching = false;
        if (settled) return caller;
        tslot = new TimerSlot{ this };
        tid = exact_timer_set_rt(p->rt, p->call_id, ms, &on_timer_fire, &on_timer_drop, tslot);
        return std::noop_coroutine();
    }
    Result<T> await_resume() {
        if (timed_out) return Error::code("E_TIMEOUT", "timed out");
        auto &pr = task.raw_handle().promise();
        if (pr.fatal) {
            parent->mark_fatal();
            return Error::code("E_PANIC", "uncaught C++ exception");
        }
        if (pr.error) return std::move(*pr.error);
        if constexpr (std::is_void_v<T>) return Result<void>::ok();
        else return Result<T>::ok(std::move(*pr.value));
    }
    static std::coroutine_handle<> on_task_done(void *ud) {
        auto *self = static_cast<TimeoutAwaitable *>(ud);
        if (self->settled) return std::noop_coroutine();
        self->settled = true;
        if (self->tslot) {
            self->tslot->owner = nullptr;
            uint64_t id = self->tid;
            exact_runtime *r = self->rt;
            self->tslot = nullptr;
            if (r && id) exact_timer_clear(r, id);
        }
        return self->launching ? std::noop_coroutine() : self->caller;
    }
    static void on_timer_fire(exact_call *, uint64_t, void *ud) {
        auto *ts = static_cast<TimerSlot *>(ud);
        auto *self = ts->owner;
        delete ts;
        if (!self || self->settled) return;
        self->tslot = nullptr;
        self->settled = true;
        self->timed_out = true;
        if (auto h = self->task.release_handle()) h.destroy();
        self->caller.resume();
    }
    static void on_timer_drop(void *ud) {
        auto *ts = static_cast<TimerSlot *>(ud);
        if (ts->owner) ts->owner->tslot = nullptr;
        delete ts;
    }
};

template <class T> TimeoutAwaitable<T> timeout(uint64_t ms, Task<T> task) noexcept {
    return TimeoutAwaitable<T>(ms, std::move(task));
}
template <class T> TimeoutAwaitable<T> timeout_ms(uint64_t ms, Task<T> task) noexcept {
    return TimeoutAwaitable<T>(ms, std::move(task));
}

/* --- App life (`exact::life::*`) --- */
namespace life {

enum class State : int {
    Foreground = EXACT_LIFE_FOREGROUND,
    Background = EXACT_LIFE_BACKGROUND,
};

inline State state() noexcept {
    exact_runtime *rt = detail::active_rt_slot();
    return (rt && exact_life_state(rt) == EXACT_LIFE_BACKGROUND)
        ? State::Background : State::Foreground;
}

class BackgroundTask {
    exact_runtime *rt_ = nullptr;
    uint64_t id_ = 0;
    std::optional<uint64_t> remaining_ms_;
public:
    BackgroundTask() noexcept = default;
    BackgroundTask(exact_runtime *rt, uint64_t id, std::optional<double> rem) noexcept
        : rt_(rt), id_(id) {
        if (rem && *rem >= 0.0) remaining_ms_ = static_cast<uint64_t>(*rem);
    }
    BackgroundTask(const BackgroundTask &) = delete;
    BackgroundTask &operator=(const BackgroundTask &) = delete;
    BackgroundTask(BackgroundTask &&o) noexcept
        : rt_(std::exchange(o.rt_, nullptr)), id_(std::exchange(o.id_, 0u)),
          remaining_ms_(o.remaining_ms_) {}
    BackgroundTask &operator=(BackgroundTask &&o) noexcept {
        if (this != &o) {
            end();
            rt_ = std::exchange(o.rt_, nullptr);
            id_ = std::exchange(o.id_, 0u);
            remaining_ms_ = o.remaining_ms_;
        }
        return *this;
    }
    ~BackgroundTask() noexcept { end(); }

    uint64_t id() const noexcept { return id_; }
    std::optional<uint64_t> remaining_ms() const noexcept { return remaining_ms_; }
    void end() noexcept {
        if (rt_ && id_ != 0) {
            exact_life_end_task(rt_, id_);
            id_ = 0;
            rt_ = nullptr;
        }
    }
};

inline Task<BackgroundTask> begin_background_task(std::string_view name) {
    std::string nm(name);
    auto rep = co_await detail::make_svc_await(
        [nm = std::move(nm)](exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud) {
            exact_life_begin_task(c, nm.c_str(), cb, dr, ud);
        });
    co_return BackgroundTask(detail::active_rt_slot(), rep.task_id, rep.remaining_ms);
}

} /* namespace life */

/* --- Secrets & hardware keys (`exact::secrets::*`) --- */
namespace secrets {

enum class Accessible : int {
    AfterFirstUnlockThisDeviceOnly = EXACT_SECRET_AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY,
    AfterFirstUnlock = EXACT_SECRET_AFTER_FIRST_UNLOCK,
    WhenUnlockedThisDeviceOnly = EXACT_SECRET_WHEN_UNLOCKED_THIS_DEVICE_ONLY,
    WhenUnlocked = EXACT_SECRET_WHEN_UNLOCKED,
    WhenPasscodeSetThisDeviceOnly = EXACT_SECRET_WHEN_PASSCODE_SET_THIS_DEVICE_ONLY,
};

enum class UnlockPolicy : int {
    None = EXACT_SECRET_UNLOCK_NONE,
    UserPresence = EXACT_SECRET_UNLOCK_USER_PRESENCE,
    BiometryAny = EXACT_SECRET_UNLOCK_BIOMETRY_ANY,
    BiometryCurrentSet = EXACT_SECRET_UNLOCK_BIOMETRY_CURRENT_SET,
    DevicePasscode = EXACT_SECRET_UNLOCK_DEVICE_PASSCODE,
};

struct Options {
    Accessible accessible_ = Accessible::AfterFirstUnlockThisDeviceOnly;
    UnlockPolicy unlock_ = UnlockPolicy::None;
    std::string prompt_;
    std::string access_group_;

    Options &accessible(Accessible a) & { accessible_ = a; return *this; }
    Options &&accessible(Accessible a) && { accessible_ = a; return std::move(*this); }
    Options &unlock(UnlockPolicy u) & { unlock_ = u; return *this; }
    Options &&unlock(UnlockPolicy u) && { unlock_ = u; return std::move(*this); }
    Options &prompt(std::string_view p) & { prompt_ = std::string(p); return *this; }
    Options &&prompt(std::string_view p) && { prompt_ = std::string(p); return std::move(*this); }
    Options &access_group(std::string_view g) & { access_group_ = std::string(g); return *this; }
    Options &&access_group(std::string_view g) && { access_group_ = std::string(g); return std::move(*this); }
};

namespace detail_sec {
inline Task<detail::SvcReply> send_op(
    int action, std::string key, std::optional<std::vector<uint8_t>> data, const Options *opts
) {
    std::vector<uint8_t> enc_opts;
    if (opts) {
        exact_buf b;
        exact_buf_init(&b);
        exact_secret_opts_write(
            &b, static_cast<int>(opts->accessible_), static_cast<int>(opts->unlock_),
            opts->prompt_.empty() ? nullptr : opts->prompt_.c_str(),
            opts->access_group_.empty() ? nullptr : opts->access_group_.c_str());
        if (b.len > 0) enc_opts = std::vector<uint8_t>(b.data, b.data + b.len);
        exact_buf_free(&b);
    }
    co_return co_await detail::make_svc_await(
        [action, key = std::move(key), data = std::move(data), enc_opts = std::move(enc_opts)](
            exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud
        ) {
            static const uint8_t empty_byte = 0;
            const uint8_t *dp = data ? (data->empty() ? &empty_byte : data->data()) : nullptr;
            size_t dl = data ? data->size() : 0u;
            exact_secret_send(
                c, action, key.c_str(), dp, dl,
                enc_opts.empty() ? nullptr : enc_opts.data(), enc_opts.size(), cb, dr, ud);
        });
}
} /* namespace detail_sec */

inline Task<std::optional<std::vector<uint8_t>>> read_with(std::string_view key, const Options &opts) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_READ, std::string(key), std::nullopt, &opts);
    if (!exact_svc_meta_bool(detail::as_exact_bytes(rep.meta))) co_return std::nullopt;
    co_return std::move(rep.data);
}

inline Task<std::optional<std::vector<uint8_t>>> read(std::string_view key) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_READ, std::string(key), std::nullopt, nullptr);
    if (!exact_svc_meta_bool(detail::as_exact_bytes(rep.meta))) co_return std::nullopt;
    co_return std::move(rep.data);
}

inline Task<std::optional<std::string>> read_string(std::string_view key) {
    auto got = co_await read(key);
    if (!got) co_return std::nullopt;
    co_return std::string(reinterpret_cast<const char *>(got->data()), got->size());
}

inline Task<void> write_with(
    std::string_view key, const std::vector<uint8_t> &value, const Options &opts
) {
    (void)co_await detail_sec::send_op(EXACT_SECRET_WRITE, std::string(key), value, &opts);
}

inline Task<void> write(std::string_view key, const std::vector<uint8_t> &value) {
    (void)co_await detail_sec::send_op(EXACT_SECRET_WRITE, std::string(key), value, nullptr);
}

inline Task<void> write(std::string_view key, std::string_view value) {
    std::vector<uint8_t> bytes(
        reinterpret_cast<const uint8_t *>(value.data()),
        reinterpret_cast<const uint8_t *>(value.data()) + value.size());
    (void)co_await detail_sec::send_op(
        EXACT_SECRET_WRITE, std::string(key), std::move(bytes), nullptr);
}

inline Task<void> del(std::string_view key) {
    (void)co_await detail_sec::send_op(EXACT_SECRET_DELETE, std::string(key), std::nullopt, nullptr);
}

namespace keys {

using KeyOptions = Options;

struct KeyHandle {
    std::vector<uint8_t> public_key;
};

inline Task<KeyHandle> make(std::string_view name, const KeyOptions &opts = {}) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_MAKE, std::string(name), std::nullopt, &opts);
    co_return KeyHandle{ std::move(rep.data) };
}

inline Task<std::optional<std::vector<uint8_t>>> public_key(std::string_view name) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_PUBLIC, std::string(name), std::nullopt, nullptr);
    if (exact_svc_meta_is_none(detail::as_exact_bytes(rep.meta))) co_return std::nullopt;
    co_return std::move(rep.data);
}

inline Task<std::vector<uint8_t>> sign(
    std::string_view name, const std::vector<uint8_t> &message, const KeyOptions &opts = {}
) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_SIGN, std::string(name), message, &opts);
    co_return std::move(rep.data);
}

inline Task<std::vector<uint8_t>> sign(
    std::string_view name, std::string_view message, const KeyOptions &opts = {}
) {
    std::vector<uint8_t> bytes(
        reinterpret_cast<const uint8_t *>(message.data()),
        reinterpret_cast<const uint8_t *>(message.data()) + message.size());
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_SIGN, std::string(name), std::move(bytes), &opts);
    co_return std::move(rep.data);
}

inline Task<std::vector<uint8_t>> decrypt(
    std::string_view name, const std::vector<uint8_t> &ciphertext, const KeyOptions &opts = {}
) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_DECRYPT, std::string(name), ciphertext, &opts);
    co_return std::move(rep.data);
}

inline Task<std::vector<uint8_t>> agree(
    std::string_view name, const std::vector<uint8_t> &peer_pub, const KeyOptions &opts = {}
) {
    auto rep = co_await detail_sec::send_op(EXACT_SECRET_KEY_AGREE, std::string(name), peer_pub, &opts);
    co_return std::move(rep.data);
}

inline Task<void> del(std::string_view name, const KeyOptions &opts = {}) {
    (void)co_await detail_sec::send_op(EXACT_SECRET_KEY_DELETE, std::string(name), std::nullopt, &opts);
}

} /* namespace keys */

} /* namespace secrets */

/* --- Files (`exact::files::*`) --- */
namespace files {

struct Dirs {
    std::string data;
    std::string caches;
    std::string temp;
    std::optional<std::string> shared;
    std::optional<std::string> assets;
};

namespace detail_files {
inline Task<detail::SvcReply> send_op(
    int action, std::string arg, std::optional<std::vector<uint8_t>> data = std::nullopt
) {
    co_return co_await detail::make_svc_await(
        [action, arg = std::move(arg), data = std::move(data)](
            exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud
        ) {
            static const uint8_t empty_byte = 0;
            const uint8_t *dp = data ? (data->empty() ? &empty_byte : data->data()) : nullptr;
            size_t dl = data ? data->size() : 0u;
            exact_file_send(c, action, arg.c_str(), dp, dl, nullptr, 0u, cb, dr, ud);
        });
}
} /* namespace detail_files */

inline Task<Dirs> dirs() {
    auto rep = co_await detail_files::send_op(EXACT_FILE_DIRS, "");
    exact_file_dirs_info info{};
    if (!exact_file_decode_dirs(detail::as_exact_bytes(rep.meta), &info)) {
        co_return Error::code("E_PROTOCOL", "invalid dirs reply");
    }
    Dirs out;
    out.data = std::string(detail::from_exact_str(info.data));
    out.caches = std::string(detail::from_exact_str(info.caches));
    out.temp = std::string(detail::from_exact_str(info.temp));
    if (info.has_shared) out.shared = std::string(detail::from_exact_str(info.shared));
    if (info.has_assets) out.assets = std::string(detail::from_exact_str(info.assets));
    co_return out;
}

inline Task<std::vector<uint8_t>> asset(std::string_view path) {
    auto rep = co_await detail_files::send_op(EXACT_FILE_ASSET, std::string(path));
    co_return std::move(rep.data);
}

inline Task<std::string> asset_string(std::string_view path) {
    auto bytes = co_await asset(path);
    co_return std::string(reinterpret_cast<const char *>(bytes.data()), bytes.size());
}

namespace private_files {

inline Task<std::optional<std::vector<uint8_t>>> read(std::string_view path) {
    auto rep = co_await detail_files::send_op(EXACT_FILE_PRIVATE_READ, std::string(path));
    if (!exact_svc_meta_bool(detail::as_exact_bytes(rep.meta)) || !rep.has_data) {
        co_return std::nullopt;
    }
    co_return std::move(rep.data);
}

inline Task<std::optional<std::string>> read_string(std::string_view path) {
    auto got = co_await read(path);
    if (!got) co_return std::nullopt;
    co_return std::string(reinterpret_cast<const char *>(got->data()), got->size());
}

inline Task<void> write(std::string_view path, const std::vector<uint8_t> &bytes) {
    (void)co_await detail_files::send_op(EXACT_FILE_PRIVATE_WRITE, std::string(path), bytes);
}

inline Task<void> write(std::string_view path, std::string_view text) {
    std::vector<uint8_t> bytes(
        reinterpret_cast<const uint8_t *>(text.data()),
        reinterpret_cast<const uint8_t *>(text.data()) + text.size());
    (void)co_await detail_files::send_op(
        EXACT_FILE_PRIVATE_WRITE, std::string(path), std::move(bytes));
}

inline Task<void> remove(std::string_view path) {
    (void)co_await detail_files::send_op(EXACT_FILE_PRIVATE_REMOVE, std::string(path));
}

inline Task<std::vector<std::string>> list(std::string_view dir) {
    auto rep = co_await detail_files::send_op(EXACT_FILE_PRIVATE_LIST, std::string(dir));
    exact_val_r r{ rep.meta.data(), rep.meta.size(), 0u };
    uint32_t n = 0u;
    std::vector<std::string> out;
    if (exact_val_r_list(&r, &n)) {
        out.reserve(n);
        for (uint32_t i = 0u; i < n; i++) {
            exact_str s{};
            if (!exact_val_r_str(&r, &s)) break;
            out.emplace_back(s.data, s.len);
        }
    }
    co_return out;
}

} /* namespace private_files */

} /* namespace files */

/* --- Background work scheduling (`exact::background::*`) --- */
namespace background {

struct Availability {
    std::string lifetime;
    std::string reason;
};

struct TaskSpec {
    std::string kind = "refresh";
    std::string handler;
    std::optional<double> earliest_ms_;
    bool requires_network_ = false;
    bool requires_charging_ = false;

    static TaskSpec refresh(std::string_view handler_name) {
        return TaskSpec{ "refresh", std::string(handler_name), std::nullopt, false, false };
    }
    static TaskSpec processing(std::string_view handler_name) {
        return TaskSpec{ "processing", std::string(handler_name), std::nullopt, false, false };
    }
    TaskSpec &earliest_ms(uint64_t ms) & { earliest_ms_ = static_cast<double>(ms); return *this; }
    TaskSpec &&earliest_ms(uint64_t ms) && { earliest_ms_ = static_cast<double>(ms); return std::move(*this); }
    TaskSpec &requires_network(bool v) & { requires_network_ = v; return *this; }
    TaskSpec &&requires_network(bool v) && { requires_network_ = v; return std::move(*this); }
    TaskSpec &requires_charging(bool v) & { requires_charging_ = v; return *this; }
    TaskSpec &&requires_charging(bool v) && { requires_charging_ = v; return std::move(*this); }
};

inline Task<Availability> availability() {
    auto rep = co_await detail::make_svc_await(
        [](exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud) {
            exact_bg_send(c, EXACT_BG_AVAILABILITY, "", nullptr, 0u, cb, dr, ud);
        });
    exact_bg_availability_info info{};
    if (!exact_bg_decode_availability(detail::as_exact_bytes(rep.meta), &info)) {
        co_return Error::code("E_PROTOCOL", "invalid background availability");
    }
    co_return Availability{
        std::string(detail::from_exact_str(info.lifetime)),
        std::string(detail::from_exact_str(info.reason)),
    };
}

inline Task<void> register_task(std::string_view id, const TaskSpec &spec) {
    std::string tid(id);
    TaskSpec sp = spec;
    (void)co_await detail::make_svc_await(
        [tid = std::move(tid), sp = std::move(sp)](
            exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud
        ) {
            exact_bg_register(
                c, tid.c_str(), sp.kind.c_str(), sp.handler.c_str(),
                sp.earliest_ms_.has_value(), sp.earliest_ms_.value_or(0.0),
                sp.requires_network_, sp.requires_charging_, cb, dr, ud);
        });
}

inline Task<void> request(std::string_view id, const TaskSpec &spec) {
    std::string tid(id);
    TaskSpec sp = spec;
    (void)co_await detail::make_svc_await(
        [tid = std::move(tid), sp = std::move(sp)](
            exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud
        ) {
            exact_bg_request(
                c, tid.c_str(),
                sp.earliest_ms_.has_value(), sp.earliest_ms_.value_or(0.0),
                sp.requires_network_, sp.requires_charging_, cb, dr, ud);
        });
}

inline Task<void> unregister(std::string_view id) {
    std::string tid(id);
    (void)co_await detail::make_svc_await(
        [tid = std::move(tid)](exact_call *c, exact_svc_cb cb, exact_drop_cb dr, void *ud) {
            exact_bg_send(c, EXACT_BG_UNREGISTER, tid.c_str(), nullptr, 0u, cb, dr, ud);
        });
}

} /* namespace background */

/* --- Device packages (`exact::packages::*`, backed by generated `exact_packages.h`) --- */
namespace packages {

struct RawReply {
    std::vector<uint8_t> value;
    std::vector<std::vector<uint8_t>> views;
};

template <class T> class Subscription;

namespace detail {

template <class T> struct PkgCodec;

template <> struct PkgCodec<exact::Unit> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *, exact::Unit) {
        return exact_val_w_unit(w);
    }
    static bool read(exact_runtime *, exact_val_r *r, const std::vector<std::vector<uint8_t>> &, exact::Unit *) {
        return exact_val_r_unit(r);
    }
};
template <> struct PkgCodec<bool> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *, bool v) {
        return exact_val_w_bool(w, v);
    }
    static bool read(exact_runtime *, exact_val_r *r, const std::vector<std::vector<uint8_t>> &, bool *out) {
        return exact_val_r_bool(r, out);
    }
};
template <> struct PkgCodec<double> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *, double v) {
        return exact_val_w_f64(w, v);
    }
    static bool read(exact_runtime *, exact_val_r *r, const std::vector<std::vector<uint8_t>> &, double *out) {
        return exact_val_r_f64(r, out);
    }
};
template <> struct PkgCodec<std::string> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *, const std::string &v) {
        return exact_val_w_str(w, exact::detail::to_exact_str(v));
    }
    static bool read(exact_runtime *, exact_val_r *r, const std::vector<std::vector<uint8_t>> &, std::string *out) {
        exact_str s{};
        if (!exact_val_r_str(r, &s)) return false;
        out->assign(s.data, s.len);
        return true;
    }
};
template <> struct PkgCodec<std::vector<uint8_t>> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *views, const std::vector<uint8_t> &v) {
        size_t idx = views->size();
        views->push_back(v);
        exact_buf tag;
        exact_buf_init(&tag);
        exact_buf_push(&tag, '@');
        exact_buf_fmt_u64(&tag, static_cast<uint64_t>(idx));
        bool ok = exact_val_w_str(w, exact_buf_as_str(&tag));
        exact_buf_free(&tag);
        return ok;
    }
    static bool read(
        exact_runtime *rt, exact_val_r *r, const std::vector<std::vector<uint8_t>> &views,
        std::vector<uint8_t> *out
    ) {
        exact_str s{};
        if (!exact_val_r_str(r, &s)) return false;
        std::vector<exact_bytes> cviews;
        cviews.reserve(views.size());
        for (const auto &v : views) {
            cviews.push_back(exact_bytes{ v.empty() ? nullptr : v.data(), v.size() });
        }
        exact_bytes resolved{};
        if (!exact_pkg_resolve_bytes(
                rt, s, cviews.empty() ? nullptr : cviews.data(), cviews.size(), &resolved)) {
            return false;
        }
        out->clear();
        if (resolved.length > 0 && resolved.data) {
            *out = std::vector<uint8_t>(resolved.data, resolved.data + resolved.length);
        }
        return true;
    }
};
template <class T> struct PkgCodec<std::optional<T>> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *views, const std::optional<T> &v) {
        return v ? (exact_val_w_some(w) && PkgCodec<T>::write(w, views, *v)) : exact_val_w_none(w);
    }
    static bool read(
        exact_runtime *rt, exact_val_r *r, const std::vector<std::vector<uint8_t>> &views,
        std::optional<T> *out
    ) {
        bool some = false;
        if (!exact_val_r_opt_tag(r, &some)) return false;
        if (!some) { out->reset(); return true; }
        T v{};
        if (!PkgCodec<T>::read(rt, r, views, &v)) return false;
        *out = std::move(v);
        return true;
    }
};
template <class T> struct PkgCodec<std::vector<T>> {
    static bool write(exact_buf *w, std::vector<std::vector<uint8_t>> *views, const std::vector<T> &v) {
        if (!exact_val_w_list(w, static_cast<uint32_t>(v.size()))) return false;
        for (const auto &item : v) if (!PkgCodec<T>::write(w, views, item)) return false;
        return true;
    }
    static bool read(
        exact_runtime *rt, exact_val_r *r, const std::vector<std::vector<uint8_t>> &views,
        std::vector<T> *out
    ) {
        uint32_t n = 0u;
        if (!exact_val_r_list(r, &n)) return false;
        out->clear();
        out->reserve(n);
        for (uint32_t i = 0u; i < n; i++) {
            T item{};
            if (!PkgCodec<T>::read(rt, r, views, &item)) return false;
            out->push_back(std::move(item));
        }
        return true;
    }
};

using PkgEmptyFn = void (*)(exact_call *, exact_pkg_cb, exact_drop_cb, void *);
using PkgArgsFn = void (*)(
    exact_call *, const uint8_t *, size_t, const exact_bytes *, size_t,
    exact_pkg_cb, exact_drop_cb, void *);
using PkgSubFn = uint64_t (*)(
    exact_call *, const uint8_t *, size_t, const exact_bytes *, size_t,
    exact_pkg_event_cb, exact_drop_cb, void *);

struct PkgSlot {
    int refs = 2;
    bool active = true;
    exact::detail::PromiseBase *parent = nullptr;
    std::coroutine_handle<> caller{};
    std::optional<RawReply> *outcome = nullptr;
    void release() noexcept { if (--refs == 0) delete this; }
};

inline void pkg_on_reply_(exact_call *, const exact_pkg_reply *r, void *ud) {
    auto *slot = static_cast<PkgSlot *>(ud);
    if (!slot->active) { slot->release(); return; }
    slot->active = false;
    auto *parent = slot->parent;
    auto caller = slot->caller;
    auto *out = slot->outcome;
    slot->release();
    if (!r->ok) {
        parent->error = Error::code(
            exact::detail::from_exact_str(r->code), exact::detail::from_exact_str(r->message));
        auto next = parent->complete_or_propagate();
        if (next && next != std::noop_coroutine()) next.resume();
        return;
    }
    RawReply rep;
    if (r->value.length > 0 && r->value.data) {
        rep.value = std::vector<uint8_t>(r->value.data, r->value.data + r->value.length);
    }
    rep.views.reserve(r->view_count);
    for (size_t i = 0; i < r->view_count; i++) {
        if (r->views[i].length > 0 && r->views[i].data) {
            rep.views.emplace_back(r->views[i].data, r->views[i].data + r->views[i].length);
        } else {
            rep.views.emplace_back();
        }
    }
    *out = std::move(rep);
    caller.resume();
}

inline void pkg_on_drop_(void *ud) {
    auto *slot = static_cast<PkgSlot *>(ud);
    slot->active = false;
    slot->release();
}

struct PkgCallAwaitable {
    PkgEmptyFn empty_fn = nullptr;
    PkgArgsFn args_fn = nullptr;
    exact_buf args{};
    bool has_args = false;
    std::vector<std::vector<uint8_t>> views;
    PkgSlot *slot = nullptr;
    std::optional<RawReply> outcome;

    PkgCallAwaitable(PkgEmptyFn fn) noexcept : empty_fn(fn) {}
    PkgCallAwaitable(PkgArgsFn fn, exact_buf a, std::vector<std::vector<uint8_t>> v) noexcept
        : args_fn(fn), args(a), has_args(true), views(std::move(v)) {}
    PkgCallAwaitable(const PkgCallAwaitable &) = delete;
    PkgCallAwaitable(PkgCallAwaitable &&o) noexcept
        : empty_fn(o.empty_fn), args_fn(o.args_fn), args(o.args),
          has_args(std::exchange(o.has_args, false)), views(std::move(o.views)),
          slot(std::exchange(o.slot, nullptr)), outcome(std::move(o.outcome)) {
        if (slot) slot->outcome = &outcome;
    }
    ~PkgCallAwaitable() noexcept {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
        if (has_args) exact_buf_free(&args);
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        slot = new PkgSlot{ 2, true, p, h, &outcome };
        exact_call scratch{};
        exact_call *call = exact::detail::resolve_call(p->rt, p->call_id, &scratch);
        if (empty_fn) {
            empty_fn(call, &pkg_on_reply_, &pkg_on_drop_, slot);
        } else {
            std::vector<exact_bytes> cviews;
            cviews.reserve(views.size());
            for (const auto &v : views) {
                cviews.push_back(exact_bytes{ v.empty() ? nullptr : v.data(), v.size() });
            }
            args_fn(
                call, args.data, args.len, cviews.empty() ? nullptr : cviews.data(), cviews.size(),
                &pkg_on_reply_, &pkg_on_drop_, slot);
        }
        return std::noop_coroutine();
    }
    RawReply await_resume() {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
        return std::move(*outcome);
    }
};

inline PkgCallAwaitable call_empty_c(PkgEmptyFn fn) noexcept { return PkgCallAwaitable(fn); }
inline PkgCallAwaitable call_args_c(
    PkgArgsFn fn, exact_buf args, std::vector<std::vector<uint8_t>> views
) noexcept {
    return PkgCallAwaitable(fn, args, std::move(views));
}

template <class T> struct SubState {
    exact_runtime *rt = nullptr;
    uint64_t sub_id = 0;
    size_t refs = 2;
    bool ended = false;
    std::optional<Error> error;
    exact::detail::Queue<T> queue;
    exact::detail::PromiseBase *waiter_parent = nullptr;
    std::coroutine_handle<> waiter{};

    void release() noexcept { if (--refs == 0) delete this; }
    void wake() {
        if (!waiter) return;
        auto h = waiter;
        auto *p = waiter_parent;
        waiter = nullptr;
        waiter_parent = nullptr;
        if (queue.empty() && error && p) {
            p->error = std::move(*error);
            error.reset();
            auto next = p->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        h.resume();
    }
    static void on_event(exact_call *, int ev_kind, const exact_pkg_reply *rep, void *ud) {
        auto *st = static_cast<SubState *>(ud);
        if (ev_kind == EXACT_PKG_EVENT_ITEM) {
            std::vector<std::vector<uint8_t>> views;
            views.reserve(rep->view_count);
            for (size_t i = 0; i < rep->view_count; i++) {
                if (rep->views[i].length > 0 && rep->views[i].data) {
                    views.emplace_back(rep->views[i].data, rep->views[i].data + rep->views[i].length);
                } else {
                    views.emplace_back();
                }
            }
            exact_val_r r{ rep->value.data, rep->value.length, 0u };
            T item{};
            if (PkgCodec<T>::read(st->rt, &r, views, &item)) {
                st->queue.push(std::move(item));
            }
            st->wake();
            return;
        }
        st->ended = true;
        if (ev_kind == EXACT_PKG_EVENT_ERROR) {
            st->error = Error::code(
                exact::detail::from_exact_str(rep->code),
                exact::detail::from_exact_str(rep->message));
        }
        st->wake();
        st->release();
    }
    static void on_drop(void *ud) {
        auto *st = static_cast<SubState *>(ud);
        st->ended = true;
        st->wake();
        st->release();
    }
};

template <class T> Subscription<T> subscribe_c(
    PkgSubFn fn, exact_buf args, std::vector<std::vector<uint8_t>> views
);

} /* namespace detail */

template <class T> class Subscription {
    detail::SubState<T> *st_ = nullptr;
public:
    Subscription() noexcept = default;
    explicit Subscription(detail::SubState<T> *st) noexcept : st_(st) {}
    Subscription(const Subscription &) = delete;
    Subscription &operator=(const Subscription &) = delete;
    Subscription(Subscription &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    Subscription &operator=(Subscription &&o) noexcept {
        if (this != &o) { close(); st_ = std::exchange(o.st_, nullptr); }
        return *this;
    }
    ~Subscription() noexcept { close(); }

    void close() noexcept {
        if (!st_) return;
        auto *st = std::exchange(st_, nullptr);
        if (!st->ended && st->rt && st->sub_id) {
            exact_package_unsubscribe(st->rt, st->sub_id);
        }
        st->release();
    }

    struct NextAwaitable {
        detail::SubState<T> *st;
        bool await_ready() const noexcept { return !st || !st->queue.empty() || st->ended; }
        std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
            st->waiter_parent = p;
            st->waiter = h;
            return std::noop_coroutine();
        }
        std::optional<T> await_resume() {
            if (!st || st->queue.empty()) return std::nullopt;
            return st->queue.pop();
        }
    };
    NextAwaitable next() noexcept { return NextAwaitable{ st_ }; }
};

namespace detail {
template <class T> Subscription<T> subscribe_c(
    PkgSubFn fn, exact_buf args, std::vector<std::vector<uint8_t>> views
) {
    exact_runtime *rt = exact::detail::active_rt_slot();
    auto *st = new SubState<T>();
    st->rt = rt;
    exact_call scratch{};
    exact_call *call = exact::detail::resolve_call(rt, EXACT_SESSION, &scratch);
    std::vector<exact_bytes> cviews;
    cviews.reserve(views.size());
    for (const auto &v : views) {
        cviews.push_back(exact_bytes{ v.empty() ? nullptr : v.data(), v.size() });
    }
    st->sub_id = fn(
        call, args.data, args.len, cviews.empty() ? nullptr : cviews.data(), cviews.size(),
        &SubState<T>::on_event, &SubState<T>::on_drop, st);
    exact_buf_free(&args);
    return Subscription<T>(st);
}
} /* namespace detail */

} /* namespace packages */

/* --- Platform main-thread handles (`exact::platform::*`) --- */
namespace platform {

enum class PlatformKind : uint32_t {
    Hostless = EXACT_PLATFORM_HOSTLESS,
    Ios = EXACT_PLATFORM_IOS,
    Macos = EXACT_PLATFORM_MACOS,
    Android = EXACT_PLATFORM_ANDROID,
    Windows = EXACT_PLATFORM_WINDOWS,
    Linux = EXACT_PLATFORM_LINUX,
    Web = EXACT_PLATFORM_WEB,
    Watchos = EXACT_PLATFORM_WATCHOS,
};

inline const char *kind_name(PlatformKind k) noexcept {
    switch (k) {
        case PlatformKind::Hostless: return "hostless";
        case PlatformKind::Ios: return "ios";
        case PlatformKind::Macos: return "macos";
        case PlatformKind::Android: return "android";
        case PlatformKind::Windows: return "windows";
        case PlatformKind::Linux: return "linux";
        case PlatformKind::Web: return "web";
        case PlatformKind::Watchos: return "watchos";
    }
    return "unknown";
}

class Platform {
    const exact_platform_handles *h_ = nullptr;
public:
    explicit Platform(const exact_platform_handles *h) noexcept : h_(h) {}
    PlatformKind kind() const noexcept {
        return h_ ? static_cast<PlatformKind>(h_->platform_kind) : PlatformKind::Hostless;
    }
    void *ios_window_scene() const noexcept { return h_ ? h_->ios_window_scene : nullptr; }
    void *ios_window() const noexcept { return h_ ? h_->ios_window : nullptr; }
    void *ios_view_controller() const noexcept { return h_ ? h_->ios_view_controller : nullptr; }
    void *macos_window() const noexcept { return h_ ? h_->macos_window : nullptr; }
    void *android_application() const noexcept { return h_ ? h_->android_application : nullptr; }
    void *android_activity() const noexcept { return h_ ? h_->android_activity : nullptr; }
    void *java_vm() const noexcept { return h_ ? h_->java_vm : nullptr; }
    void *class_loader() const noexcept { return h_ ? h_->class_loader : nullptr; }
    void *windows_hwnd() const noexcept { return h_ ? h_->windows_hwnd : nullptr; }
    void *linux_gtk_window() const noexcept { return h_ ? h_->linux_gtk_window : nullptr; }
};

template <class Fn, class R> struct MainThreadAwaitable {
    struct Slot {
        int refs = 3; /* 1 for run/drop_ctx, 1 for on_done/on_drop, 1 for awaitable */
        bool active = true;
        Fn fn;
        detail::PromiseBase *parent = nullptr;
        std::coroutine_handle<> caller{};
        std::optional<R> *out = nullptr;
        explicit Slot(Fn f) : fn(std::move(f)) {}
        void release() noexcept { if (--refs == 0) delete this; }
    };
    Fn fn;
    Slot *slot = nullptr;
    std::optional<R> out;

    explicit MainThreadAwaitable(Fn f) : fn(std::move(f)) {}
    MainThreadAwaitable(const MainThreadAwaitable &) = delete;
    MainThreadAwaitable(MainThreadAwaitable &&o) noexcept
        : fn(std::move(o.fn)), slot(std::exchange(o.slot, nullptr)), out(std::move(o.out)) {
        if (slot) slot->out = &out;
    }
    ~MainThreadAwaitable() noexcept {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, detail::PromiseBase *p) {
        slot = new Slot(std::move(fn));
        slot->parent = p;
        slot->caller = h;
        slot->out = &out;
        exact_call scratch{};
        exact_call *call = detail::resolve_call(p->rt, p->call_id, &scratch);
        exact_platform_main_thread(
            call, &run_on_main, &drop_ctx, slot, &on_done, &on_drop, slot);
        return std::noop_coroutine();
    }
    R await_resume() {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
        return std::move(*out);
    }
    static void run_on_main(void *ud, const exact_platform_handles *handles) {
        auto *s = static_cast<Slot *>(ud);
        if (s->active && s->out) *s->out = s->fn(Platform(handles));
        s->release();
    }
    static void drop_ctx(void *ud) { static_cast<Slot *>(ud)->release(); }
    static void on_done(exact_call *, const exact_svc_reply *rep, void *ud) {
        auto *s = static_cast<Slot *>(ud);
        bool active = s->active;
        s->active = false;
        auto *parent = s->parent;
        auto caller = s->caller;
        s->release();
        if (!active) return;
        if (!rep->ok) {
            parent->error = Error::code(
                detail::from_exact_str(rep->code), detail::from_exact_str(rep->message));
            auto next = parent->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        caller.resume();
    }
    static void on_drop(void *ud) {
        auto *s = static_cast<Slot *>(ud);
        s->active = false;
        s->release();
    }
};

template <class Fn> auto main_thread(Fn fn) {
    using R = decltype(fn(Platform(nullptr)));
    return MainThreadAwaitable<Fn, R>(std::move(fn));
}

} /* namespace platform */

/* --- Streams to a screen (`exact::Stream<T>`, `exact::EveryStream<T>`, `exact::Bytes`) --- */
struct Bytes {
    std::vector<uint8_t> data;

    Bytes() = default;
    explicit Bytes(std::vector<uint8_t> d) : data(std::move(d)) {}
    explicit Bytes(std::string_view sv)
        : data(reinterpret_cast<const uint8_t *>(sv.data()),
               reinterpret_cast<const uint8_t *>(sv.data()) + sv.size()) {}
    Bytes(const uint8_t *p, size_t n) : data(p, p + n) {}
};

namespace detail {

struct StreamState {
    exact_runtime *rt = nullptr;
    uint64_t call_id = 0;
    int mode = EXACT_STREAM_LATEST;
    size_t total_refs = 1;
    size_t user_refs = 0;
    bool closed = false;
    bool closing_self = false;
    bool dropped = false;
    uint32_t credits = 1;
    PromiseBase *waiter_parent = nullptr;
    std::coroutine_handle<> waiter{};
    Task<void> driver_task{};

    void retain_user() noexcept { total_refs++; user_refs++; }
    void release_total() noexcept { if (--total_refs == 0) delete this; }
    void close_now() noexcept {
        if (closed || dropped) return;
        closed = true;
        if (rt && call_id != 0) {
            if (exact_call *c = exact_call_find_(rt, call_id)) {
                closing_self = true;
                exact_stream_end(c);
                closing_self = false;
            }
        }
    }
    void release_user() noexcept {
        if (user_refs > 0 && --user_refs == 0) close_now();
        release_total();
    }
    static void on_demand(exact_call *, uint32_t more, void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        st->credits += more;
        if (st->waiter && st->credits > 0) {
            auto h = st->waiter;
            st->waiter = nullptr;
            st->waiter_parent = nullptr;
            h.resume();
        }
    }
    static std::coroutine_handle<> on_driver_done(void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        auto h = st->driver_task.release_handle();
        if (h) {
            auto &p = h.promise();
            if (p.fatal) {
                if (auto *cs = cpp_state(p.rt)) cs->fatal = true;
            } else if (p.error && !st->closed && !st->dropped) {
                st->closed = true;
                if (exact_call *c = exact_call_find_(st->rt, st->call_id)) {
                    exact_fail_str(
                        c, to_exact_str(p.error->code_str()), to_exact_str(p.error->message()));
                }
            }
            h.destroy();
        }
        st->release_total();
        return std::noop_coroutine();
    }
    static void on_drop(void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        bool external_drop = !st->closing_self;
        st->dropped = true;
        if (external_drop) {
            if (auto h = st->driver_task.release_handle()) {
                /* Host dropped call before driver finished; destroy driver and drop its ref. */
                h.destroy();
                st->total_refs--;
            }
        }
        if (st->waiter) {
            auto *p = st->waiter_parent;
            st->waiter = nullptr;
            st->waiter_parent = nullptr;
            if (p) {
                p->error = Error::code("E_CLOSED", "stream closed");
                auto next = p->complete_or_propagate();
                if (next && next != std::noop_coroutine()) next.resume();
            }
        }
        st->release_total();
    }
};

template <class T> inline void stream_emit_value_(exact_call *call, const T &val) {
    if constexpr (std::is_same_v<T, Bytes>) {
        exact_stream_emit_bytes(call, val.data.data(), val.data.size());
    } else if constexpr (IsTable<T>::value) {
        exact_stream_emit_table(call, val.raw_ref());
    } else {
        exact_buf b;
        exact_buf_init(&b);
        plan::Codec<T>::write(&b, val);
        exact_stream_emit(call, b.data, b.len);
        exact_buf_free(&b);
    }
}

template <class T, int Mode> class StreamHandle {
    StreamState *st_ = nullptr;
public:
    StreamHandle() noexcept = default;
    explicit StreamHandle(StreamState *st) noexcept : st_(st) {
        if (st_) st_->retain_user();
    }
    StreamHandle(const StreamHandle &o) noexcept : st_(o.st_) {
        if (st_) st_->retain_user();
    }
    StreamHandle(StreamHandle &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    ~StreamHandle() noexcept { if (st_) st_->release_user(); }
    StreamHandle &operator=(const StreamHandle &o) noexcept {
        if (this != &o) {
            if (st_) st_->release_user();
            st_ = o.st_;
            if (st_) st_->retain_user();
        }
        return *this;
    }
    StreamHandle &operator=(StreamHandle &&o) noexcept {
        if (this != &o) {
            if (st_) st_->release_user();
            st_ = std::exchange(o.st_, nullptr);
        }
        return *this;
    }

    struct SendAwaitable {
        StreamState *st;
        T value;
        bool await_ready() const noexcept {
            return !st || st->closed || st->dropped || Mode == EXACT_STREAM_LATEST || st->credits > 0;
        }
        std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, PromiseBase *p) {
            st->waiter_parent = p;
            st->waiter = h;
            return std::noop_coroutine();
        }
        Result<void> await_resume() {
            if (!st || st->closed || st->dropped) {
                return Error::code("E_CLOSED", "stream closed");
            }
            exact_call *call = exact_call_find_(st->rt, st->call_id);
            if (!call) {
                st->dropped = true;
                return Error::code("E_CLOSED", "stream closed");
            }
            if (Mode == EXACT_STREAM_EVERY && st->credits > 0) st->credits--;
            stream_emit_value_(call, value);
            return Result<void>::ok();
        }
    };

    SendAwaitable send(T value) const { return SendAwaitable{ st_, std::move(value) }; }
    void close() const noexcept { if (st_) st_->close_now(); }
};

inline StreamState *open_stream_state(exact_call *call, int mode) {
    uint32_t cap = (mode == EXACT_STREAM_EVERY) ? 64u : 1u;
    exact_stream_open(call, mode, cap);
    auto *st = new StreamState();
    st->rt = call->rt;
    st->call_id = call->id;
    st->mode = mode;
    st->credits = cap;
    st->total_refs = 2; /* 1 for driver coroutine, 1 for exact_stream_on_demand */
    exact_stream_on_demand(call, &StreamState::on_demand, &StreamState::on_drop, st);
    return st;
}

inline void run_stream_task(exact_call *call, Task<void> task, StreamState *st) {
    st->driver_task = std::move(task);
    auto &p = st->driver_task.raw_handle().promise();
    p.rt = call->rt;
    p.call_id = call->id;
    p.on_done = &StreamState::on_driver_done;
    p.done_ctx = st;
    st->driver_task.raw_handle().resume();
}

} /* namespace detail */

template <class T> using Stream = detail::StreamHandle<T, EXACT_STREAM_LATEST>;
template <class T> using EveryStream = detail::StreamHandle<T, EXACT_STREAM_EVERY>;

/* --- Resource waking / refresh (`exact::refresh*`) --- */
inline void refresh(std::string_view source) noexcept {
    if (exact_runtime *rt = detail::active_rt_slot()) {
        std::string s(source);
        exact_refresh(rt, s.c_str());
    }
}

inline void refresh_all() noexcept {
    if (exact_runtime *rt = detail::active_rt_slot()) exact_refresh_all(rt);
}

inline void refresh_many(const std::vector<std::string> &sources) {
    exact_runtime *rt = detail::active_rt_slot();
    if (!rt) return;
    std::vector<const char *> ptrs;
    ptrs.reserve(sources.size());
    for (const auto &s : sources) ptrs.push_back(s.c_str());
    exact_refresh_many(rt, ptrs.empty() ? nullptr : ptrs.data(), ptrs.size());
}

class Refresher {
    exact_runtime *rt_ = nullptr;
public:
    explicit Refresher(exact_runtime *rt) noexcept : rt_(rt) {}
    void refresh(std::string_view source) const {
        if (!rt_) return;
        std::string s(source);
        exact_refresh(rt_, s.c_str());
    }
    void refresh_all() const noexcept {
        if (rt_) exact_refresh_all(rt_);
    }
};

inline Refresher refresher() noexcept { return Refresher(detail::active_rt_slot()); }

} /* namespace exact */

#endif /* EXACT_SERVICES_HPP */
