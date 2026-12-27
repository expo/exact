//! The bytes of a WebSocket connection, over TCP or TLS. One thread reads while another writes.
use rustls::{ClientConfig, ClientConnection};
use rustls_platform_verifier::BuilderVerifierExt;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::http::Uri;

pub(super) struct Wire {
    pub tcp: TcpStream,
    /// Locked to encrypt or decrypt, never during a socket call.
    tls: Option<Mutex<ClientConnection>>,
}

/// Fails with `TimedOut` once `deadline` has passed.
fn left(deadline: Instant) -> io::Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    let some = (!left.is_zero()).then_some(left);
    some.ok_or_else(|| ErrorKind::TimedOut.into())
}

fn host(uri: &Uri) -> String {
    let host = uri.host().unwrap_or_default();
    host.trim_matches(['[', ']']).into()
}

/// Try each address of the host, and leave the later ones a share of the time.
pub(super) fn connect(
    uri: &Uri,
    deadline: Instant,
    stopped: impl Fn() -> bool,
) -> io::Result<TcpStream> {
    let secure = uri.scheme_str() == Some("wss");
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let host = host(uri);
    // The system's resolver takes no deadline.
    let (tell, found) = mpsc::channel();
    let thread = std::thread::Builder::new().name("exact-resolve".into());
    thread.spawn(move || {
        let found = (host.as_str(), port).to_socket_addrs();
        let _ = tell.send(found.map(Vec::from_iter));
    })?;
    let found = found.recv_timeout(left(deadline)?);
    let addresses = found.map_err(|_| ErrorKind::TimedOut)??;
    let mut failure = io::Error::other("The host has no address");
    for (at, address) in addresses.iter().enumerate() {
        if stopped() {
            break;
        }
        let share = left(deadline)? / (addresses.len() - at) as u32;
        match TcpStream::connect_timeout(address, share) {
            Ok(tcp) => {
                tcp.set_nodelay(true)?;
                return Ok(tcp);
            }
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

/// The system decides which certificates it trusts, as for the other requests of the host.
pub(super) fn config() -> io::Result<Arc<ClientConfig>> {
    // The one that the HTTP client uses. Another would add a library.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier);
    let mut config = config.map_err(io::Error::other)?.with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".into()];
    Ok(Arc::new(config))
}

impl Wire {
    pub fn new(tcp: TcpStream, secure: Option<Arc<ClientConfig>>, uri: &Uri) -> io::Result<Self> {
        let tls = secure.map(|config| {
            let name = host(uri).try_into().map_err(io::Error::other)?;
            let mut tls = ClientConnection::new(config, name).map_err(io::Error::other)?;
            tls.set_buffer_limit(None);
            Ok::<_, io::Error>(Mutex::new(tls))
        });
        let tls = tls.transpose()?;
        Ok(Self { tcp, tls })
    }

    pub fn shake_hands(&self, deadline: Instant) -> io::Result<()> {
        let Some(tls) = &self.tls else { return Ok(()) };
        while tls.lock().unwrap().is_handshaking() {
            self.write(&[])?;
            // The server has nothing to say before the request.
            if self.receive(tls, &mut Vec::new(), deadline)? {
                return Err(ErrorKind::UnexpectedEof.into());
            }
        }
        Ok(())
    }

    /// Append what arrives next. Only one thread at a time reads.
    pub fn read(&self, into: &mut Vec<u8>, deadline: Instant) -> io::Result<()> {
        let held = into.len();
        while into.len() == held {
            let ended = match &self.tls {
                Some(tls) => self.receive(tls, into, deadline)?,
                None => self.receive_plain(into, deadline)? == 0,
            };
            if ended && into.len() == held {
                return Err(ErrorKind::UnexpectedEof.into());
            }
        }
        Ok(())
    }

    /// Only one thread at a time writes. TLS can also have something of its own to send.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let Some(tls) = &self.tls else {
            return (&self.tcp).write_all(bytes);
        };
        let mut sealed = Vec::new();
        {
            let mut tls = tls.lock().unwrap();
            tls.writer().write_all(bytes)?;
            while tls.wants_write() {
                tls.write_tls(&mut sealed)?;
            }
        }
        (&self.tcp).write_all(&sealed)
    }

    /// Decrypt one read of the socket, and return whether the server has ended the connection.
    fn receive(
        &self,
        tls: &Mutex<ClientConnection>,
        into: &mut Vec<u8>,
        deadline: Instant,
    ) -> io::Result<bool> {
        let known = tls.lock().unwrap().process_new_packets();
        if known.is_ok_and(|state| state.peer_has_closed()) {
            return Ok(true);
        }
        let mut sealed = Vec::new();
        let ended = self.receive_plain(&mut sealed, deadline)? == 0;
        let mut sealed = &sealed[..];
        let mut tls = tls.lock().unwrap();
        while !sealed.is_empty() {
            tls.read_tls(&mut sealed)?;
            let state = tls.process_new_packets().map_err(io::Error::other)?;
            // TLS takes no more while it holds a record that nobody has read.
            let held = into.len();
            into.resize(held + state.plaintext_bytes_to_read(), 0);
            tls.reader().read_exact(&mut into[held..])?;
            if state.peer_has_closed() {
                return Ok(true);
            }
        }
        Ok(ended)
    }

    fn receive_plain(&self, into: &mut Vec<u8>, deadline: Instant) -> io::Result<usize> {
        let mut piece = [0; 4096];
        loop {
            self.tcp.set_read_timeout(Some(left(deadline)?))?;
            match (&self.tcp).read(&mut piece) {
                Ok(length) => {
                    into.extend_from_slice(&piece[..length]);
                    return Ok(length);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // Each system has its own kind for a read that took too long.
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    return Err(ErrorKind::TimedOut.into())
                }
                Err(e) => return Err(e),
            }
        }
    }
}
