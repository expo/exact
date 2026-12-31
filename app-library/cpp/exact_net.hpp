/* C++20 streaming HTTP, incremental/file uploads, direct file downloads, background transfers,
 * and WebSockets over the single C `exact_net.h` interface (LLP 1279 step 5b / step 6d).
 * Included automatically by `exact_app.hpp`. */
#ifndef EXACT_NET_HPP
#define EXACT_NET_HPP

namespace exact {

namespace http {

struct Progress {
    bool upload = false;
    uint64_t bytes_done = 0;
    std::optional<uint64_t> bytes_total;
};

struct SavedFile {
    uint16_t status = 0;
    std::vector<Header> headers;
    uint64_t bytes_written = 0;
};

namespace detail_net {

inline std::vector<Header> copy_headers(const exact_header *hdrs, size_t n) {
    std::vector<Header> out;
    out.reserve(n);
    for (size_t i = 0; i < n; i++) {
        out.push_back(Header{
            std::string(hdrs[i].name.data, hdrs[i].name.len),
            std::string(hdrs[i].value.data, hdrs[i].value.len),
        });
    }
    return out;
}

inline Error http_error_to_err(const exact_http_error *e) {
    return Error::code("E_NETWORK", exact::detail::from_exact_str(e->message));
}

struct BodyChannelState {
    size_t refs = 1;
    exact_runtime *rt = nullptr;
    uint64_t req_id = 0;
    bool attached = false;
    bool sender_closed = false;
    bool closed = false;
    bool want_credit = false;
    exact::detail::Queue<std::vector<uint8_t>> pending;
    std::coroutine_handle<> send_waiter{};
    exact::detail::PromiseBase *send_parent = nullptr;

    void retain() noexcept { refs++; }
    void release() noexcept { if (--refs == 0) delete this; }

    void flush_if_ready() {
        if (!attached || closed || !want_credit) return;
        if (!pending.empty()) {
            auto chunk = pending.pop();
            want_credit = false;
            exact_http_body_chunk(rt, req_id, chunk.data(), chunk.size(), true, false);
            if (send_waiter) {
                auto h = send_waiter;
                send_waiter = nullptr;
                send_parent = nullptr;
                h.resume();
            }
            return;
        }
        if (sender_closed) {
            want_credit = false;
            closed = true;
            exact_http_body_chunk(rt, req_id, nullptr, 0u, false, true);
        }
    }
    void on_want(exact_runtime *r, uint64_t id) {
        rt = r;
        req_id = id;
        attached = true;
        want_credit = true;
        flush_if_ready();
    }
    void on_abort() {
        closed = true;
        if (send_waiter) {
            auto h = send_waiter;
            send_waiter = nullptr;
            send_parent = nullptr;
            h.resume();
        }
    }
};

struct StreamState {
    size_t refs = 2; /* 1 for StreamReply / collector, 1 for C callbacks */
    exact_runtime *rt = nullptr;
    uint64_t req_id = 0;
    bool finished = false;
    bool head_ready = false;
    uint16_t status = 0;
    std::vector<Header> headers;
    uint64_t bytes_written = 0;
    std::optional<Error> error;
    exact::detail::Queue<std::vector<uint8_t>> chunks;
    BodyChannelState *body_chan = nullptr;
    bool collect_whole = false;
    bool save_file = false;
    bool unwrap_error = true;
    exact::detail::PromiseBase *waiter_parent = nullptr;
    std::coroutine_handle<> waiter{};
    std::optional<Result<Reply>> *reply_out = nullptr;
    std::vector<uint8_t> collected_body;

    ~StreamState() noexcept {
        if (body_chan) {
            body_chan->on_abort();
            body_chan->release();
        }
    }
    void release() noexcept { if (--refs == 0) delete this; }

    void wake_waiter() {
        if (!waiter) return;
        auto h = waiter;
        auto *p = waiter_parent;
        waiter = nullptr;
        waiter_parent = nullptr;
        if (error) {
            if (unwrap_error && p) {
                p->error = std::move(*error);
                error.reset();
                auto next = p->complete_or_propagate();
                if (next && next != std::noop_coroutine()) next.resume();
                return;
            }
            if (reply_out) {
                *reply_out = Result<Reply>::err(std::move(*error));
                error.reset();
            }
            h.resume();
            return;
        }
        if (collect_whole && reply_out) {
            Reply rep;
            rep.status = status;
            rep.headers = std::move(headers);
            rep.body = std::move(collected_body);
            *reply_out = Result<Reply>::ok(std::move(rep));
        }
        h.resume();
    }

    static void on_head(
        exact_call *, uint64_t req_id, uint16_t status,
        const exact_header *hdrs, size_t hcount, void *ud
    ) {
        auto *st = static_cast<StreamState *>(ud);
        st->req_id = req_id;
        st->status = status;
        st->headers = copy_headers(hdrs, hcount);
        st->head_ready = true;
        if (st->collect_whole) {
            exact_http_read(st->rt, req_id);
        } else if (!st->save_file) {
            st->wake_waiter();
        }
    }
    static void on_chunk(
        exact_call *, uint64_t req_id, exact_bytes chunk, bool done, void *ud
    ) {
        auto *st = static_cast<StreamState *>(ud);
        if (st->collect_whole) {
            if (chunk.length > 0 && chunk.data) {
                size_t old = st->collected_body.size();
                st->collected_body.resize(old + chunk.length);
                memcpy(st->collected_body.data() + old, chunk.data, chunk.length);
            }
            if (done) {
                st->finished = true;
                st->wake_waiter();
                st->release();
            } else {
                exact_http_read(st->rt, req_id);
            }
            return;
        }
        if (chunk.length > 0 && chunk.data) {
            st->chunks.push(std::vector<uint8_t>(chunk.data, chunk.data + chunk.length));
        }
        if (done) st->finished = true;
        st->wake_waiter();
        if (done) st->release();
    }
    static void on_body_want(exact_call *, uint64_t req_id, size_t, void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        if (st->body_chan) st->body_chan->on_want(st->rt, req_id);
    }
    static void on_file_done(exact_call *, uint64_t, uint64_t written, void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        st->bytes_written = written;
        st->finished = true;
        st->wake_waiter();
        st->release();
    }
    static void on_failed(exact_call *, uint64_t, const exact_http_error *err, void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        st->error = http_error_to_err(err);
        st->finished = true;
        if (st->body_chan) st->body_chan->on_abort();
        st->wake_waiter();
        st->release();
    }
    static void on_drop(void *ud) {
        auto *st = static_cast<StreamState *>(ud);
        st->finished = true;
        if (st->body_chan) st->body_chan->on_abort();
        st->release();
    }
};

} /* namespace detail_net */

class BodySender {
    detail_net::BodyChannelState *st_ = nullptr;
public:
    BodySender() noexcept = default;
    explicit BodySender(detail_net::BodyChannelState *st) noexcept : st_(st) {}
    BodySender(const BodySender &) = delete;
    BodySender &operator=(const BodySender &) = delete;
    BodySender(BodySender &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    BodySender &operator=(BodySender &&o) noexcept {
        if (this != &o) { close(); st_ = std::exchange(o.st_, nullptr); }
        return *this;
    }
    ~BodySender() noexcept { close(); }

    struct SendAwaitable {
        detail_net::BodyChannelState *st;
        std::vector<uint8_t> chunk;
        bool await_ready() const noexcept {
            return !st || st->closed || st->sender_closed;
        }
        std::coroutine_handle<> await_suspend(
            std::coroutine_handle<> h, exact::detail::PromiseBase *p
        ) {
            st->pending.push(std::move(chunk));
            if (st->attached && st->want_credit) {
                st->flush_if_ready();
                return h;
            }
            st->send_waiter = h;
            st->send_parent = p;
            return std::noop_coroutine();
        }
        Result<void> await_resume() {
            if (!st || st->closed) return Error::code("E_CLOSED", "upload stream closed");
            return Result<void>::ok();
        }
    };

    SendAwaitable send(std::vector<uint8_t> bytes) const {
        return SendAwaitable{ st_, std::move(bytes) };
    }
    SendAwaitable send(std::string_view text) const {
        std::vector<uint8_t> bytes(
            reinterpret_cast<const uint8_t *>(text.data()),
            reinterpret_cast<const uint8_t *>(text.data()) + text.size());
        return SendAwaitable{ st_, std::move(bytes) };
    }
    void close() noexcept {
        if (!st_) return;
        auto *st = std::exchange(st_, nullptr);
        st->sender_closed = true;
        st->flush_if_ready();
        st->release();
    }
};

class BodyStream {
    detail_net::BodyChannelState *st_ = nullptr;
    friend class Request;
public:
    BodyStream() noexcept = default;
    explicit BodyStream(detail_net::BodyChannelState *st) noexcept : st_(st) {}
    BodyStream(const BodyStream &) = delete;
    BodyStream &operator=(const BodyStream &) = delete;
    BodyStream(BodyStream &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    BodyStream &operator=(BodyStream &&o) noexcept {
        if (this != &o) {
            if (st_) st_->release();
            st_ = std::exchange(o.st_, nullptr);
        }
        return *this;
    }
    ~BodyStream() noexcept { if (st_) st_->release(); }
    detail_net::BodyChannelState *release_state() noexcept { return std::exchange(st_, nullptr); }
};

inline std::pair<BodySender, BodyStream> body_channel() {
    auto *st = new detail_net::BodyChannelState();
    st->refs = 2;
    return { BodySender(st), BodyStream(st) };
}

class StreamReply {
    detail_net::StreamState *st_ = nullptr;
public:
    uint16_t status = 0;
    std::vector<Header> headers;

    StreamReply() noexcept = default;
    explicit StreamReply(detail_net::StreamState *st) noexcept
        : st_(st), status(st->status), headers(st->headers) {}
    StreamReply(const StreamReply &) = delete;
    StreamReply &operator=(const StreamReply &) = delete;
    StreamReply(StreamReply &&o) noexcept
        : st_(std::exchange(o.st_, nullptr)), status(o.status), headers(std::move(o.headers)) {}
    StreamReply &operator=(StreamReply &&o) noexcept {
        if (this != &o) {
            cancel();
            st_ = std::exchange(o.st_, nullptr);
            status = o.status;
            headers = std::move(o.headers);
        }
        return *this;
    }
    ~StreamReply() noexcept { cancel(); }

    std::optional<std::string_view> header(std::string_view name) const noexcept {
        for (const auto &h : headers) {
            if (h.name.size() != name.size()) continue;
            bool eq = true;
            for (size_t i = 0; i < name.size(); i++) {
                char a = h.name[i], b = name[i];
                if (a >= 'A' && a <= 'Z') a = static_cast<char>(a - 'A' + 'a');
                if (b >= 'A' && b <= 'Z') b = static_cast<char>(b - 'A' + 'a');
                if (a != b) { eq = false; break; }
            }
            if (eq) return std::string_view(h.value);
        }
        return std::nullopt;
    }

    void cancel() noexcept {
        if (!st_) return;
        auto *st = std::exchange(st_, nullptr);
        if (!st->finished && st->rt && st->req_id) {
            exact_http_cancel(st->rt, st->req_id);
        }
        st->release();
    }

    struct ChunkAwaitable {
        detail_net::StreamState *st;
        bool await_ready() const noexcept {
            return !st || !st->chunks.empty() || st->finished;
        }
        std::coroutine_handle<> await_suspend(
            std::coroutine_handle<> h, exact::detail::PromiseBase *p
        ) {
            st->unwrap_error = true;
            st->waiter_parent = p;
            st->waiter = h;
            exact_http_read(st->rt, st->req_id);
            return std::noop_coroutine();
        }
        std::optional<std::vector<uint8_t>> await_resume() {
            if (!st || st->chunks.empty()) return std::nullopt;
            return st->chunks.pop();
        }
    };

    ChunkAwaitable chunk() noexcept { return ChunkAwaitable{ st_ }; }
};

inline Request &&Request::body_stream(BodyStream stream) && {
    if (body_stream_) body_stream_->release();
    body_stream_ = stream.release_state();
    body_kind_ = EXACT_HTTP_BODY_STREAM;
    has_body_ = false;
    return std::move(*this);
}

inline Request::~Request() noexcept {
    if (body_stream_) body_stream_->release();
}

namespace detail_net {
inline uint64_t start_stream(
    exact_runtime *rt, uint64_t call_id, const Request &req, int response_kind,
    const char *save_path, StreamState *st
) {
    exact_http_req creq = exact_http_request(req.method_.c_str(), req.url_.c_str());
    for (const auto &hdr : req.headers_) {
        exact_http_header_str(
            &creq, exact::detail::to_exact_str(hdr.name), exact::detail::to_exact_str(hdr.value));
    }
    if (req.has_timeout_) {
        if (req.timeout_ms_ == 0) exact_http_no_timeout(&creq);
        else exact_http_timeout_ms(&creq, req.timeout_ms_);
    }
    exact_http_open_opts opts{};
    opts.body_kind = req.body_kind_;
    if (req.body_kind_ == EXACT_HTTP_BODY_BYTES && req.has_body_) {
        opts.body_data = req.body_.data();
        opts.body_len = req.body_.size();
    } else if (req.body_kind_ == EXACT_HTTP_BODY_FILE) {
        opts.body_file_path = req.body_file_path_.c_str();
        opts.body_file_start = req.body_file_start_;
        opts.has_body_file_len = req.has_body_file_len_;
        opts.body_file_len = req.body_file_len_;
    }
    opts.response_kind = response_kind;
    opts.save_file_path = save_path;
    opts.report_progress = false;

    exact_http_stream_cbs cbs{};
    cbs.on_head = &StreamState::on_head;
    cbs.on_chunk = &StreamState::on_chunk;
    cbs.on_body_want = &StreamState::on_body_want;
    cbs.on_file_done = &StreamState::on_file_done;
    cbs.on_failed = &StreamState::on_failed;
    cbs.on_drop = &StreamState::on_drop;

    st->rt = rt;
    uint64_t req_id = exact_http_open(rt, call_id, &creq, &opts, &cbs, st);
    st->req_id = req_id;
    exact_http_req_free(&creq);
    return req_id;
}
} /* namespace detail_net */

struct HttpAwaitable {
    struct WholeSlot {
        int refs = 2;
        bool active = true;
        bool unwrap_error = true;
        exact::detail::PromiseBase *parent = nullptr;
        std::coroutine_handle<> caller{};
        std::optional<Result<Reply>> *outcome = nullptr;
        void release() noexcept { if (--refs == 0) delete this; }
    };
    Request req;
    bool unwrap_error = true;
    WholeSlot *slot = nullptr;
    detail_net::StreamState *stream_st = nullptr;
    std::optional<Result<Reply>> outcome{};

    HttpAwaitable(Request r, bool unwrap) noexcept : req(std::move(r)), unwrap_error(unwrap) {}
    HttpAwaitable(const HttpAwaitable &) = delete;
    HttpAwaitable(HttpAwaitable &&o) noexcept
        : req(std::move(o.req)), unwrap_error(o.unwrap_error),
          slot(std::exchange(o.slot, nullptr)),
          stream_st(std::exchange(o.stream_st, nullptr)),
          outcome(std::move(o.outcome)) {
        if (slot) slot->outcome = &outcome;
        if (stream_st) stream_st->reply_out = &outcome;
    }
    ~HttpAwaitable() noexcept {
        if (slot) {
            slot->active = false;
            slot->release();
            slot = nullptr;
        }
        if (stream_st) {
            stream_st->waiter = nullptr;
            stream_st->reply_out = nullptr;
            if (!stream_st->finished && stream_st->rt && stream_st->req_id) {
                exact_http_cancel(stream_st->rt, stream_st->req_id);
            }
            stream_st->release();
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        if (req.build_err_) {
            outcome = Result<Reply>::err(*req.build_err_);
            if (unwrap_error) {
                p->error = req.build_err_;
                return p->complete_or_propagate();
            }
            return h;
        }
        if (req.body_kind_ == EXACT_HTTP_BODY_STREAM || req.body_kind_ == EXACT_HTTP_BODY_FILE) {
            auto *st = new detail_net::StreamState();
            st->collect_whole = true;
            st->unwrap_error = unwrap_error;
            st->waiter_parent = p;
            st->waiter = h;
            st->reply_out = &outcome;
            st->body_chan = std::exchange(req.body_stream_, nullptr);
            stream_st = st;
            detail_net::start_stream(p->rt, p->call_id, req, EXACT_HTTP_RESPONSE_STREAM, nullptr, st);
            return std::noop_coroutine();
        }
        exact_http_req creq = exact_http_request(req.method_.c_str(), req.url_.c_str());
        for (const auto &hdr : req.headers_) {
            exact_http_header_str(
                &creq, exact::detail::to_exact_str(hdr.name), exact::detail::to_exact_str(hdr.value));
        }
        if (req.has_body_) exact_http_body(&creq, req.body_.data(), req.body_.size());
        if (req.has_timeout_) {
            if (req.timeout_ms_ == 0) exact_http_no_timeout(&creq);
            else exact_http_timeout_ms(&creq, req.timeout_ms_);
        }
        slot = new WholeSlot{ 2, true, unwrap_error, p, h, &outcome };
        exact_http_send_impl_(p->rt, p->call_id, &creq, &on_reply, &on_drop, slot);
        exact_http_req_free(&creq);
        return std::noop_coroutine();
    }
    static void on_reply(exact_call *, const exact_http_reply *r, void *ud) {
        auto *s = static_cast<WholeSlot *>(ud);
        if (!s->active) { s->release(); return; }
        s->active = false;
        auto *parent = s->parent;
        auto caller = s->caller;
        bool unwrap = s->unwrap_error;
        auto *out = s->outcome;
        s->release();
        if (!r->ok) {
            Error err = Error::code("E_NETWORK", exact::detail::from_exact_str(r->error));
            if (unwrap) {
                parent->error = std::move(err);
                auto next = parent->complete_or_propagate();
                if (next && next != std::noop_coroutine()) next.resume();
                return;
            }
            *out = Result<Reply>::err(std::move(err));
            caller.resume();
            return;
        }
        Reply rep;
        rep.status = r->status;
        rep.headers = detail_net::copy_headers(r->headers, r->header_count);
        if (r->body.length > 0 && r->body.data) {
            rep.body = std::vector<uint8_t>(r->body.data, r->body.data + r->body.length);
        }
        *out = Result<Reply>::ok(std::move(rep));
        caller.resume();
    }
    static void on_drop(void *ud) {
        auto *s = static_cast<WholeSlot *>(ud);
        s->active = false;
        s->release();
    }
};

struct SendAwaiter : HttpAwaitable {
    explicit SendAwaiter(Request r) noexcept : HttpAwaitable(std::move(r), true) {}
    Reply await_resume() {
        if (slot) { slot->active = false; slot->release(); slot = nullptr; }
        return outcome->take_value();
    }
};
struct TrySendAwaiter : HttpAwaitable {
    explicit TrySendAwaiter(Request r) noexcept : HttpAwaitable(std::move(r), false) {}
    Result<Reply> await_resume() {
        if (slot) { slot->active = false; slot->release(); slot = nullptr; }
        return std::move(*outcome);
    }
};

struct OpenAwaiter {
    Request req;
    detail_net::StreamState *st = nullptr;

    explicit OpenAwaiter(Request r) noexcept : req(std::move(r)) {}
    OpenAwaiter(const OpenAwaiter &) = delete;
    OpenAwaiter(OpenAwaiter &&o) noexcept
        : req(std::move(o.req)), st(std::exchange(o.st, nullptr)) {}
    ~OpenAwaiter() noexcept {
        if (st) {
            st->waiter = nullptr;
            if (!st->finished && st->rt && st->req_id) exact_http_cancel(st->rt, st->req_id);
            st->release();
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        if (req.build_err_) {
            p->error = req.build_err_;
            return p->complete_or_propagate();
        }
        st = new detail_net::StreamState();
        st->unwrap_error = true;
        st->waiter_parent = p;
        st->waiter = h;
        st->body_chan = std::exchange(req.body_stream_, nullptr);
        /* Use EXACT_SESSION so a returned StreamReply may outlive the opening call. */
        detail_net::start_stream(p->rt, EXACT_SESSION, req, EXACT_HTTP_RESPONSE_STREAM, nullptr, st);
        return std::noop_coroutine();
    }
    StreamReply await_resume() { return StreamReply(std::exchange(st, nullptr)); }
};

struct SaveToFileAwaiter {
    Request req;
    std::string path;
    detail_net::StreamState *st = nullptr;

    SaveToFileAwaiter(Request r, std::string p) noexcept : req(std::move(r)), path(std::move(p)) {}
    SaveToFileAwaiter(const SaveToFileAwaiter &) = delete;
    SaveToFileAwaiter(SaveToFileAwaiter &&o) noexcept
        : req(std::move(o.req)), path(std::move(o.path)), st(std::exchange(o.st, nullptr)) {}
    ~SaveToFileAwaiter() noexcept {
        if (st) {
            st->waiter = nullptr;
            if (!st->finished && st->rt && st->req_id) exact_http_cancel(st->rt, st->req_id);
            st->release();
        }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        if (req.build_err_) {
            p->error = req.build_err_;
            return p->complete_or_propagate();
        }
        st = new detail_net::StreamState();
        st->save_file = true;
        st->unwrap_error = true;
        st->waiter_parent = p;
        st->waiter = h;
        st->body_chan = std::exchange(req.body_stream_, nullptr);
        detail_net::start_stream(p->rt, p->call_id, req, EXACT_HTTP_RESPONSE_FILE, path.c_str(), st);
        return std::noop_coroutine();
    }
    SavedFile await_resume() {
        auto *s = std::exchange(st, nullptr);
        SavedFile out{ s->status, std::move(s->headers), s->bytes_written };
        s->release();
        return out;
    }
};

inline SendAwaiter Request::send() && { return SendAwaiter(std::move(*this)); }
inline TrySendAwaiter Request::try_send() && { return TrySendAwaiter(std::move(*this)); }
inline OpenAwaiter Request::open() && { return OpenAwaiter(std::move(*this)); }
inline SaveToFileAwaiter Request::save_to_file(std::string_view path) && {
    return SaveToFileAwaiter(std::move(*this), std::string(path));
}

/* --- Background transfers (`exact::http::background_*` / `exact::transfers::*`) --- */
enum class TransferState { Queued, Running, Completed, Failed, Cancelled };

inline TransferState parse_transfer_state(std::string_view s) noexcept {
    if (s == "completed") return TransferState::Completed;
    if (s == "running") return TransferState::Running;
    if (s == "failed") return TransferState::Failed;
    if (s == "cancelled") return TransferState::Cancelled;
    return TransferState::Queued;
}

inline const char *transfer_state_name(TransferState s) noexcept {
    switch (s) {
        case TransferState::Completed: return "completed";
        case TransferState::Running: return "running";
        case TransferState::Failed: return "failed";
        case TransferState::Cancelled: return "cancelled";
        case TransferState::Queued: return "queued";
    }
    return "queued";
}

struct TransferInfo {
    std::string id;
    std::string direction;
    std::string url;
    std::string file_path;
    TransferState state = TransferState::Queued;
    uint64_t bytes_done = 0;
    std::optional<uint64_t> bytes_total;
    std::optional<uint16_t> status;
    std::optional<std::string> error;
    std::vector<Header> headers;
    std::optional<std::string> body_b64;
};

struct TransferEvent {
    enum class Kind { Progress, Completed, Failed, Cancelled };
    Kind kind = Kind::Progress;
    std::string id;
    uint64_t bytes_done = 0;
    std::optional<uint64_t> bytes_total;
    uint16_t status = 0;
    std::string error;
    std::vector<Header> headers;
};

namespace detail_xfer {

inline TransferInfo from_c_info(const exact_transfer_info &c) {
    TransferInfo out;
    out.id = std::string(exact::detail::from_exact_str(c.id));
    out.direction = std::string(exact::detail::from_exact_str(c.direction));
    out.url = std::string(exact::detail::from_exact_str(c.url));
    out.file_path = std::string(exact::detail::from_exact_str(c.file_path));
    out.state = parse_transfer_state(exact::detail::from_exact_str(c.state));
    out.bytes_done = c.bytes_done;
    if (c.has_total) out.bytes_total = c.bytes_total;
    if (c.has_status) out.status = c.status;
    if (c.has_error) out.error = std::string(exact::detail::from_exact_str(c.error));
    out.headers = detail_net::copy_headers(c.headers, c.header_count);
    if (c.has_body_b64) out.body_b64 = std::string(exact::detail::from_exact_str(c.body_b64));
    return out;
}

struct XferSlot {
    int refs = 2;
    bool active = true;
    exact::detail::PromiseBase *parent = nullptr;
    std::coroutine_handle<> caller{};
    std::vector<uint8_t> *out = nullptr;
    void release() noexcept { if (--refs == 0) delete this; }
};

inline void xfer_on_reply_(exact_call *, const exact_transfer_reply *r, void *ud) {
    auto *s = static_cast<XferSlot *>(ud);
    if (!s->active) { s->release(); return; }
    s->active = false;
    auto *parent = s->parent;
    auto caller = s->caller;
    auto *out = s->out;
    s->release();
    if (!r->ok) {
        parent->error = Error::code(
            exact::detail::from_exact_str(r->code), exact::detail::from_exact_str(r->message));
        auto next = parent->complete_or_propagate();
        if (next && next != std::noop_coroutine()) next.resume();
        return;
    }
    if (r->value.length > 0 && r->value.data) {
        *out = std::vector<uint8_t>(r->value.data, r->value.data + r->value.length);
    }
    caller.resume();
}

inline void xfer_on_drop_(void *ud) {
    auto *s = static_cast<XferSlot *>(ud);
    s->active = false;
    s->release();
}

template <class StartFn> struct XferAwaitable {
    StartFn start;
    XferSlot *slot = nullptr;
    std::vector<uint8_t> out;

    explicit XferAwaitable(StartFn s) : start(std::move(s)) {}
    XferAwaitable(const XferAwaitable &) = delete;
    XferAwaitable(XferAwaitable &&o) noexcept
        : start(std::move(o.start)), slot(std::exchange(o.slot, nullptr)), out(std::move(o.out)) {
        if (slot) slot->out = &out;
    }
    ~XferAwaitable() noexcept {
        if (slot) { slot->active = false; slot->release(); slot = nullptr; }
    }
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        slot = new XferSlot{ 2, true, p, h, &out };
        exact_call scratch{};
        exact_call *call = exact::detail::resolve_call(p->rt, p->call_id, &scratch);
        start(call, &xfer_on_reply_, &xfer_on_drop_, slot);
        return std::noop_coroutine();
    }
    std::vector<uint8_t> await_resume() {
        if (slot) { slot->active = false; slot->release(); slot = nullptr; }
        return std::move(out);
    }
};

template <class StartFn> XferAwaitable<StartFn> make_xfer_await(StartFn fn) {
    return XferAwaitable<StartFn>(std::move(fn));
}

struct EventSubState {
    exact_runtime *rt = nullptr;
    uint64_t sub_id = 0;
    size_t refs = 2;
    bool ended = false;
    exact::detail::Queue<TransferEvent> queue;
    std::coroutine_handle<> waiter{};

    void release() noexcept { if (--refs == 0) delete this; }
    static void on_event(exact_runtime *, const exact_transfer_event *ev, void *ud) {
        auto *st = static_cast<EventSubState *>(ud);
        TransferEvent out;
        out.id = std::string(exact::detail::from_exact_str(ev->id));
        out.bytes_done = ev->bytes_done;
        if (ev->has_total) out.bytes_total = ev->bytes_total;
        if (ev->has_status) out.status = ev->status;
        if (ev->has_error) out.error = std::string(exact::detail::from_exact_str(ev->error));
        out.headers = detail_net::copy_headers(ev->headers, ev->header_count);
        if (ev->kind == EXACT_TRANSFER_EVENT_COMPLETED) out.kind = TransferEvent::Kind::Completed;
        else if (ev->kind == EXACT_TRANSFER_EVENT_FAILED) out.kind = TransferEvent::Kind::Failed;
        else if (ev->kind == EXACT_TRANSFER_EVENT_CANCELLED) out.kind = TransferEvent::Kind::Cancelled;
        else out.kind = TransferEvent::Kind::Progress;
        st->queue.push(std::move(out));
        if (st->waiter) {
            auto h = st->waiter;
            st->waiter = nullptr;
            h.resume();
        }
    }
    static void on_drop(void *ud) {
        auto *st = static_cast<EventSubState *>(ud);
        st->ended = true;
        if (st->waiter) {
            auto h = st->waiter;
            st->waiter = nullptr;
            h.resume();
        }
        st->release();
    }
};

} /* namespace detail_xfer */

class TransferEvents {
    detail_xfer::EventSubState *st_ = nullptr;
public:
    TransferEvents() noexcept = default;
    explicit TransferEvents(detail_xfer::EventSubState *st) noexcept : st_(st) {}
    TransferEvents(const TransferEvents &) = delete;
    TransferEvents &operator=(const TransferEvents &) = delete;
    TransferEvents(TransferEvents &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    TransferEvents &operator=(TransferEvents &&o) noexcept {
        if (this != &o) { close(); st_ = std::exchange(o.st_, nullptr); }
        return *this;
    }
    ~TransferEvents() noexcept { close(); }

    void close() noexcept {
        if (!st_) return;
        auto *st = std::exchange(st_, nullptr);
        if (!st->ended && st->rt && st->sub_id) exact_transfer_off_event(st->rt, st->sub_id);
        st->release();
    }

    struct NextAwaitable {
        detail_xfer::EventSubState *st;
        bool await_ready() const noexcept { return !st || !st->queue.empty() || st->ended; }
        std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *) {
            st->waiter = h;
            return std::noop_coroutine();
        }
        std::optional<TransferEvent> await_resume() {
            if (!st || st->queue.empty()) return std::nullopt;
            return st->queue.pop();
        }
    };
    NextAwaitable next() noexcept { return NextAwaitable{ st_ }; }
};

inline TransferEvents transfer_events() {
    exact_runtime *rt = exact::detail::active_rt_slot();
    auto *st = new detail_xfer::EventSubState();
    st->rt = rt;
    if (rt) {
        st->sub_id = exact_transfer_on_event(
            rt, &detail_xfer::EventSubState::on_event, &detail_xfer::EventSubState::on_drop, st);
    } else {
        st->ended = true;
        st->refs = 1;
    }
    return TransferEvents(st);
}

class TransferBuilder {
    bool is_upload_ = false;
    std::string id_;
    std::string method_;
    std::string url_;
    std::string file_path_;
    std::vector<Header> headers_;
public:
    TransferBuilder(bool upload, std::string url, std::string path)
        : is_upload_(upload), method_(upload ? "PUT" : "GET"),
          url_(std::move(url)), file_path_(std::move(path)) {}

    TransferBuilder &&id(std::string_view v) && { id_ = std::string(v); return std::move(*this); }
    TransferBuilder &&method(std::string_view v) && { method_ = std::string(v); return std::move(*this); }
    TransferBuilder &&header(std::string_view k, std::string_view v) && {
        headers_.push_back(Header{ std::string(k), std::string(v) });
        return std::move(*this);
    }

    Task<TransferInfo> start() && {
        auto self = std::move(*this);
        auto raw = co_await detail_xfer::make_xfer_await(
            [self = std::move(self)](exact_call *c, exact_transfer_cb cb, exact_drop_cb dr, void *ud) {
                std::vector<exact_header> ch;
                ch.reserve(self.headers_.size());
                for (const auto &h : self.headers_) {
                    ch.push_back(exact_header{
                        exact::detail::to_exact_str(h.name),
                        exact::detail::to_exact_str(h.value),
                    });
                }
                const exact_header *hp = ch.empty() ? nullptr : ch.data();
                if (self.is_upload_) {
                    exact_transfer_start_upload(
                        c, self.id_.c_str(), self.method_.c_str(), self.url_.c_str(),
                        hp, ch.size(), self.file_path_.c_str(), cb, dr, ud);
                } else {
                    exact_transfer_start_download(
                        c, self.id_.c_str(), self.method_.c_str(), self.url_.c_str(),
                        hp, ch.size(), self.file_path_.c_str(), cb, dr, ud);
                }
            });
        exact_val_r r{ raw.data(), raw.size(), 0u };
        exact_transfer_info cinfo{};
        if (!exact_transfer_decode_info(exact::detail::active_rt_slot(), &r, &cinfo)) {
            co_return Error::code("E_PROTOCOL", "invalid transfer info");
        }
        co_return detail_xfer::from_c_info(cinfo);
    }
};

inline TransferBuilder background_download(std::string_view url, std::string_view path) {
    return TransferBuilder(false, std::string(url), std::string(path));
}

inline TransferBuilder background_upload(std::string_view url, std::string_view path) {
    return TransferBuilder(true, std::string(url), std::string(path));
}

inline Task<std::optional<TransferInfo>> background_transfer(std::string_view id) {
    std::string tid(id);
    auto raw = co_await detail_xfer::make_xfer_await(
        [tid = std::move(tid)](exact_call *c, exact_transfer_cb cb, exact_drop_cb dr, void *ud) {
            exact_transfer_status(c, tid.c_str(), cb, dr, ud);
        });
    bool found = false;
    exact_transfer_info cinfo{};
    exact_bytes eb{ raw.empty() ? nullptr : raw.data(), raw.size() };
    if (!exact_transfer_decode_opt_info(exact::detail::active_rt_slot(), eb, &found, &cinfo)) {
        co_return Error::code("E_PROTOCOL", "invalid transfer status");
    }
    if (!found) co_return std::nullopt;
    co_return detail_xfer::from_c_info(cinfo);
}

inline Task<std::vector<TransferInfo>> background_transfers() {
    auto raw = co_await detail_xfer::make_xfer_await(
        [](exact_call *c, exact_transfer_cb cb, exact_drop_cb dr, void *ud) {
            exact_transfer_list(c, cb, dr, ud);
        });
    exact_val_r r{ raw.data(), raw.size(), 0u };
    uint32_t n = 0u;
    std::vector<TransferInfo> out;
    if (!exact_val_r_list(&r, &n)) co_return Error::code("E_PROTOCOL", "invalid transfer list");
    out.reserve(n);
    for (uint32_t i = 0u; i < n; i++) {
        exact_transfer_info cinfo{};
        if (!exact_transfer_decode_info(exact::detail::active_rt_slot(), &r, &cinfo)) {
            co_return Error::code("E_PROTOCOL", "invalid transfer entry");
        }
        out.push_back(detail_xfer::from_c_info(cinfo));
    }
    co_return out;
}

inline Task<bool> cancel_background_transfer(std::string_view id) {
    std::string tid(id);
    auto raw = co_await detail_xfer::make_xfer_await(
        [tid = std::move(tid)](exact_call *c, exact_transfer_cb cb, exact_drop_cb dr, void *ud) {
            exact_transfer_cancel(c, tid.c_str(), cb, dr, ud);
        });
    exact_val_r r{ raw.data(), raw.size(), 0u };
    bool ok = false;
    if (!exact_val_r_bool(&r, &ok)) co_return Error::code("E_PROTOCOL", "invalid cancel reply");
    co_return ok;
}

inline Task<bool> forget_background_transfer(std::string_view id) {
    std::string tid(id);
    auto raw = co_await detail_xfer::make_xfer_await(
        [tid = std::move(tid)](exact_call *c, exact_transfer_cb cb, exact_drop_cb dr, void *ud) {
            exact_transfer_forget_cb(c, tid.c_str(), cb, dr, ud);
        });
    exact_val_r r{ raw.data(), raw.size(), 0u };
    bool ok = false;
    if (!exact_val_r_bool(&r, &ok)) co_return Error::code("E_PROTOCOL", "invalid forget reply");
    co_return ok;
}

} /* namespace http */

namespace transfers {
using http::TransferEvent;
using http::TransferEvents;
using http::TransferInfo;
using http::TransferState;
using http::background_download;
using http::background_transfer;
using http::background_transfers;
using http::background_upload;
using http::cancel_background_transfer;
using http::forget_background_transfer;
using http::transfer_events;
} /* namespace transfers */

/* --- WebSockets (`exact::socket::*`) --- */
namespace socket {

struct Message {
    bool is_binary = false;
    std::string text;
    std::vector<uint8_t> bytes;
};

struct ClosedInfo {
    uint16_t code = 1000;
    std::string reason;
    bool clean = true;
};

namespace detail_ws {

struct WsState {
    size_t refs = 2; /* 1 for Socket / ConnectAwaiter, 1 for C callbacks */
    exact_runtime *rt = nullptr;
    uint64_t sock_id = 0;
    bool opened = false;
    bool closed = false;
    std::string protocol;
    std::vector<http::Header> headers;
    ClosedInfo closed_info;
    std::optional<Error> error;
    exact::detail::Queue<Message> msgs;

    exact::detail::PromiseBase *open_parent = nullptr;
    std::coroutine_handle<> open_waiter{};
    bool open_unwrap = true;

    exact::detail::PromiseBase *recv_parent = nullptr;
    std::coroutine_handle<> recv_waiter{};

    uint64_t send_seq = 0;
    bool send_ok = true;
    std::string send_reason;
    exact::detail::PromiseBase *send_parent = nullptr;
    std::coroutine_handle<> send_waiter{};

    exact::detail::PromiseBase *close_parent = nullptr;
    std::coroutine_handle<> close_waiter{};

    void release() noexcept { if (--refs == 0) delete this; }

    void wake_open() {
        if (!open_waiter) return;
        auto h = open_waiter;
        auto *p = open_parent;
        open_waiter = nullptr;
        open_parent = nullptr;
        if (error && open_unwrap && p) {
            p->error = std::move(*error);
            error.reset();
            auto next = p->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        h.resume();
    }
    void wake_recv() {
        if (!recv_waiter) return;
        auto h = recv_waiter;
        auto *p = recv_parent;
        recv_waiter = nullptr;
        recv_parent = nullptr;
        if (msgs.empty() && error && p) {
            p->error = std::move(*error);
            error.reset();
            auto next = p->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        h.resume();
    }
    void wake_send() {
        if (!send_waiter) return;
        auto h = send_waiter;
        auto *p = send_parent;
        send_waiter = nullptr;
        send_parent = nullptr;
        if (!send_ok && p) {
            p->error = Error::code("E_NETWORK", send_reason);
            auto next = p->complete_or_propagate();
            if (next && next != std::noop_coroutine()) next.resume();
            return;
        }
        h.resume();
    }
    void wake_close() {
        if (!close_waiter) return;
        auto h = close_waiter;
        close_waiter = nullptr;
        close_parent = nullptr;
        h.resume();
    }

    static void on_open(
        exact_runtime *, uint64_t, exact_str proto,
        const exact_header *hdrs, size_t hcount, void *ud
    ) {
        auto *st = static_cast<WsState *>(ud);
        st->opened = true;
        st->protocol = std::string(exact::detail::from_exact_str(proto));
        st->headers = http::detail_net::copy_headers(hdrs, hcount);
        st->wake_open();
    }
    static void on_message(
        exact_runtime *, uint64_t, int kind, exact_bytes payload, void *ud
    ) {
        auto *st = static_cast<WsState *>(ud);
        Message m;
        if (kind == EXACT_WS_BINARY) {
            m.is_binary = true;
            if (payload.length > 0 && payload.data) {
                m.bytes = std::vector<uint8_t>(payload.data, payload.data + payload.length);
            }
        } else {
            m.is_binary = false;
            if (payload.length > 0 && payload.data) {
                m.text.assign(reinterpret_cast<const char *>(payload.data), payload.length);
            }
        }
        st->msgs.push(std::move(m));
        st->wake_recv();
    }
    static void on_sent(
        exact_runtime *, uint64_t, uint64_t seq, bool ok, exact_str reason, void *ud
    ) {
        auto *st = static_cast<WsState *>(ud);
        if (seq == st->send_seq) {
            st->send_ok = ok;
            st->send_reason = std::string(exact::detail::from_exact_str(reason));
            st->wake_send();
        }
    }
    static void on_closed(
        exact_runtime *, uint64_t, uint16_t code, exact_str reason, bool clean, void *ud
    ) {
        auto *st = static_cast<WsState *>(ud);
        st->closed = true;
        st->closed_info = ClosedInfo{
            code, std::string(exact::detail::from_exact_str(reason)), clean
        };
        st->wake_open();
        st->wake_recv();
        st->wake_send();
        st->wake_close();
        st->release();
    }
    static void on_failed(
        exact_runtime *, uint64_t, const exact_ws_error *err, void *ud
    ) {
        auto *st = static_cast<WsState *>(ud);
        st->closed = true;
        st->error = Error::code("E_NETWORK", exact::detail::from_exact_str(err->message));
        st->send_ok = false;
        st->send_reason = std::string(exact::detail::from_exact_str(err->message));
        st->wake_open();
        st->wake_recv();
        st->wake_send();
        st->wake_close();
        st->release();
    }
    static void on_drop(void *ud) {
        auto *st = static_cast<WsState *>(ud);
        st->closed = true;
        st->wake_open();
        st->wake_recv();
        st->wake_send();
        st->wake_close();
        st->release();
    }
};

} /* namespace detail_ws */

class Socket {
    detail_ws::WsState *st_ = nullptr;
public:
    Socket() noexcept = default;
    explicit Socket(detail_ws::WsState *st) noexcept : st_(st) {}
    Socket(const Socket &) = delete;
    Socket &operator=(const Socket &) = delete;
    Socket(Socket &&o) noexcept : st_(std::exchange(o.st_, nullptr)) {}
    Socket &operator=(Socket &&o) noexcept {
        if (this != &o) { drop_now(); st_ = std::exchange(o.st_, nullptr); }
        return *this;
    }
    ~Socket() noexcept { drop_now(); }

    const std::string &protocol() const noexcept { return st_->protocol; }
    const std::vector<http::Header> &headers() const noexcept { return st_->headers; }

    void drop_now() noexcept {
        if (!st_) return;
        auto *st = std::exchange(st_, nullptr);
        if (!st->closed && st->rt && st->sock_id) exact_ws_drop(st->rt, st->sock_id);
        st->release();
    }

    struct RecvAwaitable {
        detail_ws::WsState *st;
        bool await_ready() const noexcept { return !st || !st->msgs.empty() || st->closed; }
        std::coroutine_handle<> await_suspend(
            std::coroutine_handle<> h, exact::detail::PromiseBase *p
        ) {
            st->recv_parent = p;
            st->recv_waiter = h;
            exact_ws_read(st->rt, st->sock_id, 1u);
            return std::noop_coroutine();
        }
        std::optional<Message> await_resume() {
            if (!st || st->msgs.empty()) return std::nullopt;
            return st->msgs.pop();
        }
    };
    RecvAwaitable recv() const noexcept { return RecvAwaitable{ st_ }; }

    struct SendAwaitable {
        detail_ws::WsState *st;
        int kind;
        std::vector<uint8_t> payload;
        bool await_ready() const noexcept { return false; }
        std::coroutine_handle<> await_suspend(
            std::coroutine_handle<> h, exact::detail::PromiseBase *p
        ) {
            if (!st || st->closed) {
                p->error = Error::code("E_CLOSED", "websocket closed");
                return p->complete_or_propagate();
            }
            st->send_parent = p;
            st->send_waiter = h;
            st->send_seq = exact_ws_send(
                st->rt, st->sock_id, kind, payload.data(), payload.size());
            return std::noop_coroutine();
        }
        void await_resume() const noexcept {}
    };

    SendAwaitable send_text(std::string_view text) const {
        std::vector<uint8_t> bytes(
            reinterpret_cast<const uint8_t *>(text.data()),
            reinterpret_cast<const uint8_t *>(text.data()) + text.size());
        return SendAwaitable{ st_, EXACT_WS_TEXT, std::move(bytes) };
    }
    SendAwaitable send_binary(const std::vector<uint8_t> &bytes) const {
        return SendAwaitable{ st_, EXACT_WS_BINARY, bytes };
    }

    struct CloseAwaitable {
        detail_ws::WsState *st;
        uint16_t code;
        std::string reason;
        bool await_ready() const noexcept { return !st || st->closed; }
        std::coroutine_handle<> await_suspend(
            std::coroutine_handle<> h, exact::detail::PromiseBase *p
        ) {
            st->close_parent = p;
            st->close_waiter = h;
            exact_ws_close(st->rt, st->sock_id, code, reason.c_str());
            return std::noop_coroutine();
        }
        ClosedInfo await_resume() {
            return st ? st->closed_info : ClosedInfo{ code, reason, true };
        }
    };
    CloseAwaitable close(uint16_t code = 1000, std::string_view reason = "") const {
        return CloseAwaitable{ st_, code, std::string(reason) };
    }
};

struct TryConnectAwaiter;

class ConnectBuilder {
    std::string url_;
    std::vector<http::Header> headers_;
    std::vector<std::string> protocols_;
    bool unwrap_error_ = true;
    detail_ws::WsState *st_ = nullptr;
    friend struct TryConnectAwaiter;
public:
    explicit ConnectBuilder(std::string url) : url_(std::move(url)) {}
    ConnectBuilder(const ConnectBuilder &) = delete;
    ConnectBuilder(ConnectBuilder &&o) noexcept
        : url_(std::move(o.url_)), headers_(std::move(o.headers_)),
          protocols_(std::move(o.protocols_)), unwrap_error_(o.unwrap_error_),
          st_(std::exchange(o.st_, nullptr)) {}
    ~ConnectBuilder() noexcept {
        if (st_) {
            st_->open_waiter = nullptr;
            if (!st_->closed && st_->rt && st_->sock_id) exact_ws_drop(st_->rt, st_->sock_id);
            st_->release();
        }
    }

    ConnectBuilder &&header(std::string_view k, std::string_view v) && {
        headers_.push_back(http::Header{ std::string(k), std::string(v) });
        return std::move(*this);
    }
    ConnectBuilder &&protocol(std::string_view p) && {
        protocols_.emplace_back(p);
        return std::move(*this);
    }

    TryConnectAwaiter try_connect() &&;

    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(std::coroutine_handle<> h, exact::detail::PromiseBase *p) {
        st_ = new detail_ws::WsState();
        st_->rt = p->rt;
        st_->open_parent = p;
        st_->open_waiter = h;
        st_->open_unwrap = unwrap_error_;
        std::vector<exact_header> ch;
        ch.reserve(headers_.size());
        for (const auto &hdr : headers_) {
            ch.push_back(exact_header{
                exact::detail::to_exact_str(hdr.name),
                exact::detail::to_exact_str(hdr.value),
            });
        }
        std::vector<const char *> cp;
        cp.reserve(protocols_.size());
        for (const auto &pr : protocols_) cp.push_back(pr.c_str());

        exact_ws_cbs cbs{};
        cbs.on_open = &detail_ws::WsState::on_open;
        cbs.on_message = &detail_ws::WsState::on_message;
        cbs.on_sent = &detail_ws::WsState::on_sent;
        cbs.on_closed = &detail_ws::WsState::on_closed;
        cbs.on_failed = &detail_ws::WsState::on_failed;
        cbs.on_drop = &detail_ws::WsState::on_drop;

        /* Use EXACT_SESSION so a returned Socket may outlive the opening call. */
        st_->sock_id = exact_ws_connect(
            p->rt, EXACT_SESSION, url_.c_str(),
            ch.empty() ? nullptr : ch.data(), ch.size(),
            cp.empty() ? nullptr : cp.data(), cp.size(),
            &cbs, st_);
        return std::noop_coroutine();
    }
    Socket await_resume() { return Socket(std::exchange(st_, nullptr)); }
};

struct TryConnectAwaiter {
    ConnectBuilder builder;
    bool await_ready() const noexcept { return false; }
    std::coroutine_handle<> await_suspend(
        std::coroutine_handle<> h, exact::detail::PromiseBase *p
    ) {
        builder.unwrap_error_ = false;
        return builder.await_suspend(h, p);
    }
    Result<Socket> await_resume() {
        auto *s = std::exchange(builder.st_, nullptr);
        if (!s) return Error::code("E_NETWORK", "websocket failed");
        if (s->error) {
            Error e = std::move(*s->error);
            s->release();
            return e;
        }
        return Socket(s);
    }
};

inline TryConnectAwaiter ConnectBuilder::try_connect() && {
    return TryConnectAwaiter{ std::move(*this) };
}

inline ConnectBuilder connect(std::string_view url) { return ConnectBuilder(std::string(url)); }

} /* namespace socket */

} /* namespace exact */

#endif /* EXACT_NET_HPP */
