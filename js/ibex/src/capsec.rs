//! Three-gate CapSec session runtime for `exact-js-ibex` (`Ibex design record 0013` §4, `Ibex design record 0013.000` §3.4–3.5).
//!
//! Architecture:
//! - Immutable `Arc<ResolvedPolicy>` serves lock-free Gate 1 load-time checks.
//! - Tightly scoped `Arc<Mutex<LiveSessionState>>` holds the live narrowed `session_grant`,
//!   `session_epoch`, turn-resettable cumulative budget counters, and active `in_flight` gauges.
//! - `Mutex<LiveSessionState>` is NEVER held while calling [`DenialSink`], [`Vm`], or host
//!   transport callbacks.
//! - Every [`BudgetLease`] is tagged with `session_epoch` so `reset_turn()` preserves active
//!   in-flight counts while stale drops after `reset_session()` / `revoke_all()` are no-ops.

use exact_grants::policy::{
    ApprovedDeployRecord, CarrierBudgetSpec, ResolvedPolicy, APP_PRINCIPAL,
};
use exact_grants::{GrantSet, HttpMethod, Operation, Origin};
#[cfg(feature = "vm")]
use ibex_vm::cap_table::RevocationEpoch;
#[cfg(feature = "vm")]
use ibex_vm::Vm;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[cfg(feature = "vm")]
mod vm_bridge;
#[cfg(feature = "vm")]
pub use vm_bridge::CapSecResolver;
#[cfg(feature = "vm")]
pub(crate) use vm_bridge::{
    cap_denied_js, http_bytes, http_headroom, http_options, http_response_js, js_str,
    wrap_frozen_binding,
};

macro_rules! budget_families {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        enum CapFamily {
            $($variant),+
        }

        impl CapFamily {
            const COUNT: usize = [$($name),+].len();

            fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }
    };
}

budget_families! {
    NetFetch => "net.fetch",
    NetWebSocket => "net.websocket",
    FsRead => "fs.read",
    FsWrite => "fs.write",
    EnvRead => "env.read",
    SqliteOpen => "sqlite.open",
    SecretKeep => "secret.keep",
    StorageKv => "storage.kv",
    NativeModule => "native.module",
}

impl CapFamily {
    fn from_op(op: &Operation) -> Self {
        match op {
            Operation::Fetch { .. } | Operation::FetchMethod { .. } => Self::NetFetch,
            Operation::WebSocket { .. } => Self::NetWebSocket,
            Operation::FsRead { .. } => Self::FsRead,
            Operation::FsWrite { .. } => Self::FsWrite,
            Operation::EnvRead { .. } => Self::EnvRead,
            Operation::SqliteOpen { .. } => Self::SqliteOpen,
            Operation::SecretKeep { .. } => Self::SecretKeep,
            Operation::StorageKv { .. } => Self::StorageKv,
            Operation::NativeModule { .. } => Self::NativeModule,
        }
    }
}

/// Machine-readable denial reason matching frozen JS `err.reason` (`Ibex design record 0013` §3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenialReason {
    OutsideGrant,
    MethodDenied,
    BudgetExhausted,
    Revoked,
    Cancelled,
}

impl DenialReason {
    /// Canonical JS `err.reason` string.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutsideGrant => "outside_grant",
            Self::MethodDenied => "method_denied",
            Self::BudgetExhausted => "budget_exhausted",
            Self::Revoked => "revoked",
            Self::Cancelled => "cancelled",
        }
    }
}

/// The one suggestion that the app reads too: its own grants name the host, but not the place that
/// the name leads to.
pub(crate) const LOCAL_NETWORK_GRANT: &str = "net.fetch local-network";

/// Structured host diagnostic emitted on capability denial (`Ibex design record 0013` §3.6, `Ibex design record 0013.000` §3.4).
///
/// Guest-originated arguments are ALWAYS marked `untrusted: true` and NEVER auto-promoted
/// into trusted policy suggestions; `suggested_minimal_grant` is strictly `None` for every
/// non-`"app"` principal and omitted unless derived from parsed, sanitized inputs for `"app"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenialRecord {
    pub turn_id: u64,
    pub principal: String,
    pub cap: String,
    pub operation_summary: String,
    pub reason: DenialReason,
    pub untrusted: bool,
    pub suggested_minimal_grant: Option<String>,
}

/// Host observer for structured capability denials. Always invoked AFTER dropping internal locks.
pub trait DenialSink: Send + Sync {
    fn on_denial(&self, record: &DenialRecord);
}

/// Resource debit requested at Gate 3 admission.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BudgetDebit {
    pub calls: u64,
    pub request_bytes: u64,
    pub response_bytes: u64,
    pub bytes_out: u64,
    pub hold_concurrency: bool,
}

impl BudgetDebit {
    /// Standard single-call debit holding one concurrency slot until the [`BudgetLease`] drops.
    pub fn one_call() -> Self {
        Self {
            calls: 1,
            request_bytes: 0,
            response_bytes: 0,
            bytes_out: 0,
            hold_concurrency: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct BudgetUsage {
    calls: u64,
    request_bytes: u64,
    response_bytes: u64,
    bytes_out: u64,
    in_flight: u32,
}

impl BudgetUsage {
    fn can_admit(&self, spec: &CarrierBudgetSpec, debit: BudgetDebit) -> bool {
        if let Some(max) = spec.max_calls {
            if self.calls.saturating_add(debit.calls) > max {
                return false;
            }
        }
        if let Some(max) = spec.max_request_bytes {
            if self.request_bytes.saturating_add(debit.request_bytes) > max {
                return false;
            }
        }
        if let Some(max) = spec.max_response_bytes {
            if self.response_bytes.saturating_add(debit.response_bytes) > max {
                return false;
            }
        }
        if let Some(max) = spec.max_bytes_out {
            if self.bytes_out.saturating_add(debit.bytes_out) > max {
                return false;
            }
        }
        if debit.hold_concurrency {
            if let Some(max) = spec.max_concurrent {
                if self.in_flight.saturating_add(1) > max {
                    return false;
                }
            }
        }
        true
    }

    fn apply(&mut self, debit: BudgetDebit) {
        self.calls = self.calls.saturating_add(debit.calls);
        self.request_bytes = self.request_bytes.saturating_add(debit.request_bytes);
        self.response_bytes = self.response_bytes.saturating_add(debit.response_bytes);
        self.bytes_out = self.bytes_out.saturating_add(debit.bytes_out);
        if debit.hold_concurrency {
            self.in_flight = self.in_flight.saturating_add(1);
        }
    }

    fn reset_cumulative(&mut self) {
        self.calls = 0;
        self.request_bytes = 0;
        self.response_bytes = 0;
        self.bytes_out = 0;
        // Intentionally preserves `in_flight` across `reset_turn()`.
    }
}

struct LiveSessionState {
    session_grant: GrantSet,
    session_epoch: u64,
    turn_id: u64,
    revoked: bool,
    app_accounts: [BudgetUsage; CapFamily::COUNT],
    pkg_accounts: BTreeMap<Arc<str>, [BudgetUsage; CapFamily::COUNT]>,
}

impl LiveSessionState {
    // Check both budgets before changing either account. The lease shares
    // the package key so later calls and drops need no new strings.
    fn debit(
        &mut self,
        principal: &str,
        family: CapFamily,
        debit: BudgetDebit,
        app_limit: Option<&CarrierBudgetSpec>,
        package_limit: Option<&CarrierBudgetSpec>,
    ) -> Result<(), DenialReason> {
        let index = family as usize;
        let app = &mut self.app_accounts[index];
        if app_limit.is_some_and(|limit| !app.can_admit(limit, debit)) {
            return Err(DenialReason::BudgetExhausted);
        }
        if principal == APP_PRINCIPAL {
            app.apply(debit);
            return Ok(());
        }
        if let Some(accounts) = self.pkg_accounts.get_mut(principal) {
            if package_limit.is_some_and(|limit| !accounts[index].can_admit(limit, debit)) {
                return Err(DenialReason::BudgetExhausted);
            }
            app.apply(debit);
            accounts[index].apply(debit);
            return Ok(());
        }
        if package_limit.is_some_and(|limit| !BudgetUsage::default().can_admit(limit, debit)) {
            return Err(DenialReason::BudgetExhausted);
        }
        app.apply(debit);
        let mut accounts = [BudgetUsage::default(); CapFamily::COUNT];
        accounts[index].apply(debit);
        self.pkg_accounts.insert(Arc::from(principal), accounts);
        Ok(())
    }
}

/// RAII concurrency lease tagged with `session_epoch` (`Ibex design record 0013.000` §3.4).
///
/// Dropping a lease decrements `in_flight` ONLY when `LiveSessionState::session_epoch` still
/// matches the epoch at acquisition time, preventing stale drops after `reset_session()` or
/// `revoke_all()` from corrupting newer sessions.
pub struct BudgetLease {
    live: Arc<Mutex<LiveSessionState>>,
    session_epoch: u64,
    /// `None` represents [`APP_PRINCIPAL`]; `Some` shares the package key stored in `pkg_accounts`.
    pkg_principal: Option<Arc<str>>,
    family: CapFamily,
    holding_concurrency: bool,
}

impl BudgetLease {
    /// Epoch under which this lease was minted.
    pub fn session_epoch(&self) -> u64 {
        self.session_epoch
    }

    #[inline]
    fn principal(&self) -> &str {
        self.pkg_principal.as_deref().unwrap_or(APP_PRINCIPAL)
    }
}

impl Drop for BudgetLease {
    fn drop(&mut self) {
        if !self.holding_concurrency {
            return;
        }
        let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if state.session_epoch != self.session_epoch {
            return;
        }
        let f = self.family as usize;
        state.app_accounts[f].in_flight = state.app_accounts[f].in_flight.saturating_sub(1);
        if let Some(pkg) = self.pkg_principal.as_deref() {
            if let Some(accounts) = state.pkg_accounts.get_mut(pkg) {
                accounts[f].in_flight = accounts[f].in_flight.saturating_sub(1);
            }
        }
    }
}

/// Result returned by [`CapSecSession::revoke_all`].
#[cfg(feature = "vm")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevocationReport {
    pub session_epoch: u64,
    pub vm_epoch: RevocationEpoch,
}

/// Shared session authority coordinator across Gate 1 (static policy), Gate 2 (capability
/// minting), and Gate 3 (live narrowed `session_grant` + hierarchical carrier budgets).
#[derive(Clone)]
pub struct CapSecSession {
    policy: Arc<ResolvedPolicy>,
    approval: Option<ApprovedDeployRecord>,
    live: Arc<Mutex<LiveSessionState>>,
    denial_sink: Option<Arc<dyn DenialSink>>,
}

impl CapSecSession {
    /// Create a new live session initialized with `session_grant = policy.policy().app`.
    pub fn new(policy: Arc<ResolvedPolicy>) -> Self {
        let initial_session = policy.policy().app.clone();
        Self {
            policy,
            approval: None,
            live: Arc::new(Mutex::new(LiveSessionState {
                session_grant: initial_session,
                session_epoch: 1,
                turn_id: 1,
                revoked: false,
                app_accounts: [BudgetUsage::default(); CapFamily::COUNT],
                pkg_accounts: BTreeMap::new(),
            })),
            denial_sink: None,
        }
    }

    /// Attach an install/OTA [`ApprovedDeployRecord`] checked fail-closed at Gate 1.
    pub fn with_approval_record(mut self, record: ApprovedDeployRecord) -> Self {
        self.approval = Some(record);
        self
    }

    /// Attach a host [`DenialSink`] invoked strictly AFTER dropping internal mutex locks.
    pub fn with_denial_sink(mut self, sink: Arc<dyn DenialSink>) -> Self {
        self.denial_sink = Some(sink);
        self
    }

    /// Lock-free immutable reference to the resolved policy ceiling.
    pub fn policy(&self) -> &Arc<ResolvedPolicy> {
        &self.policy
    }

    /// Optional Gate 1 deploy approval record.
    pub fn approval_record(&self) -> Option<&ApprovedDeployRecord> {
        self.approval.as_ref()
    }

    /// Current session epoch (bumped on `reset_session()` and `revoke_all()`).
    pub fn session_epoch(&self) -> u64 {
        let state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        state.session_epoch
    }

    /// Current turn identifier (incremented on `reset_turn()`).
    pub fn turn_id(&self) -> u64 {
        let state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        state.turn_id
    }

    /// Snapshot of currently active `in_flight` count for `(principal, family)`.
    pub fn in_flight_count(&self, principal: &str, family: &str) -> u32 {
        let Some(fam) = CapFamily::from_name(family) else {
            return 0;
        };
        let state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if principal == APP_PRINCIPAL {
            state.app_accounts[fam as usize].in_flight
        } else {
            state
                .pkg_accounts
                .get(principal)
                .map_or(0, |accounts| accounts[fam as usize].in_flight)
        }
    }

    /// Narrow the live `session_grant` for subsequent Gate-3 calls (zero `.ibc` recompilation).
    /// Fails closed if `narrowed` exceeds the static `app` policy ceiling.
    pub fn set_session_grant(&self, narrowed: GrantSet) -> Result<(), String> {
        if !self.policy.policy().app.subsumes(&narrowed) {
            return Err("session_grant cannot widen beyond static app policy ceiling".into());
        }
        let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if state.revoked {
            return Err("cannot update session_grant on a revoked session".into());
        }
        state.session_grant = narrowed;
        Ok(())
    }

    /// Clone of the active `session_grant` (used by carriers performing dual FS realization).
    pub fn session_grant_snapshot(&self) -> GrantSet {
        let state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        state.session_grant.clone()
    }

    /// Advance to the next turn: resets cumulative counters while PRESERVING `session_epoch`
    /// and active `in_flight` concurrency gauges (`Ibex design record 0013.000` §3.4).
    pub fn reset_turn(&self) {
        let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        state.turn_id = state.turn_id.saturating_add(1);
        for acc in &mut state.app_accounts {
            acc.reset_cumulative();
        }
        for accounts in state.pkg_accounts.values_mut() {
            for acc in accounts {
                acc.reset_cumulative();
            }
        }
    }

    /// Start a fresh session epoch: clears all accounts, restores `session_grant` to the
    /// static `app` ceiling, clears `revoked`, and bumps `session_epoch` so stale
    /// [`BudgetLease`] drops from the old session become safe no-ops.
    pub fn reset_session(&self) -> u64 {
        let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
        state.session_epoch = state.session_epoch.saturating_add(1);
        state.turn_id = 1;
        state.revoked = false;
        state.session_grant = self.policy.policy().app.clone();
        state.app_accounts = [BudgetUsage::default(); CapFamily::COUNT];
        state.pkg_accounts.clear();
        state.session_epoch
    }

    /// Gate 3 admission & atomic hierarchical budget debit (`Ibex design record 0013` §4, `Ibex design record 0013.000` §3.4).
    ///
    /// Admits iff `!revoked && app.permits(op) && pkg.permits(op) && session.permits(op)` AND
    /// BOTH package and parent app carrier budgets can accommodate `debit`.
    /// Drops `Mutex<LiveSessionState>` BEFORE notifying [`DenialSink`].
    pub fn authorize_op(
        &self,
        principal: &str,
        op: &Operation,
        debit: BudgetDebit,
    ) -> Result<BudgetLease, DenialRecord> {
        self.authorize_at_epoch(principal, op, debit, None)
    }

    pub(crate) fn authorize_at_epoch(
        &self,
        principal: &str,
        op: &Operation,
        debit: BudgetDebit,
        expected: Option<u64>,
    ) -> Result<BudgetLease, DenialRecord> {
        let fam = CapFamily::from_op(op);
        let family = fam.as_str();
        let app_grants = &self.policy.policy().app;
        let pkg_grants = self.policy.grants_for_principal(principal);
        let app_budget = self.policy.app_budget(family);
        let pkg_budget = self.policy.package_budget(principal, family);

        let result: Result<BudgetLease, DenialRecord> = {
            let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
            if state.revoked || expected.is_some_and(|epoch| epoch != state.session_epoch) {
                Err(build_denial(
                    state.turn_id,
                    principal,
                    family,
                    op,
                    DenialReason::Revoked,
                ))
            } else if !app_grants.permits(op)
                || !pkg_grants.permits(op)
                || !state.session_grant.permits(op)
            {
                let reason =
                    classify_grant_denial(op, app_grants, pkg_grants, &state.session_grant);
                Err(build_denial(state.turn_id, principal, family, op, reason))
            } else {
                state
                    .debit(principal, fam, debit, app_budget, pkg_budget)
                    .map(|()| BudgetLease {
                        live: self.live.clone(),
                        session_epoch: state.session_epoch,
                        pkg_principal: (principal != APP_PRINCIPAL).then(|| {
                            let (key, _) = state.pkg_accounts.get_key_value(principal).unwrap();
                            Arc::clone(key)
                        }),
                        family: fam,
                        holding_concurrency: debit.hold_concurrency,
                    })
                    .map_err(|reason| build_denial(state.turn_id, principal, family, op, reason))
            }
        };

        // MutexGuard is strictly dropped before notifying external DenialSink!
        if let Err(ref record) = result {
            self.emit_denial(record);
        }
        result
    }

    /// Debit additional response bytes (e.g., before buffering an HTTP response body) against
    /// BOTH package and parent app `maxResponseBytes` budgets without taking a new concurrency slot.
    pub(crate) fn debit_response_bytes(
        &self,
        lease: &BudgetLease,
        bytes: u64,
    ) -> Result<(), DenialRecord> {
        let debit = BudgetDebit {
            response_bytes: bytes,
            ..BudgetDebit::default()
        };
        self.debit(lease, debit)
    }

    /// Debit what an admitted operation uses as it goes. An empty debit only checks that the
    /// lease still holds.
    pub(crate) fn debit(
        &self,
        lease: &BudgetLease,
        debit: BudgetDebit,
    ) -> Result<(), DenialRecord> {
        let fam = lease.family;
        let family = fam.as_str();
        let principal = lease.principal();
        let res = {
            let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
            let result = if state.revoked || state.session_epoch != lease.session_epoch {
                Err(DenialReason::Revoked)
            } else if debit == BudgetDebit::default() {
                Ok(())
            } else {
                state.debit(
                    principal,
                    fam,
                    debit,
                    self.policy.app_budget(family),
                    self.policy.package_budget(principal, family),
                )
            };
            result.map_err(|reason| DenialRecord {
                turn_id: state.turn_id,
                principal: principal.to_owned(),
                cap: family.to_owned(),
                operation_summary: family.to_owned(),
                reason,
                untrusted: true,
                suggested_minimal_grant: None,
            })
        };
        if let Err(ref record) = res {
            self.emit_denial(record);
        }
        res
    }

    /// Emit a carrier-constructed [`DenialRecord`] strictly outside internal locks.
    pub fn emit_denial(&self, record: &DenialRecord) {
        if let Some(sink) = &self.denial_sink {
            sink.on_denial(record);
        }
    }

    /// Single coordinated session revocation (`Ibex design record 0013.000` §3.5):
    /// advances `LiveSessionState` (`revoked = true`, bumps `session_epoch`), drops the lock,
    /// invokes `vm.revoke_all_caps()`, and runs transport/native teardown outside the lock.
    #[cfg(feature = "vm")]
    pub fn revoke_all(
        &self,
        vm: &mut Vm,
        on_transport_teardown: impl FnOnce(),
    ) -> RevocationReport {
        let session_epoch = {
            let mut state = self.live.lock().unwrap_or_else(|e| e.into_inner());
            state.revoked = true;
            state.session_epoch = state.session_epoch.saturating_add(1);
            state.app_accounts = [BudgetUsage::default(); CapFamily::COUNT];
            state.pkg_accounts.clear();
            state.session_epoch
        };
        let vm_epoch = vm.revoke_all_caps();
        on_transport_teardown();
        RevocationReport {
            session_epoch,
            vm_epoch,
        }
    }
}

fn classify_grant_denial(
    op: &Operation,
    app: &GrantSet,
    pkg: &GrantSet,
    session: &GrantSet,
) -> DenialReason {
    if let Operation::FetchMethod { origin, .. } = op {
        let origin_permitted_some_method = HttpMethod::ALL.iter().any(|&m| {
            let probe = Operation::FetchMethod {
                origin: origin.clone(),
                method: m,
            };
            app.permits(&probe) && pkg.permits(&probe) && session.permits(&probe)
        });
        if origin_permitted_some_method {
            return DenialReason::MethodDenied;
        }
    }
    DenialReason::OutsideGrant
}

fn build_denial(
    turn_id: u64,
    principal: &str,
    family: &str,
    op: &Operation,
    reason: DenialReason,
) -> DenialRecord {
    let summary = sanitize_summary(&format_op_summary(op));
    // Guest-originated arguments are ALWAYS marked untrusted. Only the `app` principal may
    // receive an untrusted minimal-grant hint derived strictly from parsed, schema-validated
    // operation fields; third-party packages ALWAYS get `None` (`Ibex design record 0013` §3.6, `Ibex design record 0013.000` §3.4).
    let suggested_minimal_grant = if principal == APP_PRINCIPAL
        && matches!(
            reason,
            DenialReason::OutsideGrant | DenialReason::MethodDenied
        ) {
        safe_app_hint(op)
    } else {
        None
    };
    DenialRecord {
        turn_id,
        principal: principal.to_string(),
        cap: family.to_string(),
        operation_summary: summary,
        reason,
        untrusted: true,
        suggested_minimal_grant,
    }
}

fn format_op_summary(op: &Operation) -> String {
    match op {
        Operation::Fetch { origin } => format!("fetch {}", format_origin(origin)),
        Operation::FetchMethod { origin, method } => {
            format!("fetch {} {}", method.as_str(), format_origin(origin))
        }
        Operation::WebSocket { origin } => format!("ws {}", format_origin(origin)),
        Operation::FsRead { path } => format!("fs.read {path}"),
        Operation::FsWrite { path } => format!("fs.write {path}"),
        Operation::EnvRead { name } => format!("env.read {name}"),
        Operation::SqliteOpen { path } => format!("sqlite.open {path}"),
        Operation::SecretKeep { name } => format!("secret.keep {name}"),
        Operation::StorageKv { scope } => format!("storage.kv {scope}"),
        Operation::NativeModule { module, op } => format!("native.module {module}.{op}"),
    }
}

fn format_origin(o: &Origin) -> String {
    format!("{}://{}:{}", o.scheme, o.host, o.port)
}

fn safe_app_hint(op: &Operation) -> Option<String> {
    match op {
        Operation::FetchMethod { origin, method } => Some(format!(
            "net.fetch origin={} methods=[{}]",
            format_origin(origin),
            method.as_str()
        )),
        Operation::Fetch { origin } => Some(format!("net.fetch origin={}", format_origin(origin))),
        Operation::WebSocket { origin } => {
            Some(format!("net.websocket origin={}", format_origin(origin)))
        }
        Operation::EnvRead { name }
            if !name.is_empty() && !name.contains('=') && !name.chars().any(char::is_control) =>
        {
            Some(format!("env.read name={name}"))
        }
        Operation::NativeModule { module, op }
            if exact_grants::valid_name(module)
                && (1..=64).contains(&op.len())
                && op
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) =>
        {
            Some(format!("native.module module={module} ops=[{op}]"))
        }
        // Filesystem/secret hints are intentionally omitted so untrusted paths/names are never
        // auto-drafted into policy suggestions.
        _ => None,
    }
}

pub(crate) fn sanitize_summary(raw: &str) -> String {
    const MAX_LEN: usize = 256;
    let mut out = String::with_capacity(raw.len().min(MAX_LEN));
    for ch in raw.chars() {
        if out.len() >= MAX_LEN {
            break;
        }
        if ch.is_control() {
            out.push('?');
        } else {
            out.push(ch);
        }
    }
    out
}
