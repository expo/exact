//! The WebSockets of the actor, over callbacks that the host installs. Each event reaches the
//! worker as a request, so it waits behind the turns before it.
use exact_js_ibex::actor::sockets::{SocketEvent, SocketMessage, SocketRequest};
use std::{collections::BTreeMap, ffi::c_void};

/// Event 0 opens with the subprotocol, 1 is a text message, 2 a binary one, 3 reports as many
/// sent bytes as its length, 4 closes with a code and a reason and 5 fails with a reason.
/// Events of one socket come one after another. Event 6 frees the context, last.
type Event = unsafe extern "C" fn(*const c_void, u8, u16, *const u8, usize);

/// The first line is the address and the rest are subprotocols. Only the
/// account door can append a NUL and the Authorization header value.
pub type Open = unsafe extern "C" fn(*const u8, usize, *const c_void, Event) -> *mut c_void;

/// 0 sends text and 1 bytes, 2 reads another message, 3 closes with a code and a reason, and 4
/// frees the handle. The host still finishes a closing handshake after that.
pub type Control = unsafe extern "C" fn(*mut c_void, u8, u16, *const u8, usize);

#[derive(Clone, Copy)]
pub struct Transport {
    pub open: Open,
    pub control: Control,
}

type Context = Box<dyn Fn(SocketEvent) + Send + Sync>;

unsafe extern "C" fn event(out: *const c_void, kind: u8, code: u16, data: *const u8, len: usize) {
    let out = out.cast::<Context>().cast_mut();
    if kind == 6 {
        drop(Box::from_raw(out));
        return;
    }
    let bytes = if data.is_null() {
        &[][..]
    } else {
        std::slice::from_raw_parts(data, len)
    };
    let text = || String::from_utf8_lossy(bytes).into_owned();
    let event = match kind {
        0 => SocketEvent::Open(text()),
        1 => SocketEvent::Message(SocketMessage::Text(text())),
        2 => SocketEvent::Message(SocketMessage::Binary(bytes.to_vec())),
        3 => SocketEvent::Sent(len),
        4 => SocketEvent::Closed {
            code,
            reason: text(),
        },
        _ => SocketEvent::Failed(text()),
    };
    (*out)(event);
}

pub struct Socket {
    handle: *mut c_void,
    control: Control,
    closing: bool,
}

// The handle takes commands from any thread.
unsafe impl Send for Socket {}

impl Transport {
    pub fn connect(
        self,
        url: &str,
        protocols: &[String],
        authorization: Option<&str>,
        hear: impl Fn(SocketEvent) + Send + Sync + 'static,
    ) -> Option<Socket> {
        let invalid = |text: &str| text.contains(['\0', '\n', '\r']);
        if invalid(url) || protocols.iter().any(|p| invalid(p)) {
            hear(SocketEvent::Failed(
                "Invalid WebSocket address or subprotocol".into(),
            ));
            return None;
        }
        let mut head = url.to_owned();
        for protocol in protocols {
            head.push('\n');
            head.push_str(protocol);
        }
        if let Some(header) = authorization {
            head.push('\0');
            head.push_str(header);
        }
        let out: *mut Context = Box::into_raw(Box::new(Box::new(hear)));
        let handle = unsafe { (self.open)(head.as_ptr(), head.len(), out.cast(), event) };
        Some(Socket {
            handle,
            control: self.control,
            closing: false,
        })
    }
}

impl Socket {
    pub fn ask(&mut self, request: &SocketRequest) {
        if self.closing {
            return;
        }
        match request {
            SocketRequest::Send(SocketMessage::Text(text)) => self.control(0, 0, text.as_bytes()),
            SocketRequest::Send(SocketMessage::Binary(bytes)) => self.control(1, 0, bytes),
            SocketRequest::Close { code, reason } => {
                self.closing = true;
                self.control(3, *code, reason.as_bytes())
            }
            SocketRequest::Open { .. } => {}
        }
    }

    pub fn read(&self) {
        if !self.closing {
            self.control(2, 0, &[]);
        }
    }

    fn control(&self, kind: u8, code: u16, bytes: &[u8]) {
        unsafe { (self.control)(self.handle, kind, code, bytes.as_ptr(), bytes.len()) }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.control(4, 0, &[]);
    }
}

#[derive(Default)]
pub struct Sockets {
    pub transport: Option<Transport>,
    open: BTreeMap<u64, Socket>,
}

impl Sockets {
    /// Carry out one request. Returns `false` for an opening without a transport.
    pub fn ask<F>(&mut self, id: u64, request: &SocketRequest, hear: impl FnOnce() -> F) -> bool
    where
        F: Fn(SocketEvent) + Send + Sync + 'static,
    {
        if let SocketRequest::Open { url, protocols } = request {
            let Some(to) = self.transport else {
                return false;
            };
            if let Some(socket) = to.connect(url, protocols, None, hear()) {
                self.open.insert(id, socket);
            }
        } else if let Some(socket) = self.open.get_mut(&id) {
            socket.ask(request);
        }
        true
    }

    /// The actor is done with a message, so the host can hold another.
    pub fn read(&self, id: u64) {
        if let Some(socket) = self.open.get(&id) {
            socket.read();
        }
    }

    pub fn ended(&mut self, id: u64) {
        self.open.remove(&id);
    }
}
