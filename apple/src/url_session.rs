//! The app's `exact:http` requests reach the network through a host-registered sender,
//! URLSession on Apple: the system TLS stack and App Transport Security apply, and no TLS
//! crate is linked. The capability's grant and address checks run before the sender.
use exact_js_ibex::capsec_carriers::{HttpRequest, HttpResponse, HttpTransport};
use std::ffi::c_void;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::OnceLock;

/// Writes one response into `out` through `deliver`: the status, the headers as
/// `name\nvalue\n` pairs, and the body. A status of 0 is a transport failure whose body is
/// the message.
pub type Deliver = unsafe extern "C" fn(*mut c_void, u16, *const u8, usize, *const u8, usize);

/// Sends one request without following redirects and calls `deliver` once before it
/// returns. It runs on the app worker thread and waits there, never on the main thread.
/// The request is the URL, method and headers as `\n`-separated lines, then the body.
pub type Send = unsafe extern "C" fn(*const u8, usize, *const u8, usize, *mut c_void, Deliver);

static SENDER: OnceLock<Send> = OnceLock::new();

/// Register the host's sender once, before the app worker starts.
#[no_mangle]
pub extern "C" fn exact_http_sender_install(send: Send) {
    let _ = SENDER.set(send);
}

pub(crate) fn transport() -> Option<std::sync::Arc<dyn HttpTransport>> {
    let send = *SENDER.get()?;
    Some(std::sync::Arc::new(Sender(send)))
}

struct Sender(Send);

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
            (self.0)(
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
