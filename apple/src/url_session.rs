//! The app's `exact:http` requests reach the network through a host-registered sender,
//! URLSession on Apple: the system TLS stack and App Transport Security apply, and no TLS
//! crate is linked. The capability's grant and address checks run before the sender.
//!
//! URLSession resolves a host name itself, so a hop to a name goes through a SOCKS5 relay
//! on loopback that connects to the address the carrier checked, while TLS in URLSession
//! still names and verifies the host in the URL. Some hosts bypass proxies for `localhost`.
//! For plain HTTP there, put the checked address in the URL and the name in `Host`.
use exact_js_ibex::capsec_carriers::{
    HttpCalls, HttpRequest, HttpResponse, HttpTransport, PendingHop,
};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;

/// One event of a hop: kind 0 carries the status and optional redirect location,
/// 1 a body chunk, 2 the end and 3 a transport error. The sender reports 2 or 3 exactly once,
/// last. A chunk returns false once the carrier has dropped the body.
type Event = unsafe extern "C" fn(*const c_void, u8, u16, *const u8, usize) -> bool;
/// Starts a hop from its head lines and body and returns its task, or null after reporting 3.
type Start =
    unsafe extern "C" fn(*const u8, usize, *const u8, usize, *const c_void, Event) -> *mut c_void;
/// Cancels a task if it is still running and releases it.
type Close = unsafe extern "C" fn(*mut c_void);

struct Sender<C> {
    owner: std::sync::Weak<HttpCalls<C>>,
    start: Start,
    close: Close,
}

/// # Safety
/// The owner exclusively borrows a live worker before pumping it. The callbacks live for the
/// worker's lifetime, may be called from any thread and refuse redirects. The sender borrows
/// the buffers only during each call.
#[no_mangle]
pub unsafe extern "C" fn exact_http_sender_install(
    worker: *mut c_void,
    start: Start,
    close: Close,
) -> bool {
    crate::mac_calls::configure(worker, move |owner| {
        let sender = Sender {
            start,
            close,
            owner,
        };
        Box::new(move |carrier| carrier.with_host_transport(Arc::new(sender)))
    })
}

enum Message {
    Head(u16, Vec<(String, String)>),
    Chunk(Vec<u8>),
    End(Result<(), String>),
}

unsafe extern "C" fn event(
    out: *const c_void,
    kind: u8,
    status: u16,
    data: *const u8,
    len: usize,
) -> bool {
    let bytes = if data.is_null() || len == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(data, len)
    };
    let events = out.cast::<SyncSender<Message>>();
    let text = || String::from_utf8_lossy(bytes).into_owned();
    let message = match kind {
        0 if bytes.is_empty() => Message::Head(status, vec![]),
        0 => Message::Head(status, vec![("location".into(), text())]),
        // Foundation chooses the callback size. Bound the bytes in each of the four slots.
        1 => {
            return bytes
                .chunks(64 * 1024)
                .all(|chunk| (*events).send(Message::Chunk(chunk.to_vec())).is_ok())
        }
        2 => Message::End(Ok(())),
        _ => Message::End(Err(text())),
    };
    let sent = (*events).send(message).is_ok();
    if kind >= 2 {
        drop(Box::from_raw(events.cast_mut()));
    }
    sent
}

struct Task(*mut c_void, Close);

// The host supplies a thread-safe cancel and release callback.
unsafe impl Send for Task {}

impl Drop for Task {
    fn drop(&mut self) {
        unsafe { (self.1)(self.0) }
    }
}

/// The response body as the sender delivers it. Dropping it cancels the task.
struct Body<C> {
    events: Receiver<Message>,
    chunk: std::io::Cursor<Vec<u8>>,
    _task: PendingHop<C>,
    _relay: Option<Relay>,
}

impl<C> Read for Body<C> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.chunk.position() == self.chunk.get_ref().len() as u64 {
            match self.events.recv() {
                Ok(Message::Chunk(chunk)) => self.chunk = std::io::Cursor::new(chunk),
                Ok(Message::End(Err(error))) => return Err(std::io::Error::other(error)),
                Ok(Message::End(Ok(()))) => return Ok(0),
                _ => return Err(std::io::Error::other("HTTP response interrupted")),
            }
        }
        self.chunk.read(buf)
    }
}

impl<C: Send + 'static> HttpTransport for Sender<C> {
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
        ip: IpAddr,
    ) -> Result<HttpResponse<Box<dyn Read>>, String> {
        let target = SocketAddr::new(ip, req.origin.port);
        let host = req.origin.host.trim_end_matches('.');
        if !req.headers.is_empty() {
            return Err("exact:http does not accept custom request headers".into());
        }
        let literal = host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok();
        let method = req.method.as_str();
        let mut relay = None;
        let head = if req.origin.scheme == "http" {
            if !ip.is_loopback() {
                return Err("Use HTTPS outside loopback".into());
            }
            let rest = req.url.strip_prefix("http://").ok_or("Invalid HTTP URL")?;
            let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
            format!("http://{target}{path}\n{method}\n0\n{authority}")
        } else if literal {
            format!("{}\n{method}\n0", req.url)
        } else {
            if cfg!(target_os = "macos") && host == "localhost" {
                return Err("For HTTPS to localhost on macOS, grant and use a loopback IP".into());
            }
            let proxy = Relay::open(target).map_err(|e| e.to_string())?;
            let head = format!("{}\n{method}\n{}", req.url, proxy.port);
            relay = Some(proxy);
            head
        };
        let (events, received) = sync_channel(4);
        let (data, len) = (req.body.as_ptr(), req.body.len());
        let task = HttpCalls::start(&self.owner, || {
            let out = Box::into_raw(Box::new(events)).cast::<c_void>();
            let task = unsafe { (self.start)(head.as_ptr(), head.len(), data, len, out, event) };
            Box::new((!task.is_null()).then(|| Task(task, self.close)))
        })?;
        let (status, headers) = match received.recv() {
            Ok(Message::Head(status, headers)) => (status, headers),
            Ok(Message::End(Err(error))) => return Err(error),
            _ => return Err("the HTTP sender ended without a response".into()),
        };
        let body = Body {
            events: received,
            chunk: Default::default(),
            _task: task,
            _relay: relay,
        };
        Ok(HttpResponse {
            status,
            headers,
            body: Box::new(body),
        })
    }
}

/// A SOCKS5 relay for one hop (RFC 1928). It accepts one connection and connects it to the
/// checked address, whatever address the request names, so another process that takes the
/// connection first can only make this hop fail.
struct Relay {
    port: u16,
    claimed: Arc<AtomicBool>,
}

impl Relay {
    fn open(target: SocketAddr) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let claimed = Arc::<AtomicBool>::default();
        let accepted = claimed.clone();
        std::thread::Builder::new()
            .name("exact-http-relay".into())
            .spawn(move || {
                if let Ok((client, _)) = listener.accept() {
                    if !accepted.swap(true, Ordering::AcqRel) {
                        let _ = relay(client, target);
                    }
                }
            })?;
        Ok(Self { port, claimed })
    }
}

impl Drop for Relay {
    /// Ends a relay that never saw its connection.
    fn drop(&mut self) {
        if !self.claimed.swap(true, Ordering::AcqRel) {
            let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        }
    }
}

fn take(stream: &mut TcpStream, count: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = vec![0; count];
    stream.read_exact(&mut bytes).map(|()| bytes)
}

fn relay(mut client: TcpStream, target: SocketAddr) -> std::io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(30)))?;
    let greeting = take(&mut client, 2)?;
    if greeting[0] != 5 || !take(&mut client, greeting[1].into())?.contains(&0) {
        return client.write_all(&[5, 0xff]);
    }
    client.write_all(&[5, 0])?;
    let request = take(&mut client, 4)?;
    let address = match request[3] {
        1 => 4,
        4 => 16,
        _ => take(&mut client, 1)?[0].into(),
    };
    take(&mut client, address + 2)?;
    let upstream = (request[1] == 1)
        .then(|| TcpStream::connect_timeout(&target, Duration::from_secs(30)).ok())
        .flatten();
    let Some(upstream) = upstream else {
        return client.write_all(&[5, 5, 0, 1, 0, 0, 0, 0, 0, 0]);
    };
    client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
    client.set_read_timeout(None)?;
    let (from, to) = (client.try_clone()?, upstream.try_clone()?);
    std::thread::spawn(move || copy_then_close(from, to));
    copy_then_close(upstream, client);
    Ok(())
}

/// Either direction ending ends the hop: URLSession closes its side when the task ends.
fn copy_then_close(mut from: TcpStream, mut to: TcpStream) {
    let _ = std::io::copy(&mut from, &mut to);
    let _ = from.shutdown(Shutdown::Both);
    let _ = to.shutdown(Shutdown::Both);
}

#[cfg(test)]
#[path = "url_session_tests.rs"]
mod tests;
