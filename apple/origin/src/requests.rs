//! The HTTP requests of an app with a local collection. Its Swift carrier is the one of any
//! session; these entries reach the collection's view as `transport/carrier.rs` reaches a session.
use super::*;
use exact_apple_session::{running_ms, CarrierRequest, BODY_CEILING};
use exact_engine_api::{Reply, Work};
use exact_engine_origin::Capability;
use exact_loader::{faults::Faults, Exchange, Loader};

pub(super) struct Requests {
    loader: Loader<Capability>,
    /// What the loader started and aborted since the last poll.
    wire: Faults,
    /// Saved answers of `keep` resources, for the launch to open with.
    pub(super) kept: Vec<u8>,
    zero: f64,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            loader: Loader::new(BODY_CEILING),
            wire: Faults::default(),
            kept: Vec::new(),
            zero: running_ms(),
        }
    }
}

impl Requests {
    /// The cache of answers ages by this clock.
    fn now(&self) -> u64 {
        (running_ms() - self.zero) as u64
    }

    fn pump(&mut self, engine: &mut ViewEngine) -> Vec<(Exchange, Verdict)> {
        let now = self.now();
        self.loader.pump(engine, &mut self.wire, now)
    }

    fn deliver(&mut self, engine: &mut ViewEngine, exchange: &Exchange, reply: Reply) -> Verdict {
        self.pump(engine);
        let queued = self.loader.complete(exchange, reply, self.now());
        if queued != Verdict::Queued {
            return queued;
        }
        let ticket = exchange.info().ticket;
        let mut answered = self.pump(engine).into_iter();
        answered
            .find(|(x, _)| x.info().ticket == ticket)
            .map_or(Verdict::Ended, |(_, verdict)| verdict)
    }
}

impl Presentation {
    /// A reply or a cached answer can write rows, which the collection then owes its store.
    fn requested<T>(&mut self, run: impl FnOnce(&mut Requests, &mut ViewEngine) -> T) -> T {
        let result = run(&mut self.requests, &mut self.started.engine.0);
        self.post_released();
        self.prune();
        result
    }
}

type Start = extern "C" fn(*mut c_void, *mut c_void, u32);
type Abort = extern "C" fn(*mut c_void, u64);

// Borrowed only on the owner turn, before polling starts.
entry!(exact_origin_header_seal(s, len: *mut usize) -> *const u8 {
    let seal = s.started.engine.0.account_seal().unwrap_or_default();
    *len = seal.len();
    seal.as_ptr()
});

// `start` takes ownership of each request; `abort` borrows a ticket.
entry!(exact_carrier_poll(s, context: *mut c_void, start: Start, abort: Abort) -> () {
    s.requested(|requests, engine| requests.pump(engine));
    for exchange in s.requests.wire.take_aborted() {
        abort(context, exchange.info().ticket);
    }
    for work in s.requests.wire.take_started() {
        let asker = s.requests.loader.asker(&work.capability);
        let (picture, limit) = match asker {
            Some(Capability::Engine(asker)) => (
                asker.picture.clone(),
                s.started.engine.0.engine().request_limit(asker),
            ),
            _ => (None, None),
        };
        let request = Box::new(CarrierRequest(picture, work));
        start(context, Box::into_raw(request).cast(), limit.unwrap_or(0));
    }
});

// `request` is live and `reply` transfers ownership.
entry!(exact_carrier_deliver(s, request: *const c_void, reply: *mut c_void, len: *mut usize) -> *const u8 {
    let request = &*request.cast::<CarrierRequest<Work<Exchange>>>();
    let mut reply = *Box::from_raw(reply.cast::<Reply>());
    if let Reply::Failed { kind, .. } = &mut reply {
        if *kind == exact_engine_api::FailureKind::Unsent
            && request.1.headers.iter().any(|(_, value)| value.contains('\u{1}'))
            && matches!(s.requests.loader.asker(&request.1.capability), Some(Capability::Engine(asker)) if !asker.is_kept_mutation())
        {
            *kind = exact_engine_api::FailureKind::Refused;
        }
    }
    let verdict = s.requested(|requests, engine| requests.deliver(engine, &request.1.capability, reply));
    s.output = format!("{verdict:?}").into_bytes();
    *len = s.output.len();
    s.output.as_ptr()
});

// A collection opens with its own clock and wall time. Keep the answers for that entry, and
// report that nothing is open yet.
entry!(exact_carrier_open_kept(s, _url: *const u8, _url_len: usize, kept: *const u8, kept_len: usize) -> bool {
    if !kept.is_null() {
        s.requests.kept = slice::from_raw_parts(kept, kept_len).to_vec();
    }
    false
});

// The host frees the bytes with `exact_carrier_free_bytes`.
entry!(exact_carrier_take_kept(s, len: *mut usize) -> *const u8 {
    let Some(bytes) = s.started.engine.0.take_kept() else {
        *len = 0;
        return ptr::null();
    };
    *len = bytes.len();
    Box::into_raw(bytes.into_boxed_slice()).cast()
});

#[cfg(target_os = "macos")]
mod headers {
    use exact_apple_keychain::{HeaderReader, KeptStore, Security};
    use std::ffi::{c_char, CStr};
    use std::ptr;

    struct SendHeaders {
        reader: HeaderReader<Security>,
        value: String,
    }

    // Swift lends the bundle identifier and owns the result until close.
    #[no_mangle]
    unsafe extern "C" fn exact_header_open(app: *const c_char) -> *mut SendHeaders {
        let Ok(app) = CStr::from_ptr(app).to_str() else {
            return ptr::null_mut();
        };
        let Ok(reader) = KeptStore::for_app(Security, app).and_then(KeptStore::headers) else {
            return ptr::null_mut();
        };
        Box::into_raw(Box::new(SendHeaders {
            reader,
            value: String::new(),
        }))
    }

    // A live send lends its value until the next read or close. A null result
    // with length zero means absent, with length one means unavailable.
    #[no_mangle]
    unsafe extern "C" fn exact_header_read(
        send: &mut SendHeaders,
        name: *const c_char,
        len: &mut usize,
    ) -> *const u8 {
        *len = 1;
        let Ok(name) = CStr::from_ptr(name).to_str() else {
            return ptr::null();
        };
        let Ok(value) = send.reader.read(name) else {
            return ptr::null();
        };
        *len = 0;
        let Some(value) = value else {
            return ptr::null();
        };
        send.value = value;
        *len = send.value.len();
        send.value.as_ptr()
    }

    #[no_mangle]
    unsafe extern "C" fn exact_header_close(send: *mut SendHeaders) {
        drop(Box::from_raw(send));
    }
}
