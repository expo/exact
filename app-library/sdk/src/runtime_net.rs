use super::*;
use crate::{http, socket};

/// Maximum single outbound chunk emitted by `BodySender` so chunks stay well under the
/// WebAssembly 16 MiB turn-batch cap and keep native streaming latency low.
const MAX_UPLOAD_CHUNK: usize = 256 * 1024;

/// Maximum unacknowledged outbound WebSocket frames and bytes before `send` awaits backpressure.
const WS_MAX_IN_FLIGHT_FRAMES: usize = 64;
const WS_MAX_IN_FLIGHT_BYTES: usize = 256 * 1024;
/// Maximum adaptive incoming WebSocket credit window during continuous fast reading.
const WS_MAX_READ_CREDITS: u32 = 32;

pub(crate) struct UploadChannelState {
    pub(crate) request_id: Option<u64>,
    pub(crate) want_bytes: usize,
    pub(crate) want_waker: Option<Waker>,
    pub(crate) closed: bool,
    pub(crate) eof_sent: bool,
    pub(crate) failed: Option<String>,
}

impl Default for UploadChannelState {
    fn default() -> Self {
        Self {
            request_id: None,
            want_bytes: 0,
            want_waker: None,
            closed: false,
            eof_sent: false,
            failed: None,
        }
    }
}

pub(crate) struct HttpStreamState {
    pub(crate) call: u64,
    pub(crate) head: Option<Result<(u16, Vec<(String, String)>), String>>,
    pub(crate) head_waker: Option<Waker>,
    pub(crate) chunks: VecDeque<Vec<u8>>,
    pub(crate) done: bool,
    pub(crate) file_done: Option<u64>,
    pub(crate) file_waker: Option<Waker>,
    pub(crate) error: Option<String>,
    pub(crate) chunk_waker: Option<Waker>,
    /// True while a response chunk has already been demanded (initial open grants 1 chunk).
    pub(crate) read_in_flight: bool,
    pub(crate) upload: Option<Rc<RefCell<UploadChannelState>>>,
}

pub(crate) struct WsSocketState {
    pub(crate) opened: Option<Result<(String, Vec<(String, String)>), String>>,
    pub(crate) open_waker: Option<Waker>,
    pub(crate) messages: VecDeque<socket::Message>,
    pub(crate) recv_waker: Option<Waker>,
    /// Incoming message credits currently outstanding at the host transport.
    pub(crate) in_flight_credits: u32,
    /// Consecutive `recv()` polls that found a message ready or completed immediately, used to
    /// smoothly ramp credit from 1 (strict slow-reader bound) up to 32 (fast bulk drain).
    pub(crate) fast_streak: u32,
    pub(crate) next_send_seq: u64,
    pub(crate) pending_sends: BTreeMap<u64, usize>,
    pub(crate) pending_send_bytes: usize,
    pub(crate) send_waiters: Vec<Waker>,
    pub(crate) send_error: Option<String>,
    pub(crate) closed: Option<socket::CloseInfo>,
    pub(crate) failed: Option<String>,
    pub(crate) close_waiters: Vec<Waker>,
    pub(crate) close_sent: bool,
}

impl Default for WsSocketState {
    fn default() -> Self {
        Self {
            opened: None,
            open_waker: None,
            messages: VecDeque::new(),
            recv_waker: None,
            in_flight_credits: 0,
            fast_streak: 0,
            next_send_seq: 0,
            pending_sends: BTreeMap::new(),
            pending_send_bytes: 0,
            send_waiters: Vec::new(),
            send_error: None,
            closed: None,
            failed: None,
            close_waiters: Vec::new(),
            close_sent: false,
        }
    }
}

#[derive(Default)]
pub(crate) struct NetState {
    pub(crate) http_streams: BTreeMap<u64, Rc<RefCell<HttpStreamState>>>,
    pub(crate) next_transfer_sub: u64,
    pub(crate) transfer_subs: BTreeMap<u64, (VecDeque<http::TransferEvent>, Option<Waker>)>,
    pub(crate) next_socket: u64,
    pub(crate) sockets: BTreeMap<u64, Rc<RefCell<WsSocketState>>>,
}

pub(crate) enum OpenBody {
    None,
    Bytes(Vec<u8>),
    Stream {
        length: Option<u64>,
        state: Rc<RefCell<UploadChannelState>>,
    },
    File {
        path: String,
        start: u64,
        length: Option<u64>,
    },
}

pub(crate) enum OpenResponse {
    Stream,
    File { path: String },
}

impl Runtime {
    pub(crate) fn http_open(
        &self,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: OpenBody,
        response: OpenResponse,
        timeout: Timeout,
    ) -> (u64, Rc<RefCell<HttpStreamState>>) {
        let (call, number) = self.next_request();
        let headers_val = headers
            .into_iter()
            .map(|(k, v)| Value::List(vec![Value::Text(k), Value::Text(v)]))
            .collect();
        let mut upload_state = None;
        let (body_spec, payload) = match body {
            OpenBody::None => (
                Value::List(vec![Value::Number(f64::from(abi::http_body_kind::NONE))]),
                WorkPayload::Record,
            ),
            OpenBody::Bytes(bytes) => (
                Value::List(vec![
                    Value::Number(f64::from(abi::http_body_kind::BYTES)),
                    Value::Number(0.0),
                ]),
                WorkPayload::BodySpecView { index: 6, bytes },
            ),
            OpenBody::Stream { length, state } => {
                let send_eof_now = {
                    let mut st = state.borrow_mut();
                    st.request_id = Some(number);
                    let eof = st.closed && !st.eof_sent;
                    if eof {
                        st.eof_sent = true;
                    }
                    eof
                };
                upload_state = Some(state);
                let spec = Value::List(vec![
                    Value::Number(f64::from(abi::http_body_kind::STREAM)),
                    Value::Option(length.map(|n| Box::new(Value::Number(n as f64)))),
                ]);
                if send_eof_now {
                    // Queue EOF right after HTTP_OPEN below.
                    let _ = send_eof_now;
                }
                (spec, WorkPayload::Record)
            }
            OpenBody::File {
                path,
                start,
                length,
            } => (
                Value::List(vec![
                    Value::Number(f64::from(abi::http_body_kind::FILE)),
                    Value::Text(path),
                    Value::Number(start as f64),
                    Value::Option(length.map(|n| Box::new(Value::Number(n as f64)))),
                ]),
                WorkPayload::Record,
            ),
        };
        let is_stream = matches!(response, OpenResponse::Stream);
        let resp_spec = match response {
            OpenResponse::Stream => Value::List(vec![Value::Number(f64::from(
                abi::http_response_kind::STREAM,
            ))]),
            OpenResponse::File { path } => Value::List(vec![
                Value::Number(f64::from(abi::http_response_kind::FILE)),
                Value::Text(path),
            ]),
        };

        let send_eof_after = upload_state
            .as_ref()
            .is_some_and(|u| u.borrow().closed && !u.borrow().eof_sent);

        let stream_state = Rc::new(RefCell::new(HttpStreamState {
            call,
            head: None,
            head_waker: None,
            chunks: VecDeque::new(),
            done: false,
            file_done: None,
            file_waker: None,
            error: None,
            chunk_waker: None,
            read_in_flight: is_stream,
            upload: upload_state.clone(),
        }));
        self.net
            .borrow_mut()
            .http_streams
            .insert(number, stream_state.clone());

        let fields = [
            Value::Number(number as f64),
            Value::Text(method),
            Value::Text(url),
            Value::List(headers_val),
            body_spec,
            resp_spec,
            timeout.encode(),
        ];
        self.work.borrow_mut().push_back(Work {
            request: Some(number),
            ..self.work(call, abi::work::HTTP_OPEN, fields, payload)
        });
        if send_eof_after {
            if let Some(u) = &upload_state {
                u.borrow_mut().eof_sent = true;
            }
            self.http_body_chunk(number, None, true);
        }
        (number, stream_state)
    }

    pub(crate) fn http_read(&self, request: u64) {
        self.work.borrow_mut().push_back(Work {
            call: abi::SESSION,
            request: None,
            fields: vec![
                Value::Number(f64::from(abi::work::HTTP_READ)),
                Value::Number(request as f64),
            ],
            payload: WorkPayload::Record,
        });
    }

    pub(crate) fn http_body_chunk(&self, request: u64, chunk: Option<Vec<u8>>, eof: bool) {
        let payload = match chunk {
            Some(bytes) => WorkPayload::ViewAt { index: 2, bytes },
            None => WorkPayload::Record,
        };
        self.work.borrow_mut().push_back(Work {
            call: abi::SESSION,
            request: None,
            fields: vec![
                Value::Number(f64::from(abi::work::HTTP_BODY_CHUNK)),
                Value::Number(request as f64),
                Value::Option(None),
                Value::Bool(eof),
            ],
            payload,
        });
    }

    pub(crate) fn http_cancel(&self, request: u64) {
        if let Some(st) = self.net.borrow_mut().http_streams.remove(&request) {
            if let Some(up) = &st.borrow().upload {
                let mut u = up.borrow_mut();
                u.failed.get_or_insert_with(|| "request cancelled".into());
                if let Some(w) = u.want_waker.take() {
                    w.wake();
                }
            }
            self.work.borrow_mut().push_back(Work {
                call: abi::SESSION,
                request: None,
                fields: vec![
                    Value::Number(f64::from(abi::work::HTTP_CANCEL)),
                    Value::Number(request as f64),
                ],
                payload: WorkPayload::Record,
            });
        }
    }

    pub(crate) fn poll_http_chunk(
        &self,
        request: u64,
        state: &Rc<RefCell<HttpStreamState>>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Option<Vec<u8>>, String>> {
        let mut st = state.borrow_mut();
        if let Some(chunk) = st.chunks.pop_front() {
            return Poll::Ready(Ok(Some(chunk)));
        }
        if let Some(err) = st.error.take() {
            return Poll::Ready(Err(err));
        }
        if st.done {
            return Poll::Ready(Ok(None));
        }
        if !st.read_in_flight {
            st.read_in_flight = true;
            drop(st);
            self.http_read(request);
            state.borrow_mut().chunk_waker = Some(cx.waker().clone());
            return Poll::Pending;
        }
        st.chunk_waker = Some(cx.waker().clone());
        Poll::Pending
    }

    pub(crate) async fn upload_send(
        upload: &Rc<RefCell<UploadChannelState>>,
        mut bytes: Vec<u8>,
    ) -> Result<(), String> {
        let mut offset = 0usize;
        while offset < bytes.len() {
            poll_fn(|cx| {
                let mut u = upload.borrow_mut();
                if let Some(err) = &u.failed {
                    return Poll::Ready(Err(err.clone()));
                }
                if u.closed {
                    return Poll::Ready(Err("upload body stream is closed".into()));
                }
                let Some(request_id) = u.request_id else {
                    u.want_waker = Some(cx.waker().clone());
                    return Poll::Pending;
                };
                if u.want_bytes == 0 {
                    u.want_waker = Some(cx.waker().clone());
                    return Poll::Pending;
                }
                let take = (bytes.len() - offset)
                    .min(u.want_bytes)
                    .min(MAX_UPLOAD_CHUNK);
                u.want_bytes = u.want_bytes.saturating_sub(take);
                let slice = if offset == 0 && take == bytes.len() {
                    offset = bytes.len();
                    std::mem::take(&mut bytes)
                } else {
                    let s = bytes[offset..offset + take].to_vec();
                    offset += take;
                    s
                };
                drop(u);
                current(|rt| rt.http_body_chunk(request_id, Some(slice), false));
                Poll::Ready(Ok(()))
            })
            .await?;
        }
        Ok(())
    }

    pub(crate) fn upload_close(upload: &Rc<RefCell<UploadChannelState>>) {
        let req_id = {
            let mut u = upload.borrow_mut();
            u.closed = true;
            if u.failed.is_none() && !u.eof_sent {
                if let Some(id) = u.request_id {
                    u.eof_sent = true;
                    Some(id)
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(id) = req_id {
            try_current(|rt| rt.http_body_chunk(id, None, true));
        }
    }

    pub(crate) fn transfer_op(
        &self,
        action: u8,
        transfer_id: String,
        extra: Value,
    ) -> impl Future<Output = Result<Value, Error>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        self.service_replies
            .borrow_mut()
            .insert(number, (call, ServiceSlot::Transfer(slot.clone())));
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(action)),
            Value::Text(transfer_id),
            extra,
        ];
        self.work.borrow_mut().push_back(Work {
            request: Some(number),
            ..self.work(call, abi::work::TRANSFER, fields, WorkPayload::Record)
        });
        slot.wait()
    }

    pub(crate) fn subscribe_transfer(&self) -> u64 {
        let mut net = self.net.borrow_mut();
        net.next_transfer_sub += 1;
        let id = net.next_transfer_sub;
        net.transfer_subs.insert(id, (VecDeque::new(), None));
        id
    }

    pub(crate) fn unsubscribe_transfer(&self, sub_id: u64) {
        self.net.borrow_mut().transfer_subs.remove(&sub_id);
    }

    pub(crate) fn poll_transfer_event(
        &self,
        sub_id: u64,
        cx: &mut Context<'_>,
    ) -> Poll<Option<http::TransferEvent>> {
        let mut net = self.net.borrow_mut();
        let Some((queue, waker)) = net.transfer_subs.get_mut(&sub_id) else {
            return Poll::Ready(None);
        };
        if let Some(ev) = queue.pop_front() {
            Poll::Ready(Some(ev))
        } else {
            *waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }

    pub(crate) fn ws_connect(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        protocols: Vec<String>,
    ) -> (u64, Rc<RefCell<WsSocketState>>) {
        let call = self.call.get();
        let socket_id = {
            let mut net = self.net.borrow_mut();
            net.next_socket += 1;
            net.next_socket
        };
        let state = Rc::new(RefCell::new(WsSocketState::default()));
        self.net
            .borrow_mut()
            .sockets
            .insert(socket_id, state.clone());
        let hdrs = headers
            .into_iter()
            .map(|(k, v)| Value::List(vec![Value::Text(k), Value::Text(v)]))
            .collect();
        let protos = protocols.into_iter().map(Value::Text).collect();
        let fields = [
            Value::Number(socket_id as f64),
            Value::Text(url),
            Value::List(hdrs),
            Value::List(protos),
        ];
        self.work.borrow_mut().push_back(Work {
            request: None,
            ..self.work(call, abi::work::WS_CONNECT, fields, WorkPayload::Record)
        });
        (socket_id, state)
    }

    pub(crate) async fn ws_send(
        socket_id: u64,
        state: &Rc<RefCell<WsSocketState>>,
        kind: u8,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        let len = payload.len();
        poll_fn(|cx| {
            let mut st = state.borrow_mut();
            if let Some(err) = &st.failed {
                return Poll::Ready(Err(err.clone()));
            }
            if let Some(err) = &st.send_error {
                return Poll::Ready(Err(err.clone()));
            }
            if st.closed.is_some() || st.close_sent {
                return Poll::Ready(Err("WebSocket is closed".into()));
            }
            if !st.pending_sends.is_empty()
                && (st.pending_sends.len() >= WS_MAX_IN_FLIGHT_FRAMES
                    || st.pending_send_bytes.saturating_add(len) > WS_MAX_IN_FLIGHT_BYTES)
            {
                st.send_waiters.push(cx.waker().clone());
                return Poll::Pending;
            }
            st.next_send_seq += 1;
            let seq = st.next_send_seq;
            st.pending_sends.insert(seq, len);
            st.pending_send_bytes = st.pending_send_bytes.saturating_add(len);
            drop(st);
            current(|rt| {
                let work_payload = if payload.is_empty() {
                    WorkPayload::Record
                } else {
                    WorkPayload::ViewAt {
                        index: 4,
                        bytes: payload.clone(),
                    }
                };
                rt.work.borrow_mut().push_back(Work {
                    call: abi::SESSION,
                    request: None,
                    fields: vec![
                        Value::Number(f64::from(abi::work::WS_SEND)),
                        Value::Number(socket_id as f64),
                        Value::Number(seq as f64),
                        Value::Number(f64::from(kind)),
                        Value::Option(None),
                    ],
                    payload: work_payload,
                });
            });
            Poll::Ready(Ok(()))
        })
        .await
    }

    pub(crate) async fn ws_flush(state: &Rc<RefCell<WsSocketState>>) -> Result<(), String> {
        poll_fn(|cx| {
            let mut st = state.borrow_mut();
            if let Some(err) = &st.send_error {
                return Poll::Ready(Err(err.clone()));
            }
            if let Some(err) = &st.failed {
                return Poll::Ready(Err(err.clone()));
            }
            if st.pending_sends.is_empty() {
                return Poll::Ready(Ok(()));
            }
            st.send_waiters.push(cx.waker().clone());
            Poll::Pending
        })
        .await
    }

    pub(crate) fn ws_read(&self, socket_id: u64, credits: u32) {
        if credits == 0 {
            return;
        }
        self.work.borrow_mut().push_back(Work {
            call: abi::SESSION,
            request: None,
            fields: vec![
                Value::Number(f64::from(abi::work::WS_READ)),
                Value::Number(socket_id as f64),
                Value::Number(f64::from(credits)),
            ],
            payload: WorkPayload::Record,
        });
    }

    pub(crate) fn poll_ws_recv(
        &self,
        socket_id: u64,
        state: &Rc<RefCell<WsSocketState>>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Option<socket::Message>, String>> {
        let mut st = state.borrow_mut();
        if let Some(msg) = st.messages.pop_front() {
            st.fast_streak = st.fast_streak.saturating_add(1);
            // Only top up credits while the caller is actively draining a burst; on the first
            // message (fast_streak == 1) keep total buffered + in-flight bounded to 1 so a slow
            // reader that pauses after message 1 immediately pauses the peer.
            let target = if st.fast_streak <= 1 {
                1u32
            } else {
                (1u32 << (st.fast_streak - 1).min(5)).min(WS_MAX_READ_CREDITS)
            };
            let have = st.messages.len() as u32 + st.in_flight_credits;
            let want =
                if st.closed.is_none() && st.failed.is_none() && target > 1 && have < target / 2 {
                    target - have
                } else {
                    0
                };
            st.in_flight_credits += want;
            drop(st);
            if want > 0 {
                self.ws_read(socket_id, want);
            }
            return Poll::Ready(Ok(Some(msg)));
        }
        if let Some(err) = st.failed.clone() {
            return Poll::Ready(Err(err));
        }
        if st.closed.is_some() {
            return Poll::Ready(Ok(None));
        }
        // Buffer is empty and caller is actively waiting: demand credits if none are in flight.
        let want = if st.in_flight_credits == 0 {
            let target = if st.fast_streak == 0 {
                1u32
            } else {
                (1u32 << st.fast_streak.min(5)).min(WS_MAX_READ_CREDITS)
            };
            st.in_flight_credits += target;
            target
        } else {
            0
        };
        st.recv_waker = Some(cx.waker().clone());
        drop(st);
        if want > 0 {
            self.ws_read(socket_id, want);
        }
        Poll::Pending
    }

    pub(crate) fn ws_send_close(
        &self,
        socket_id: u64,
        state: &Rc<RefCell<WsSocketState>>,
        code: u16,
        reason: String,
    ) {
        let send = {
            let mut st = state.borrow_mut();
            if st.close_sent || st.closed.is_some() || st.failed.is_some() {
                false
            } else {
                st.close_sent = true;
                true
            }
        };
        if send {
            self.work.borrow_mut().push_back(Work {
                call: abi::SESSION,
                request: None,
                fields: vec![
                    Value::Number(f64::from(abi::work::WS_CLOSE)),
                    Value::Number(socket_id as f64),
                    Value::Number(f64::from(code)),
                    Value::Text(reason),
                ],
                payload: WorkPayload::Record,
            });
        }
    }

    pub(crate) fn drop_call_net(&self, call_id: u64) {
        let stopped: Vec<_> = self
            .net
            .borrow_mut()
            .http_streams
            .extract_if(.., |_, st| st.borrow().call == call_id)
            .collect();
        for (_, st) in stopped {
            let mut s = st.borrow_mut();
            let msg = "the call that sent it was dropped".to_owned();
            if s.head.is_none() {
                s.head = Some(Err(msg.clone()));
            }
            s.error.get_or_insert_with(|| msg.clone());
            s.done = true;
            let mut wakers = Vec::new();
            if let Some(w) = s.head_waker.take() {
                wakers.push(w);
            }
            if let Some(w) = s.chunk_waker.take() {
                wakers.push(w);
            }
            if let Some(w) = s.file_waker.take() {
                wakers.push(w);
            }
            if let Some(up) = &s.upload {
                let mut u = up.borrow_mut();
                u.failed.get_or_insert(msg);
                if let Some(w) = u.want_waker.take() {
                    wakers.push(w);
                }
            }
            drop(s);
            for w in wakers {
                w.wake();
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn refuse_wasm_net(&self, request: u64, why: &str) -> bool {
        if let Some(st) = self.net.borrow_mut().http_streams.remove(&request) {
            let mut s = st.borrow_mut();
            if s.head.is_none() {
                s.head = Some(Err(why.to_owned()));
            }
            s.error.get_or_insert_with(|| why.to_owned());
            s.done = true;
            let w1 = s.head_waker.take();
            let w2 = s.chunk_waker.take();
            let w3 = s.file_waker.take();
            drop(s);
            if let Some(w) = w1 {
                w.wake();
            }
            if let Some(w) = w2 {
                w.wake();
            }
            if let Some(w) = w3 {
                w.wake();
            }
            return true;
        }
        false
    }

    pub(crate) fn hear_net(
        &self,
        kind: u8,
        mut next: impl FnMut() -> Option<Value>,
        views: &[abi::View],
    ) -> Option<bool> {
        match kind {
            abi::event::HTTP_HEAD => {
                let request = next()?.whole()?;
                let status = u16::try_from(next()?.whole()?).ok()?;
                let headers = decode_headers(next()?)?;
                let st = self.net.borrow().http_streams.get(&request).cloned();
                if let Some(st) = st {
                    let waker = {
                        let mut s = st.borrow_mut();
                        s.head = Some(Ok((status, headers)));
                        s.head_waker.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::HTTP_CHUNK => {
                let request = next()?.whole()?;
                let bytes = match next()? {
                    Value::Option(Some(inner)) => {
                        let view = views.get(inner.whole()? as usize)?;
                        Some(read_view(view)?)
                    }
                    Value::Option(None) => None,
                    _ => return None,
                };
                let done = next()? == Value::Bool(true);
                let st = if done {
                    self.net.borrow_mut().http_streams.remove(&request)
                } else {
                    self.net.borrow().http_streams.get(&request).cloned()
                };
                if let Some(st) = st {
                    let waker = {
                        let mut s = st.borrow_mut();
                        s.read_in_flight = false;
                        if let Some(chunk) = bytes {
                            if !chunk.is_empty() {
                                s.chunks.push_back(chunk);
                            }
                        }
                        if done {
                            s.done = true;
                        }
                        s.chunk_waker.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::HTTP_BODY_WANT => {
                let request = next()?.whole()?;
                let max_bytes = usize::try_from(next()?.whole()?).ok()?;
                let st = self.net.borrow().http_streams.get(&request).cloned();
                if let Some(st) = st {
                    let up = st.borrow().upload.clone();
                    if let Some(up) = up {
                        let waker = {
                            let mut u = up.borrow_mut();
                            u.want_bytes = u.want_bytes.saturating_add(max_bytes);
                            u.want_waker.take()
                        };
                        if let Some(w) = waker {
                            w.wake();
                        }
                    }
                }
            }
            abi::event::HTTP_FILE_DONE => {
                let request = next()?.whole()?;
                let bytes_written = next()?.whole()?;
                if let Some(st) = self.net.borrow_mut().http_streams.remove(&request) {
                    let waker = {
                        let mut s = st.borrow_mut();
                        s.file_done = Some(bytes_written);
                        s.done = true;
                        s.file_waker.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::HTTP_FAILED => {
                let request = next()?.whole()?;
                let reason = next()?.text()?.to_owned();
                if let Some(st) = self.net.borrow_mut().http_streams.remove(&request) {
                    let mut wakers = Vec::new();
                    {
                        let mut s = st.borrow_mut();
                        if s.head.is_none() {
                            s.head = Some(Err(reason.clone()));
                        }
                        s.error.get_or_insert_with(|| reason.clone());
                        s.done = true;
                        if let Some(w) = s.head_waker.take() {
                            wakers.push(w);
                        }
                        if let Some(w) = s.chunk_waker.take() {
                            wakers.push(w);
                        }
                        if let Some(w) = s.file_waker.take() {
                            wakers.push(w);
                        }
                        if let Some(up) = &s.upload {
                            let mut u = up.borrow_mut();
                            u.failed.get_or_insert(reason);
                            if let Some(w) = u.want_waker.take() {
                                wakers.push(w);
                            }
                        }
                    }
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            abi::event::TRANSFER_RESULT => {
                let request = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let val = next()?;
                let code = next()?.text()?.to_owned();
                let message = next()?.text()?.to_owned();
                if let Some((_, ServiceSlot::Transfer(slot))) =
                    self.service_replies.borrow_mut().remove(&request)
                {
                    if ok {
                        slot.give(Ok(val));
                    } else {
                        slot.give(Err(Error::code(&code, message)));
                    }
                }
            }
            abi::event::TRANSFER_EVENT => {
                let transfer_id = next()?.text()?.to_owned();
                let ev_kind = u8::try_from(next()?.whole()?).ok()?;
                let bytes_done = next()?.whole()?;
                let bytes_total = match next()? {
                    Value::Option(Some(v)) => Some(v.whole()?),
                    Value::Option(None) => None,
                    _ => return None,
                };
                let status = match next()? {
                    Value::Option(Some(v)) => Some(u16::try_from(v.whole()?).ok()?),
                    Value::Option(None) => None,
                    _ => return None,
                };
                let error = match next()? {
                    Value::Option(Some(v)) => Some(v.text()?.to_owned()),
                    Value::Option(None) => None,
                    _ => return None,
                };
                if let Some(ev) = http::TransferEvent::from_wire(
                    transfer_id,
                    ev_kind,
                    bytes_done,
                    bytes_total,
                    status,
                    error,
                ) {
                    let mut wakers = Vec::new();
                    for (queue, waker) in self.net.borrow_mut().transfer_subs.values_mut() {
                        queue.push_back(ev.clone());
                        if let Some(w) = waker.take() {
                            wakers.push(w);
                        }
                    }
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            abi::event::WS_OPENED => {
                let socket_id = next()?.whole()?;
                let protocol = next()?.text()?.to_owned();
                let headers = decode_headers(next()?)?;
                let st = self.net.borrow().sockets.get(&socket_id).cloned();
                if let Some(st) = st {
                    let waker = {
                        let mut s = st.borrow_mut();
                        s.opened = Some(Ok((protocol, headers)));
                        s.open_waker.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::WS_MESSAGE => {
                let socket_id = next()?.whole()?;
                let msg_kind = u8::try_from(next()?.whole()?).ok()?;
                let payload = match next()? {
                    Value::Option(Some(inner)) => {
                        let view = views.get(inner.whole()? as usize)?;
                        read_view(view)?
                    }
                    Value::Option(None) => Vec::new(),
                    _ => return None,
                };
                let msg = match msg_kind {
                    abi::ws_kind::TEXT => socket::Message::Text(String::from_utf8(payload).ok()?),
                    abi::ws_kind::BINARY => socket::Message::Binary(payload),
                    abi::ws_kind::PING => socket::Message::Ping(payload),
                    abi::ws_kind::PONG => socket::Message::Pong(payload),
                    _ => return None,
                };
                let st = self.net.borrow().sockets.get(&socket_id).cloned();
                if let Some(st) = st {
                    let waker = {
                        let mut s = st.borrow_mut();
                        s.in_flight_credits = s.in_flight_credits.saturating_sub(1);
                        s.messages.push_back(msg);
                        s.recv_waker.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            }
            abi::event::WS_SENT => {
                let socket_id = next()?.whole()?;
                let seq = next()?.whole()?;
                let ok = next()? == Value::Bool(true);
                let reason = next()?.text()?.to_owned();
                let st = self.net.borrow().sockets.get(&socket_id).cloned();
                if let Some(st) = st {
                    let wakers = {
                        let mut s = st.borrow_mut();
                        if let Some(len) = s.pending_sends.remove(&seq) {
                            s.pending_send_bytes = s.pending_send_bytes.saturating_sub(len);
                        }
                        if !ok {
                            s.send_error.get_or_insert(reason);
                        }
                        std::mem::take(&mut s.send_waiters)
                    };
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            abi::event::WS_CLOSED => {
                let socket_id = next()?.whole()?;
                let code = u16::try_from(next()?.whole()?).ok()?;
                let reason = next()?.text()?.to_owned();
                let clean = next()? == Value::Bool(true);
                if let Some(st) = self.net.borrow_mut().sockets.remove(&socket_id) {
                    let mut wakers = Vec::new();
                    {
                        let mut s = st.borrow_mut();
                        let info = socket::CloseInfo {
                            code,
                            reason: reason.clone(),
                            clean,
                        };
                        if s.opened.is_none() {
                            s.opened = Some(Err(format!(
                                "WebSocket closed before opening ({code}: {reason})"
                            )));
                        }
                        s.closed = Some(info);
                        if let Some(w) = s.open_waker.take() {
                            wakers.push(w);
                        }
                        if let Some(w) = s.recv_waker.take() {
                            wakers.push(w);
                        }
                        wakers.extend(std::mem::take(&mut s.send_waiters));
                        wakers.extend(std::mem::take(&mut s.close_waiters));
                    }
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            abi::event::WS_FAILED => {
                let socket_id = next()?.whole()?;
                let reason = next()?.text()?.to_owned();
                if let Some(st) = self.net.borrow_mut().sockets.remove(&socket_id) {
                    let mut wakers = Vec::new();
                    {
                        let mut s = st.borrow_mut();
                        if s.opened.is_none() {
                            s.opened = Some(Err(reason.clone()));
                        }
                        s.failed.get_or_insert(reason);
                        if let Some(w) = s.open_waker.take() {
                            wakers.push(w);
                        }
                        if let Some(w) = s.recv_waker.take() {
                            wakers.push(w);
                        }
                        wakers.extend(std::mem::take(&mut s.send_waiters));
                        wakers.extend(std::mem::take(&mut s.close_waiters));
                    }
                    for w in wakers {
                        w.wake();
                    }
                }
            }
            _ => return Some(false),
        }
        Some(true)
    }
}

fn decode_headers(value: Value) -> Option<Vec<(String, String)>> {
    let Value::List(raw) = value else {
        return None;
    };
    let mut headers = Vec::with_capacity(raw.len());
    for pair in raw {
        let Value::List(mut pair) = pair else {
            return None;
        };
        if pair.len() != 2 {
            return None;
        }
        let Value::Text(val) = pair.pop()? else {
            return None;
        };
        let Value::Text(name) = pair.pop()? else {
            return None;
        };
        headers.push((name, val));
    }
    Some(headers)
}
