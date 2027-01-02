#![forbid(unsafe_code)]
//! Commit-level WebSocket carrier rules shared across hosts for compiled app code (LLP 1279, P11):
//! `net.websocket` grant admission, custom header and subprotocol checks, close-code validation,
//! literal and connect-time resolved-IP SSRF / metadata checks, and the engine-free
//! [`AsyncWebSocketClient`] trait and RFC 6455 wire codec.

pub mod rfc6455;

use exact_grants::policy::APP_PRINCIPAL;
use exact_grants::{is_local_network, origin_of, Grant, Operation, Origin};
use exact_service_authority::{
    sanitize_summary, BudgetDebit, BudgetLease, CapSecSession, DenialReason, DenialRecord,
};
use exact_service_http::{is_disallowed_metadata_ip, is_globally_routable_ip, is_localhost};
use std::collections::BTreeSet;
use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;
use url::Url;

/// Grant suggestion emitted when a granted WebSocket host resolves to a local-network address.
pub const LOCAL_NETWORK_WS_GRANT: &str = "net.websocket local-network";

/// Headers owned by the WebSocket handshake transport (RFC 6455 §4.1).
const FORBIDDEN_WS_HEADERS: [&str; 14] = [
    "connection",
    "content-length",
    "host",
    "keep-alive",
    "proxy-connection",
    "sec-websocket-accept",
    "sec-websocket-extensions",
    "sec-websocket-key",
    "sec-websocket-protocol",
    "sec-websocket-version",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Error returned by WebSocket admission or transport operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketError {
    Denied(DenialRecord),
    InvalidInput(String),
    Transport(String),
}

/// Structured WebSocket error kind matching `EXACT_NET_ERR_*` across every host (P11, P15).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WsErrorKind {
    #[default]
    Other = 0,
    Timeout = 1,
    NoConnection = 2,
    NameNotFound = 3,
    Tls = 4,
    RefusedByGrant = 5,
    Cancelled = 6,
    HttpStatus = 7,
    InvalidInput = 8,
    Protocol = 9,
}

impl WsErrorKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Timeout,
            2 => Self::NoConnection,
            3 => Self::NameNotFound,
            4 => Self::Tls,
            5 => Self::RefusedByGrant,
            6 => Self::Cancelled,
            7 => Self::HttpStatus,
            8 => Self::InvalidInput,
            9 => Self::Protocol,
            _ => Self::Other,
        }
    }

    pub fn classify_message(msg: &str) -> Self {
        let lower = msg.to_ascii_lowercase();
        if lower.contains("timed out") || lower.contains("timeout") {
            Self::Timeout
        } else if lower.contains("cancelled")
            || lower.contains("canceled")
            || lower.contains("dropped")
        {
            Self::Cancelled
        } else if lower.contains("denied")
            || lower.contains("outside grants")
            || lower.contains("use wss for")
            || lower.contains("local-network")
        {
            Self::RefusedByGrant
        } else if lower.contains("dns")
            || lower.contains("unknownhost")
            || lower.contains("cannot find host")
            || lower.contains("name not resolved")
            || lower.contains("no such host")
            || lower.contains("name or service not known")
            || lower.contains("nodename nor servname")
        {
            Self::NameNotFound
        } else if lower.contains("tls")
            || lower.contains("ssl")
            || lower.contains("certificate")
            || lower.contains("x509")
        {
            Self::Tls
        } else if lower.contains("connection refused")
            || lower.contains("cannot connect")
            || lower.contains("connection reset")
            || lower.contains("network is unreachable")
            || lower.contains("broken pipe")
            || lower.contains("offline")
        {
            Self::NoConnection
        } else if lower.contains("handshake") || lower.contains("frame") || lower.contains("utf-8")
        {
            Self::Protocol
        } else {
            Self::Other
        }
    }
}

/// Structured failure delivered by [`WsEvent::Failed`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsFailure {
    pub kind: WsErrorKind,
    pub message: String,
    pub status: Option<u16>,
    pub headers: Vec<(String, String)>,
}

impl WsFailure {
    pub fn new(kind: WsErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            status: None,
            headers: Vec::new(),
        }
    }

    pub fn classified(message: impl Into<String>) -> Self {
        let message = message.into();
        let kind = WsErrorKind::classify_message(&message);
        Self {
            kind,
            message,
            status: None,
            headers: Vec::new(),
        }
    }

    pub fn http_status(
        status: u16,
        headers: Vec<(String, String)>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind: WsErrorKind::HttpStatus,
            message: message.into(),
            status: Some(status),
            headers,
        }
    }
}

impl From<String> for WsFailure {
    fn from(message: String) -> Self {
        Self::classified(message)
    }
}

impl From<&str> for WsFailure {
    fn from(message: &str) -> Self {
        Self::classified(message)
    }
}

impl SocketError {
    pub fn kind(&self) -> WsErrorKind {
        match self {
            Self::Denied(_) => WsErrorKind::RefusedByGrant,
            Self::InvalidInput(_) => WsErrorKind::InvalidInput,
            Self::Transport(msg) => WsErrorKind::classify_message(msg),
        }
    }

    pub fn to_failure(&self) -> WsFailure {
        WsFailure::new(self.kind(), self.user_message())
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::Denied(d) => {
                if let Some(grant) = &d.suggested_minimal_grant {
                    format!(
                        "{} (denied: {}; add `{grant}` to app.json)",
                        d.operation_summary, d.cap
                    )
                } else {
                    format!("{} (denied: {})", d.operation_summary, d.cap)
                }
            }
            Self::InvalidInput(msg) | Self::Transport(msg) => msg.clone(),
        }
    }
}

impl fmt::Display for SocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message())
    }
}

impl std::error::Error for SocketError {}

/// Wire kind of a WebSocket message or control frame exposed to app code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WsMessageKind {
    Text,
    Binary,
    Ping,
    Pong,
}

/// One WebSocket message or control frame crossing the boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsFrame {
    pub kind: WsMessageKind,
    pub payload: Vec<u8>,
}

/// Admitted outbound WebSocket handshake parameters handed to an [`AsyncWebSocketClient`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketOpenRequest {
    pub url: String,
    pub origin: Origin,
    pub headers: Vec<(String, String)>,
    pub protocols: Vec<String>,
}

/// Server handshake details reported once a WebSocket upgrades cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsOpened {
    pub protocol: String,
    pub headers: Vec<(String, String)>,
}

/// Asynchronous events delivered by an [`AsyncWebSocketClient`] for one socket.
///
/// `Closed` or `Failed` is delivered at most once, and is always the last event for that socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsEvent {
    Opened(WsOpened),
    Message(WsFrame),
    /// Complete messages from one transport read, in wire order.
    Messages(Vec<WsFrame>),
    /// One read of complete messages for a library that accepts the packed representation.
    Packed(Vec<u8>),
    Sent {
        seq: u64,
        ok: bool,
        reason: String,
    },
    Closed {
        code: u16,
        reason: String,
        clean: bool,
    },
    Failed(WsFailure),
}

impl WsEvent {
    /// Android and Apple pass a sequence of (kind, little-endian byte count, payload).
    /// A malformed batch is refused before any of its frames reach the reader.
    pub fn decode_messages(mut bytes: &[u8]) -> Self {
        fn next(bytes: &mut &[u8]) -> Option<WsFrame> {
            let (&kind, rest) = bytes.split_first()?;
            let kind = match kind {
                1 => WsMessageKind::Text,
                2 => WsMessageKind::Binary,
                4 => WsMessageKind::Pong,
                _ => return None,
            };
            let (len, rest) = rest.split_first_chunk()?;
            let (data, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
            *bytes = rest;
            Some(WsFrame {
                kind,
                payload: data.to_vec(),
            })
        }
        let mut frames = Vec::new();
        loop {
            let Some(frame) = next(&mut bytes) else {
                return Self::Failed(WsFailure::new(
                    WsErrorKind::Protocol,
                    "invalid WebSocket message batch",
                ));
            };
            frames.push(frame);
            if bytes.is_empty() {
                return Self::Messages(frames);
            }
        }
    }
}

/// Event sink for one WebSocket connection. May be called from any transport thread.
pub type OnWsEvent = Arc<dyn Fn(WsEvent) + Send + Sync>;

/// One library opening's asynchronous WebSocket client (P12: no process-wide mutable state).
///
/// Dropping the client closes every open socket and releases its worker/pool resources.
/// A reader grants either individual messages or one transport read at a time. No
/// further read starts while the application still holds the last batch.
pub trait AsyncWebSocketClient: Send + Sync {
    /// Start an outbound WebSocket handshake for `id` (unique within this client).
    fn connect(&self, id: u64, req: SocketOpenRequest, on_event: OnWsEvent);

    /// Send one frame (`Text`, `Binary`, or `Ping`) with caller sequence `seq`.
    /// Must invoke `on_event(WsEvent::Sent { seq, ok, reason })` once handed to the transport or
    /// rejected.
    fn send(&self, id: u64, seq: u64, frame: WsFrame);

    /// Grant `credits` more incoming message permits for `id`.
    fn read(&self, id: u64, credits: u32);

    /// Deliver the first nonempty group of complete messages. Never wait to fill it.
    fn read_batch(&self, id: u64);

    /// Initiate the RFC 6455 closing handshake with validated `(code, reason)`.
    fn close(&self, id: u64, code: u16, reason: String);

    /// Abort and tear down `id` immediately without waiting for a closing handshake.
    fn drop_socket(&self, id: u64);
}

/// An admitted WebSocket handshake holding its authority budget lease.
pub struct AdmittedSocket {
    pub request: SocketOpenRequest,
    lease: BudgetLease,
}

impl AdmittedSocket {
    pub fn lease(&self) -> &BudgetLease {
        &self.lease
    }

    pub fn into_parts(self) -> (SocketOpenRequest, BudgetLease) {
        (self.request, self.lease)
    }
}

/// Validate RFC 9110 header syntax and forbid WebSocket transport-owned handshake headers.
pub fn check_ws_headers(headers: &[(String, String)]) -> Result<(), SocketError> {
    for (name, value) in headers {
        let token = is_http_token(name);
        if !token || value.bytes().any(|b| b.is_ascii_control() && b != b'\t') {
            return Err(SocketError::InvalidInput(format!(
                "invalid WebSocket header {name:?}"
            )));
        }
        let lower = name.to_ascii_lowercase();
        if FORBIDDEN_WS_HEADERS.contains(&lower.as_str()) {
            return Err(SocketError::InvalidInput(format!(
                "the transport sets the `{lower}` WebSocket header"
            )));
        }
    }
    Ok(())
}

/// Validate RFC 6455 subprotocol tokens (non-empty HTTP tokens, no duplicates).
pub fn check_ws_protocols(protocols: &[String]) -> Result<(), SocketError> {
    let mut seen = BTreeSet::new();
    for proto in protocols {
        if !is_http_token(proto) {
            return Err(SocketError::InvalidInput(format!(
                "invalid WebSocket subprotocol {proto:?}"
            )));
        }
        if !seen.insert(proto.as_str()) {
            return Err(SocketError::InvalidInput(format!(
                "duplicate WebSocket subprotocol {proto:?}"
            )));
        }
    }
    Ok(())
}

/// Validate an application-chosen WebSocket close code and UTF-8 reason (RFC 6455 §7.4 / WHATWG).
pub fn validate_close(code: u16, reason: &str) -> Result<(), SocketError> {
    if code != 1000 && !(3000..=4999).contains(&code) {
        return Err(SocketError::InvalidInput(format!(
            "WebSocket close code must be 1000 or in 3000..=4999 (got {code})"
        )));
    }
    if reason.len() > 123 {
        return Err(SocketError::InvalidInput(format!(
            "WebSocket close reason exceeds 123 UTF-8 bytes (got {})",
            reason.len()
        )));
    }
    Ok(())
}

/// Admit an outbound WebSocket connection against `net.websocket` grants, header/subprotocol
/// syntax, literal private/metadata IP checks, and plain `ws://` local-network rules.
pub fn admit_websocket(
    session: &CapSecSession,
    principal: &str,
    url: &str,
    headers: Vec<(String, String)>,
    protocols: Vec<String>,
) -> Result<AdmittedSocket, SocketError> {
    check_ws_headers(&headers)?;
    check_ws_protocols(&protocols)?;
    let (origin, normalized_url) = parse_ws_origin(url)?;
    let epoch = session.session_epoch();
    let op = Operation::WebSocket {
        origin: origin.clone(),
    };
    let debit = BudgetDebit {
        calls: 1,
        request_bytes: header_bytes(&headers) as u64,
        response_bytes: 0,
        bytes_out: header_bytes(&headers) as u64,
        hold_concurrency: true,
    };
    let lease = session
        .authorize_at_epoch(principal, &op, debit, Some(epoch))
        .map_err(SocketError::Denied)?;
    check_ws_host_without_dns(session, principal, &origin)?;
    Ok(AdmittedSocket {
        request: SocketOpenRequest {
            url: normalized_url,
            origin,
            headers,
            protocols,
        },
        lease,
    })
}

/// Check every address that the name of `origin` resolved to, and return those to dial, in the
/// order given. Dial these and do not look the name up again, because a second answer can differ.
pub fn check_ws_resolved_ips(
    session: &CapSecSession,
    principal: &str,
    origin: &Origin,
    ips: &[IpAddr],
) -> Result<Vec<IpAddr>, SocketError> {
    if ips.is_empty() {
        return Err(SocketError::Transport(
            "DNS resolution returned no addresses".into(),
        ));
    }
    for &ip in ips {
        if let Err(suggested_minimal_grant) = check_ws_resolved_ip(session, principal, origin, ip) {
            let denial = DenialRecord {
                turn_id: session.turn_id(),
                principal: principal.to_string(),
                cap: "net.websocket".into(),
                operation_summary: sanitize_summary(&format!(
                    "resolved-ip blocked {} -> {ip}",
                    origin.host
                )),
                reason: DenialReason::OutsideGrant,
                untrusted: true,
                suggested_minimal_grant,
            };
            session.emit_denial(&denial);
            return Err(SocketError::Denied(denial));
        }
    }
    ws_addresses_in_place(origin, ips)
}

fn check_ws_host_without_dns(
    session: &CapSecSession,
    principal: &str,
    origin: &Origin,
) -> Result<(), SocketError> {
    let bare = origin.host.trim_matches(['[', ']']);
    if is_localhost(bare) {
        // Explicit `net.websocket ws://localhost:<port>` (or `wss://localhost:<port>`) was already
        // authorized by `session.authorize_at_epoch` against the exact `origin`, so do not reject
        // it when only `localhost` (and not `127.0.0.1`) is listed in `app.json`.
        return Ok(());
    }
    if let Ok(ip) = bare.parse::<IpAddr>() {
        check_ws_resolved_ips(session, principal, origin, &[ip])?;
        return Ok(());
    }
    if origin.scheme == "ws" && !is_local_network(&origin.host, true) {
        return Err(SocketError::Transport(format!(
            "Use WSS for {}. Plain WS needs a local name and a local address",
            origin.host
        )));
    }
    Ok(())
}

fn check_ws_resolved_ip(
    session: &CapSecSession,
    principal: &str,
    req_origin: &Origin,
    ip: IpAddr,
) -> Result<(), Option<String>> {
    if is_globally_routable_ip(ip) {
        return Ok(());
    }
    if is_disallowed_metadata_ip(ip) {
        return Err(None);
    }
    let ip_host = host_of(ip);
    let ip_origin = Origin::new(&req_origin.scheme, &ip_host, req_origin.port);
    let session_grant = session.session_grant_snapshot();
    let app_grants = &session.policy().policy().app;
    let pkg_grants = session.policy().grants_for_principal(principal);
    let admits_ip = |grants: &exact_grants::GrantSet| {
        grants.iter().any(|g| match g {
            Grant::WebSocket(o) => {
                o == &ip_origin
                    || (ip.is_loopback() && o == req_origin && is_localhost(&req_origin.host))
            }
            Grant::WebSocketLocalNetwork { loopback } => {
                matches!(ip_origin.scheme.as_str(), "ws" | "wss")
                    && is_local_network(&ip_host, *loopback)
            }
            _ => false,
        })
    };
    if !admits_ip(app_grants) {
        return Err(
            (principal == APP_PRINCIPAL && needs_local_network(req_origin, ip))
                .then(|| LOCAL_NETWORK_WS_GRANT.into()),
        );
    }
    if !admits_ip(pkg_grants) || !admits_ip(&session_grant) {
        return Err(None);
    }
    Ok(())
}

/// Plain `ws://` reaches only the place that its name belongs to: this device or the local network
/// (LLP 1133.036 D5).
fn ws_addresses_in_place(origin: &Origin, ips: &[IpAddr]) -> Result<Vec<IpAddr>, SocketError> {
    if origin.scheme != "ws" {
        return Ok(ips.to_vec());
    }
    let place = |host: &str| is_local_network(host, true).then(|| is_local_network(host, false));
    let named = match is_localhost(&origin.host) {
        true => Some(false),
        false => place(&origin.host),
    };
    let mut kept = ips.to_vec();
    kept.retain(|ip| named.is_some() && named == place(&host_of(*ip)));
    if kept.is_empty() {
        return Err(SocketError::Transport(format!(
            "Use WSS for {} at {}. Plain WS needs a local name and a local address",
            origin.host, ips[0]
        )));
    }
    Ok(kept)
}

fn needs_local_network(origin: &Origin, ip: IpAddr) -> bool {
    is_local_network(&host_of(ip), false)
        && (origin.scheme != "ws" || is_local_network(&origin.host, false))
}

fn parse_ws_origin(url: &str) -> Result<(Origin, String), SocketError> {
    let parsed_url =
        Url::parse(url).map_err(|e| SocketError::InvalidInput(format!("bad URL: {e}")))?;
    if !parsed_url.username().is_empty() || parsed_url.password().is_some() {
        return Err(SocketError::InvalidInput(
            "URL must not contain userinfo".into(),
        ));
    }
    let parsed = origin_of(url).map_err(|e| SocketError::InvalidInput(format!("bad URL: {e}")))?;
    if !matches!(parsed.scheme.as_str(), "ws" | "wss") {
        return Err(SocketError::InvalidInput(
            "WebSocket requires ws or wss URL".into(),
        ));
    }
    Ok((parsed, parsed_url.into()))
}

fn is_http_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn header_bytes(headers: &[(String, String)]) -> usize {
    headers.iter().fold(0usize, |n, (k, v)| {
        n.saturating_add(k.len()).saturating_add(v.len())
    })
}

fn host_of(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}
