//! Background HTTP transfer types and grant admission shared across hosts (LLP 1279, P11, P12).
//!
//! Each native host persists transfer records across launches (Apple `URLSession` background
//! configurations, Android `JobScheduler`/`JobService`, desktop journaled transfers), while the
//! web refuses background transfers because a browser terminates fetches when the tab closes.

use crate::address::check_host_without_dns;
use crate::{check_request_headers, prepare_hop_admission, CarrierError};
use exact_grants::HttpMethod;
use exact_service_authority::CapSecSession;
use std::sync::Arc;

/// Whether a background transfer downloads to or uploads from a local file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferDirection {
    Download,
    Upload,
}

impl TransferDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Upload => "upload",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "download" => Some(Self::Download),
            "upload" => Some(Self::Upload),
            _ => None,
        }
    }
}

/// Lifecycle state of one persisted background transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferState {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TransferState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Admitted background transfer request handed to a host [`BackgroundTransferBackend`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferSpec {
    pub id: String,
    pub direction: TransferDirection,
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub file_path: String,
}

/// Current snapshot of a background transfer returned by `start`, `list`, and `status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferInfo {
    pub id: String,
    pub direction: TransferDirection,
    pub url: String,
    pub file_path: String,
    pub state: TransferState,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub status: Option<u16>,
    pub error: Option<String>,
}

/// Kind of incremental event delivered for an active background transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferEventKind {
    Progress,
    Completed,
    Failed,
    Cancelled,
}

/// Event delivered to the app library as a background transfer progresses or ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferUpdate {
    pub id: String,
    pub kind: TransferEventKind,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub status: Option<u16>,
    pub error: Option<String>,
}

/// Callback invoked from any host thread when a background transfer progresses or ends.
pub type OnTransferUpdate = Arc<dyn Fn(TransferUpdate) + Send + Sync>;

/// Host implementation of background HTTP file transfers surviving suspension and relaunch.
pub trait BackgroundTransferBackend: Send + Sync {
    /// Register or replace the active progress/completion listener for the current opening.
    fn set_listener(&self, on_update: OnTransferUpdate);

    /// Start and persist a background download or upload.
    fn start(&self, spec: TransferSpec) -> Result<TransferInfo, String>;

    /// Return all known active and recently completed transfers persisted for this app/session.
    fn list(&self) -> Result<Vec<TransferInfo>, String>;

    /// Return the current snapshot for transfer `id`, or `None` if unknown.
    fn status(&self, id: &str) -> Result<Option<TransferInfo>, String>;

    /// Cancel an active transfer by `id`. Returns `true` if the transfer existed.
    fn cancel(&self, id: &str) -> Result<bool, String>;
}

/// Admit a background transfer against `net.fetch` grants, header validation, method-override
/// checks, and literal private/metadata IP restrictions before handing it to the host daemon.
pub fn admit_transfer(
    session: &CapSecSession,
    principal: &str,
    method_str: &str,
    url: &str,
    mut headers: Vec<(String, String)>,
) -> Result<(HttpMethod, String, Vec<(String, String)>), CarrierError> {
    check_request_headers(&headers)?;
    let method = HttpMethod::parse(method_str).ok_or_else(|| {
        CarrierError::InvalidInput(format!("unsupported HTTP method `{method_str}`"))
    })?;
    let epoch = session.session_epoch();
    let (origin, normalized_url, _lease) = prepare_hop_admission(
        session,
        principal,
        epoch,
        url,
        method,
        &mut headers,
        0,
        0,
        None,
        None,
    )?;
    check_host_without_dns(session, principal, &origin, method)?;
    Ok((method, normalized_url, headers))
}
