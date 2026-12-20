//! The app's `exact:http` requests reach the network through a host-registered sender,
//! URLSession on Apple: the system TLS stack and App Transport Security apply, and no TLS
//! crate is linked. The capability's grant and address checks run before the sender.
use exact_js_ibex::capsec_carriers::{HttpRequest, HttpResponse, HttpTransport};
use std::ffi::c_void;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Arc;

/// Deliver the status, alternating header names and values, and body.
/// Status zero carries a transport error in the body.
type Deliver = unsafe extern "C" fn(*mut c_void, u16, *const u8, usize, *const u8, usize);
type SendHop =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *mut c_void, Deliver);

struct Sender {
    context: *mut c_void,
    send: SendHop,
    release: unsafe extern "C" fn(*mut c_void),
}

// The retained Swift object wraps a thread-safe URLSession. Each hop owns its reply.
unsafe impl Send for Sender {}
unsafe impl Sync for Sender {}
impl Drop for Sender {
    fn drop(&mut self) {
        unsafe { (self.release)(self.context) }
    }
}

/// # Safety
/// The owner exclusively borrows a live worker before pumping it. The callbacks
/// live for the worker's lifetime. The sender calls deliver exactly once before
/// returning, borrows the buffers only during the call and refuses redirects.
#[no_mangle]
pub unsafe extern "C" fn exact_http_sender_install(
    worker: *mut c_void,
    open: unsafe extern "C" fn() -> *mut c_void,
    send: SendHop,
    release: unsafe extern "C" fn(*mut c_void),
) -> bool {
    crate::mac_calls::configure(
        worker,
        Box::new(move |carrier| {
            carrier.with_host_transport(Arc::new(Sender {
                context: open(),
                send,
                release,
            }))
        }),
    )
}

#[derive(Default)]
struct Reply(Option<Result<HttpResponse, String>>);

unsafe extern "C" fn deliver(
    out: *mut c_void,
    status: u16,
    headers: *const u8,
    headers_len: usize,
    body: *const u8,
    body_len: usize,
) {
    let bytes = |p: *const u8, n: usize| {
        if p.is_null() || n == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(p, n)
        }
    };
    let reply = &mut *out.cast::<Reply>();
    let body = bytes(body, body_len).to_vec();
    reply.0 = Some(if status == 0 {
        Err(String::from_utf8_lossy(&body).into_owned())
    } else {
        let text = String::from_utf8_lossy(bytes(headers, headers_len));
        let mut lines = text.split('\n');
        let mut pairs = Vec::new();
        while let (Some(name), Some(value)) = (lines.next(), lines.next()) {
            pairs.push((name.to_owned(), value.to_owned()));
        }
        Ok(HttpResponse {
            status,
            headers: pairs,
            body,
        })
    });
}

impl HttpTransport for Sender {
    fn resolve_ips(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        let host = host.trim_start_matches('[').trim_end_matches(']');
        (host, 0)
            .to_socket_addrs()
            .map(|addrs| addrs.map(|a| a.ip()).collect())
            .map_err(|e| e.to_string())
    }

    fn send_hop(
        &self,
        req: &HttpRequest,
        _: IpAddr,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, String> {
        let mut head = format!("{}\n{}", req.url, req.method.as_str());
        for (name, value) in &req.headers {
            if name.contains('\n') || value.contains('\n') {
                return Err("header contains a line break".into());
            }
            head.push_str(&format!("\n{name}\n{value}"));
        }
        let mut reply = Reply::default();
        unsafe {
            (self.send)(
                self.context,
                head.as_ptr(),
                head.len(),
                req.body.as_ptr(),
                req.body.len(),
                (&raw mut reply).cast(),
                deliver,
            )
        };
        let response = reply
            .0
            .ok_or("the HTTP sender returned without a reply")??;
        Ok(HttpResponse {
            status: response.status,
            headers: response.headers,
            body: Box::new(std::io::Cursor::new(response.body)),
        })
    }
}
