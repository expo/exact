//! Pictures whose address redirects, from a server on this computer (LLP 1240.003 D1).
use super::*;
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

const WAIT: Duration = Duration::from_secs(10);
const SLOW: Duration = Duration::from_millis(100);

type Route = (String, u16, Vec<u8>);

fn redirect(from: &str, to: impl Into<Vec<u8>>) -> Route {
    (from.into(), 302, to.into())
}

/// Serves a picture at `/picture`, and sends every other path of `routes` on.
/// The paths below `/slow/` answer after [`SLOW`].
struct Server {
    origin: String,
    asked: mpsc::Receiver<String>,
    address: SocketAddr,
    stop: mpsc::Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    fn open(secure: bool, routes: Vec<Route>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let scheme = if secure { "https" } else { "http" };
        let address = listener.local_addr().unwrap();
        let origin = format!("{scheme}://{address}");
        let tls = secure.then(tls);
        let (tell, asked) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.try_recv().is_ok() {
                    break;
                }
                let stream = stream.unwrap();
                stream.set_read_timeout(Some(WAIT)).unwrap();
                // The client can leave before the server writes its reply.
                let _ = match &tls {
                    Some(tls) => {
                        let tls = ServerConnection::new(tls.clone()).unwrap();
                        answer(StreamOwned::new(tls, stream), &routes, &tell)
                    }
                    None => answer(stream, &routes, &tell),
                };
            }
        });
        Self {
            origin,
            asked,
            address,
            stop,
            worker: Some(worker),
        }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.try_iter().collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let _ = TcpStream::connect(self.address);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn tls() -> Arc<ServerConfig> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider);
    let config = config.with_safe_default_protocol_versions().unwrap();
    let leaf = include_bytes!("../../tests/fixtures/tls/local-leaf.der");
    let key = include_bytes!("../../tests/fixtures/tls/local-leaf-key.der");
    let config = config.with_no_client_auth().with_single_cert(
        vec![leaf.as_slice().into()],
        PrivatePkcs8KeyDer::from(key.as_slice()).into(),
    );
    Arc::new(config.unwrap())
}

fn answer<S: Read + Write>(
    stream: S,
    routes: &[Route],
    tell: &mpsc::Sender<String>,
) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut lines = (&mut stream).lines();
    let Some(first) = lines.next().transpose()? else {
        return Ok(());
    };
    for line in lines {
        if line?.is_empty() {
            break;
        }
    }
    let path = first.split_whitespace().nth(1).unwrap();
    // Record the path before the client can finish reading.
    tell.send(path.to_owned()).unwrap();
    if path.starts_with("/slow/") {
        std::thread::sleep(SLOW);
    }
    let stream = stream.get_mut();
    if let Some((_, status, to)) = routes.iter().find(|(from, ..)| from == path) {
        write!(stream, "HTTP/1.1 {status} Test\r\nLocation: ")?;
        stream.write_all(to)?;
        stream.write_all(b"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    } else {
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nstill")?;
    }
    stream.flush()
}

/// The agent of the window, which here trusts the authority of the test server.
fn trusting() -> ureq::Agent {
    within(WAIT)
}

fn within(limit: Duration) -> ureq::Agent {
    let authority = include_bytes!("../../tests/fixtures/tls/local-ca.der");
    let authority = Certificate::from_der(authority);
    let config = agent().config().clone();
    let tls = TlsConfig::builder().root_certs(RootCerts::new_with_certs(&[authority]));
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(config.http_status_as_error())
        .max_redirects(config.max_redirects())
        .max_redirects_will_error(config.max_redirects_will_error())
        .proxy(None)
        .timeout_global(Some(limit));
    config = config.tls_config(tls.build());
    crate::http_agent::configured(config.build())
}

fn show(reads: &Reads, url: String) -> Option<Vec<u8>> {
    let (tell, told) = mpsc::channel();
    let answer = Box::new(move |bytes| tell.send(bytes).unwrap());
    assert!(reads.picture(url, false, answer));
    told.recv_timeout(WAIT).unwrap()
}

#[test]
fn a_picture_shows_behind_at_most_five_https_redirects() {
    let other = Server::open(true, vec![]);
    let server = Server::open(
        true,
        vec![
            redirect("/far", "/near"),
            redirect("/near", format!("{}/picture", other.origin)),
            redirect("/6", "/5"),
            redirect("/5", "/4"),
            redirect("/4", "/3"),
            redirect("/3", "/2"),
            redirect("/2", "/1"),
            redirect("/1", "/picture"),
            redirect("/loop", "/loop"),
        ],
    );
    let plain = Server::open(
        false,
        vec![
            redirect("/secure", format!("{}/5", server.origin)),
            redirect("/five", format!("{}/4", server.origin)),
        ],
    );
    let reads = Reads::workers(&trusting(), 1, 1, response).unwrap();
    let shown = Some(b"still".to_vec());

    assert_eq!(show(&reads, format!("{}/far", server.origin)), shown);
    assert_eq!(server.asked(), ["/far", "/near"]);
    assert_eq!(other.asked(), ["/picture"]);
    assert_eq!(show(&reads, format!("{}/5", server.origin)), shown);
    assert_eq!(show(&reads, format!("{}/6", server.origin)), None);
    server.asked();
    assert_eq!(show(&reads, format!("{}/loop", server.origin)), None);
    assert_eq!(server.asked(), ["/loop"; 6]);

    let error = still(&trusting(), &format!("{}/loop", server.origin)).unwrap_err();
    assert_eq!(redirect_refused(&error), Some("more than five redirects"));

    // The first address can be on loopback HTTP, and its redirect counts.
    assert_eq!(show(&reads, format!("{}/five", plain.origin)), shown);
    assert_eq!(show(&reads, format!("{}/secure", plain.origin)), None);
}

#[test]
fn each_redirect_of_a_picture_must_lead_to_https() {
    let plain = Server::open(false, vec![redirect("/again", "/picture")]);
    let server = Server::open(
        true,
        vec![
            redirect("/plain", format!("{}/picture", plain.origin)),
            redirect("/second", "/plain"),
        ],
    );
    let reads = Reads::workers(&trusting(), 1, 1, response).unwrap();
    let reason = Some("a redirect must lead to an HTTPS address");
    for path in ["/plain", "/second"] {
        let url = format!("{}{path}", server.origin);
        assert_eq!(show(&reads, url.clone()), None);
        let error = still(&trusting(), &url).unwrap_err();
        assert_eq!(redirect_refused(&error), reason, "{path}: {error}");
    }
    assert!(plain.asked().is_empty(), "a redirect left https");
    let again = still(&trusting(), &format!("{}/again", plain.origin)).unwrap_err();
    assert_eq!(redirect_refused(&again), reason, "{again}");
    assert_eq!(plain.asked(), ["/again"]);
}

#[test]
fn only_redirect_statuses_can_send_a_picture_elsewhere() {
    let target = Server::open(true, vec![]);
    let statuses = [300, 301, 302, 303, 304, 305, 307, 308];
    let client = trusting();
    for secure in [true, false] {
        let routes = statuses.map(|status| {
            (
                format!("/{status}"),
                status,
                format!("{}/picture", target.origin).into_bytes(),
            )
        });
        let server = Server::open(secure, routes.into());
        let seen = statuses.map(|status| {
            let url = format!("{}/{status}", server.origin);
            still(&client, &url).unwrap().status().as_u16()
        });
        assert_eq!(seen, [300, 200, 200, 200, 304, 305, 200, 200]);
        assert_eq!(target.asked(), ["/picture"; 5]);
    }
}

#[test]
fn a_malformed_location_reports_a_redirect_refusal() {
    let client = trusting();
    for secure in [true, false] {
        let server = Server::open(
            secure,
            vec![
                redirect("/invalid", vec![0xff]),
                redirect("/bad", "https://["),
                redirect("/file", "file:///picture"),
                redirect("/empty", ""),
                redirect("/blank", " \t "),
            ],
        );
        for path in ["/invalid", "/bad", "/file", "/empty", "/blank"] {
            let error = still(&client, &format!("{}{path}", server.origin)).unwrap_err();
            assert_eq!(
                redirect_refused(&error),
                Some("a redirect must lead to an HTTPS address"),
                "{error:?}"
            );
        }
    }
}

#[test]
fn the_redirects_of_a_picture_share_one_timeout() {
    let hop = |n: u32| redirect(&format!("/slow/{n}"), format!("/slow/{}", n - 1));
    let server = Server::open(true, (1..=5).map(hop).collect());
    // Each answer comes in time, but the six together do not.
    let error = still(&within(SLOW * 5), &format!("{}/slow/5", server.origin)).unwrap_err();
    assert!(matches!(error, ureq::Error::Timeout(_)), "{error:?}");
    assert_eq!(server.asked()[..2], ["/slow/5", "/slow/4"]);
}
