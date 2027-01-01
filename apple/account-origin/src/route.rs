//! Keep the destinations the grant check resolved, including across a token retry.
//! The door still sees the original URL when it chooses the bearer.
use crate::{Answer, Request, SendDone};
use exact_engine_api::FailureKind;
use std::net::SocketAddr;
use std::os::unix::net::UnixStream;

#[path = "../../src/url_session/relay.rs"]
mod relay;

pub(super) fn pin(mut request: Request, done: SendDone) -> Option<(Request, SendDone, u16)> {
    let Some(peers) = request.peers.take() else {
        return Some((request, done, 0));
    };
    let Ok((proxy, cancel)) = route(&mut request, peers) else {
        done(Answer::Failed {
            kind: FailureKind::Refused,
            message: "Cannot connect to the admitted address".into(),
        });
        return None;
    };
    let finish = move |answer| {
        drop(cancel);
        done(answer);
    };
    Some((request, Box::new(finish), proxy))
}

fn route(
    request: &mut Request,
    peers: std::sync::Arc<[SocketAddr]>,
) -> std::io::Result<(u16, UnixStream)> {
    use std::io::ErrorKind::InvalidInput;
    let peer = peers.first().ok_or(InvalidInput)?;
    let url = url::Url::parse(&request.url).map_err(|_| InvalidInput)?;
    let host = url.host_str().ok_or(InvalidInput)?;
    let (listener, direct) = relay::listen(url.scheme(), host, peer.ip())?;
    let addr = listener.local_addr()?;
    if direct {
        use url::Position::{AfterPort, BeforeHost};
        request
            .headers
            .push(("Host".into(), url[BeforeHost..AfterPort].into()));
        request.url = format!("{}://{addr}{}", url.scheme(), &url[AfterPort..]);
    }
    let (cancel, stop) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("exact-account-relay".into())
        .spawn(move || {
            let _ = relay::forward(listener, &peers, direct, stop);
        })?;
    Ok((if direct { 0 } else { addr.port() }, cancel))
}
