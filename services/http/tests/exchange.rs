//! Non-blocking [`HttpExchange`] state machine rules: grants, redirects, cross-origin credentials,
//! literal private/metadata IP checks, unlimited replies, and deadline budgets.
use exact_grants::policy::AppGrantPolicy;
use exact_grants::{GrantSet, HttpMethod};
use exact_service_authority::{CapSecSession, DenialReason};
use exact_service_http::{CarrierError, HopOutcome, HopReply, HopTimeout, HttpExchange};
use std::sync::Arc;

fn session(grants: &str) -> CapSecSession {
    let policy = AppGrantPolicy {
        app: GrantSet::parse(grants).unwrap(),
        ..AppGrantPolicy::empty()
    };
    CapSecSession::new(Arc::new(policy.resolve(&Default::default()).unwrap()))
}

#[test]
fn exchange_follows_granted_redirects_strips_credentials_and_blocks_private_literals() {
    let sess = session("net.fetch https://api.example.com\nnet.fetch https://cdn.example.com");
    let mut ex = HttpExchange::new(
        sess.clone(),
        "app",
        "https://api.example.com/start",
        "POST",
        vec![
            ("Authorization".into(), "Bearer secret".into()),
            ("Cookie".into(), "sid=1".into()),
            ("Content-Type".into(), "text/plain".into()),
            ("X-Trace".into(), "keep".into()),
        ],
        b"payload".to_vec(),
        None,
        HopTimeout::Idle,
    )
    .unwrap()
    .with_tag(42);

    let hop1 = ex.next_hop().unwrap();
    assert_eq!(hop1.request.method, HttpMethod::Post);
    assert!(hop1.request.writes);
    assert_eq!(hop1.request.timeout, HopTimeout::Idle);
    assert_eq!(hop1.request.tag, 42);

    let out1 = ex
        .finish_hop(
            hop1,
            HopReply {
                status: 302,
                headers: vec![("Location".into(), "https://cdn.example.com/final".into())],
                body: Vec::new(),
            },
        )
        .unwrap();
    assert!(matches!(out1, HopOutcome::Redirect));

    let hop2 = ex.next_hop().unwrap();
    assert_eq!(hop2.request.url, "https://cdn.example.com/final");
    assert_eq!(hop2.request.method, HttpMethod::Get);
    assert!(!hop2.request.writes);
    assert_eq!(hop2.request.tag, 42);
    assert!(hop2.request.body.is_empty());
    assert_eq!(
        hop2.request.headers,
        vec![("X-Trace".into(), "keep".into())]
    );

    // Replies on native hosts have no 16 MiB cap when max_bytes is None.
    let big = vec![b'a'; (16 << 20) + 1024];
    let out2 = ex
        .finish_hop(
            hop2,
            HopReply {
                status: 200,
                headers: vec![("X-Size".into(), "large".into())],
                body: big.clone(),
            },
        )
        .unwrap();
    let HopOutcome::Complete(resp) = out2 else {
        panic!("expected final response");
    };
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body.len(), big.len());

    // Redirect to an ungranted origin is refused.
    let mut denied = HttpExchange::new(
        sess,
        "app",
        "https://api.example.com/start",
        "GET",
        Vec::new(),
        Vec::new(),
        None,
        HopTimeout::None,
    )
    .unwrap();
    let hop = denied.next_hop().unwrap();
    assert_eq!(hop.request.timeout, HopTimeout::None);
    assert!(!hop.request.writes);
    assert!(matches!(
        denied
            .finish_hop(
                hop,
                HopReply {
                    status: 302,
                    headers: vec![("Location".into(), "https://evil.example.com/x".into())],
                    body: Vec::new(),
                },
            )
            .unwrap(),
        HopOutcome::Redirect
    ));
    let err = denied.next_hop().err().unwrap();
    assert!(matches!(err, CarrierError::Denied(d) if d.reason == DenialReason::OutsideGrant));
}

#[test]
fn seeded_exchange_refuses_metadata_private_literals_and_non_local_plain_http() {
    // Even a wide `https:` or `http:` scheme grant must refuse metadata, RFC1918, loopback
    // literals, localhost, and non-local plain HTTP without needing DNS or a relay.
    let wide = session("net.fetch https:\nnet.fetch http:");
    let rfc1918_a = format!("https://{}/secret", std::net::Ipv4Addr::new(10, 0, 0, 1));
    let rfc1918_b = format!("https://{}/admin", std::net::Ipv4Addr::new(192, 168, 1, 5));
    for blocked in [
        "https://169.254.169.254/latest/meta-data",
        "https://[fd00:ec2::254]/latest/meta-data",
        "https://100.100.100.200/latest/meta-data",
        rfc1918_a.as_str(),
        rfc1918_b.as_str(),
        "https://127.0.0.1:8443/local",
        "https://[::1]:8443/local",
        "https://localhost:8443/local",
        "https://sub.localhost:8443/local",
    ] {
        let mut ex = HttpExchange::new(
            wide.clone(),
            "app",
            blocked,
            "GET",
            Vec::new(),
            Vec::new(),
            None,
            HopTimeout::Idle,
        )
        .unwrap();
        let err = ex.next_hop().err().unwrap();
        assert!(
            matches!(err, CarrierError::Denied(ref d) if d.reason == DenialReason::OutsideGrant),
            "{blocked}: expected OutsideGrant, got {err:?}"
        );
    }

    // Cloud metadata is refused even when explicitly named in grants.
    let meta = session("net.fetch http://169.254.169.254\nnet.fetch local-network development");
    let mut ex = HttpExchange::new(
        meta,
        "app",
        "http://169.254.169.254/latest/meta-data",
        "GET",
        Vec::new(),
        Vec::new(),
        None,
        HopTimeout::Idle,
    )
    .unwrap();
    assert!(matches!(ex.next_hop(), Err(CarrierError::Denied(_))));

    // Explicit loopback IP grant is allowed.
    let loopback = session("net.fetch https://127.0.0.1:8443");
    let mut ex = HttpExchange::new(
        loopback,
        "app",
        "https://127.0.0.1:8443/ok",
        "GET",
        Vec::new(),
        Vec::new(),
        None,
        HopTimeout::Idle,
    )
    .unwrap();
    assert!(ex.next_hop().is_ok());

    // Non-local plain HTTP hostname is refused without DNS.
    let mut ex = HttpExchange::new(
        wide,
        "app",
        "http://example.com/plain",
        "GET",
        Vec::new(),
        Vec::new(),
        None,
        HopTimeout::Idle,
    )
    .unwrap();
    let err = ex.next_hop().err().unwrap();
    assert!(
        matches!(err, CarrierError::Transport(ref msg) if msg.starts_with("Use HTTPS for ")),
        "{err:?}"
    );
}
