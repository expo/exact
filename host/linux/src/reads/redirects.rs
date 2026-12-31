//! Pictures whose address redirects, from a server on this computer (LLP 1240.003 D1).
use super::*;
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

const WAIT: Duration = Duration::from_secs(10);

/// Serves a picture at `/picture`, and sends every other path of `routes` on.
struct Server {
    origin: String,
    asked: mpsc::Receiver<String>,
}

impl Server {
    fn open(secure: bool, routes: impl FnOnce(&str) -> Vec<(&'static str, String)>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let scheme = if secure { "https" } else { "http" };
        let origin = format!("{scheme}://{}", listener.local_addr().unwrap());
        let routes = routes(&origin);
        let tls = secure.then(tls);
        let (tell, asked) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                stream.set_read_timeout(Some(WAIT)).unwrap();
                match &tls {
                    Some(tls) => {
                        let tls = ServerConnection::new(tls.clone()).unwrap();
                        answer(StreamOwned::new(tls, stream), &routes, &tell);
                    }
                    None => answer::<TcpStream>(stream, &routes, &tell),
                }
            }
        });
        Self { origin, asked }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.try_iter().collect()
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
    routes: &[(&'static str, String)],
    tell: &mpsc::Sender<String>,
) {
    let mut stream = BufReader::new(stream);
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        // A client that refuses the address sends no request.
        if stream.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        if line == "\r\n" {
            break;
        }
        lines.push(line);
    }
    let path = lines[0].split(' ').nth(1).unwrap().to_owned();
    let reply = match routes.iter().find(|(from, _)| *from == path) {
        Some((_, to)) => format!("302 Found\r\nLocation: {to}\r\nContent-Length: 0"),
        None => "200 OK\r\nContent-Length: 5".into(),
    };
    let body = if reply.starts_with("200") {
        "still"
    } else {
        ""
    };
    // The test reads this after the reply.
    tell.send(path).unwrap();
    let reply = format!("HTTP/1.1 {reply}\r\nConnection: close\r\n\r\n{body}");
    let stream = stream.get_mut();
    stream.write_all(reply.as_bytes()).unwrap();
    stream.flush().unwrap();
}

/// The agent of the window, which here trusts the authority of the test server.
fn trusting() -> ureq::Agent {
    let authority = include_bytes!("../../tests/fixtures/tls/local-ca.der");
    let authority = Certificate::from_der(authority);
    let config = agent().config().clone();
    let tls = TlsConfig::builder().root_certs(RootCerts::new_with_certs(&[authority]));
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(config.http_status_as_error())
        .max_redirects(config.max_redirects())
        .max_redirects_will_error(config.max_redirects_will_error())
        .proxy(None)
        .timeout_global(Some(WAIT));
    config = config.tls_config(tls.build());
    crate::http_agent::configured(config.build())
}

fn show(reads: &Reads, url: String) -> Option<Vec<u8>> {
    let (tell, told) = mpsc::channel();
    let answer = Box::new(move |bytes| tell.send(bytes).unwrap());
    assert!(reads.picture(url, answer));
    told.recv_timeout(WAIT).unwrap()
}

#[test]
fn a_picture_shows_behind_at_most_five_https_redirects() {
    let other = Server::open(true, |_| vec![]);
    let server = Server::open(true, |_| {
        vec![
            ("/far", "/near".into()),
            ("/near", format!("{}/picture", other.origin)),
            ("/6", "/5".into()),
            ("/5", "/4".into()),
            ("/4", "/3".into()),
            ("/3", "/2".into()),
            ("/2", "/1".into()),
            ("/1", "/picture".into()),
            ("/loop", "/loop".into()),
        ]
    });
    let plain = Server::open(false, |_| {
        vec![
            ("/secure", format!("{}/5", server.origin)),
            ("/five", format!("{}/4", server.origin)),
        ]
    });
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

    let refused = |path: &str| {
        let error = still(&trusting(), &format!("{}{path}", server.origin)).unwrap_err();
        redirect_refused(&error)
    };
    assert_eq!(refused("/loop"), Some("more than five redirects"));

    // The first address can be on loopback HTTP, and its redirect counts.
    assert_eq!(show(&reads, format!("{}/five", plain.origin)), shown);
    assert_eq!(show(&reads, format!("{}/secure", plain.origin)), None);
}

#[test]
fn each_redirect_of_a_picture_must_lead_to_https() {
    let plain = Server::open(false, |_| vec![("/again", "/picture".into())]);
    let server = Server::open(true, |_| {
        vec![
            ("/plain", format!("{}/picture", plain.origin)),
            ("/second", "/plain".into()),
        ]
    });
    let reads = Reads::workers(&trusting(), 1, 1, response).unwrap();
    let reason = Some("a redirect must lead to an https address");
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
