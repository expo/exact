//! Per-session desktop services (`timers`, `life`, `secrets`, `files`, `background`) for compiled
//! app code on Linux and Windows (LLP 1279 step 5d, P9, P12).
//!
//! Each service sits behind its own Cargo feature (`app-code-timers`, `app-code-life`,
//! `app-code-secrets`, `app-code-files`, `app-code-background`) so apps that do not use a service
//! link none of it (P9). All runtime state hangs off the session (P12).

#[cfg(all(
    target_os = "linux",
    any(
        feature = "app-code-life",
        feature = "app-code-secrets",
        feature = "app-code-files"
    )
))]
pub mod linux_dbus;

#[cfg(all(target_os = "linux", feature = "app-code-life"))]
pub mod linux_life;

#[cfg(feature = "app-code-secrets")]
pub mod crypto_util;

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-secrets"))]
pub mod tpm2_wire;

#[cfg(all(target_os = "linux", feature = "app-code-secrets"))]
pub mod linux_secrets;

#[cfg(all(target_os = "linux", feature = "app-code-secrets"))]
pub mod linux_tpm;

#[cfg(all(target_os = "linux", feature = "app-code-files"))]
pub mod linux_files;

#[cfg(all(target_os = "linux", feature = "app-code-background"))]
pub mod linux_background;

#[cfg(all(windows, feature = "app-code-life"))]
pub mod windows_life;

#[cfg(all(windows, feature = "app-code-secrets"))]
pub mod windows_secrets;

#[cfg(all(windows, feature = "app-code-files"))]
pub mod windows_files;

#[cfg(all(windows, feature = "app-code-background"))]
pub mod windows_background;

pub use exact_library_session as library_session;
use exact_library_session::{services::ServiceBundle, LifeEvent, Replies, Services};
#[cfg(feature = "app-code-files")]
pub use exact_service_files as service_files;
#[cfg(feature = "app-code-secrets")]
pub use exact_service_secrets as service_secrets;
#[cfg(feature = "app-code-timers")]
pub use exact_service_timers as service_timers;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug)]
struct CombinedLifeState {
    window_active: bool,
    system_awake: bool,
    session_unlocked: bool,
    last_foreground: bool,
}

impl CombinedLifeState {
    fn new() -> Self {
        Self {
            window_active: true,
            system_awake: true,
            session_unlocked: true,
            last_foreground: true,
        }
    }

    fn effective(&self) -> bool {
        self.window_active && self.system_awake && self.session_unlocked
    }

    fn transition(&mut self) -> Option<LifeEvent> {
        let next = self.effective();
        if next == self.last_foreground {
            return None;
        }
        self.last_foreground = next;
        Some(LifeEvent {
            kind: if next {
                exact_library_session::abi::life_kind::FOREGROUND
            } else {
                exact_library_session::abi::life_kind::BACKGROUND
            },
            task_id: 0,
        })
    }
}

struct LifePusherInner {
    state: CombinedLifeState,
    targets: Vec<Replies>,
}

/// Thread-safe handle combining window visibility/focus with system sleep and session-lock state
/// in one place and pushing `LifeEvent`s to every installed compiled library in a session without
/// global mutable state (P12).
#[derive(Clone)]
pub struct DesktopLifePusher {
    inner: Arc<Mutex<LifePusherInner>>,
}

impl Default for DesktopLifePusher {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for DesktopLifePusher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopLifePusher").finish()
    }
}

impl DesktopLifePusher {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LifePusherInner {
                state: CombinedLifeState::new(),
                targets: Vec::new(),
            })),
        }
    }

    pub fn register(&self, replies: Replies) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.state.last_foreground {
            replies.push_life(
                None,
                LifeEvent {
                    kind: exact_library_session::abi::life_kind::BACKGROUND,
                    task_id: 0,
                },
            );
        }
        inner.targets.push(replies);
    }

    pub fn set_window_active(&self, active: bool) -> Option<LifeEvent> {
        self.update_state(|st| st.window_active = active)
    }

    pub fn set_system_awake(&self, awake: bool) -> Option<LifeEvent> {
        self.update_state(|st| st.system_awake = awake)
    }

    pub fn set_session_unlocked(&self, unlocked: bool) -> Option<LifeEvent> {
        self.update_state(|st| st.session_unlocked = unlocked)
    }

    pub fn is_foreground(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .state
            .last_foreground
    }

    pub fn push_event(&self, opening: Option<u64>, event: LifeEvent) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for replies in inner.targets.iter() {
            replies.push_life(opening, event);
        }
    }

    fn update_state(&self, edit: impl FnOnce(&mut CombinedLifeState)) -> Option<LifeEvent> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        edit(&mut inner.state);
        let event = inner.state.transition()?;
        for replies in inner.targets.iter() {
            replies.push_life(None, event);
        }
        Some(event)
    }
}

/// Identity of the desktop app opening compiled app code: its `app.id` and whether this is a
/// development build (`dev`), separating dev data, secrets, and background schedules from
/// installed apps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIdentity {
    pub id: String,
    pub dev: bool,
}

impl AppIdentity {
    pub fn new(id: impl Into<String>, dev: bool) -> Self {
        Self { id: id.into(), dev }
    }
}

/// Canonical per-app data folder using `exact_linux_api::app_dir`, shared by HTTP private files,
/// transfer journals, secrets/TPM blobs, and `files::dirs()`.
pub fn app_data_dir(identity: &AppIdentity) -> PathBuf {
    #[cfg(all(windows, feature = "app-code-files"))]
    if std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .is_none()
    {
        return exact_linux_api::app_dir(
            &windows_files::known_local_app_data().join("Exact"),
            &identity.id,
            identity.dev,
        );
    }
    exact_linux_api::desktop_app_dir(&identity.id, identity.dev)
}

/// Per-session desktop host configuration for Step 5d services.
#[derive(Clone)]
pub struct DesktopServiceConfig {
    pub identity: AppIdentity,
    pub exe_path: Option<PathBuf>,
    pub assets_dir: Option<PathBuf>,
    pub life_pusher: DesktopLifePusher,
    pub platform_main: crate::app_code::DesktopPlatformMainSlot,
}

impl std::fmt::Debug for DesktopServiceConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopServiceConfig")
            .field("identity", &self.identity)
            .field("exe_path", &self.exe_path)
            .field("assets_dir", &self.assets_dir)
            .field("life_pusher", &self.life_pusher)
            .finish()
    }
}

impl DesktopServiceConfig {
    pub fn new(identity: AppIdentity) -> Self {
        let exe_path = std::env::current_exe().ok();
        let assets_dir = exe_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|d| d.join("assets"))
            .filter(|d| d.is_dir());
        Self {
            identity,
            exe_path,
            assets_dir,
            life_pusher: DesktopLifePusher::new(),
            platform_main: Arc::default(),
        }
    }

    pub fn with_exe(mut self, exe: PathBuf) -> Self {
        self.exe_path = Some(exe);
        self
    }

    pub fn with_assets(mut self, assets: PathBuf) -> Self {
        self.assets_dir = Some(assets);
        self
    }
}

impl From<AppIdentity> for DesktopServiceConfig {
    fn from(identity: AppIdentity) -> Self {
        Self::new(identity)
    }
}

/// Validated per-library desktop service state ready to attach to a [`ServiceBundle`].
pub struct PreparedDesktopServices {
    config: DesktopServiceConfig,
    grants: String,
    #[cfg(all(any(target_os = "linux", windows), feature = "app-code-secrets"))]
    granted_secrets: Arc<exact_service_secrets::native::GrantedSecrets>,
}

/// Validates desktop service grants upfront (inside `Libraries::install`) so attaching to a
/// [`ServiceBundle`] never fails later.
pub fn prepare_desktop_services(
    grants: &str,
    config: DesktopServiceConfig,
) -> Result<PreparedDesktopServices, String> {
    #[cfg(all(target_os = "linux", feature = "app-code-secrets"))]
    let granted_secrets = {
        let folders = app_data_dir(&config.identity);
        let store = Arc::new(linux_secrets::LinuxSecretServiceStore::new(
            config.identity.id.clone(),
            config.identity.dev,
        ));
        let keys = Arc::new(linux_tpm::LinuxTpmKeyStore::new(
            config.identity.id.clone(),
            folders.join("tpm2"),
        ));
        Arc::new(exact_service_secrets::native::GrantedSecrets::new(
            grants,
            std::collections::BTreeSet::new(),
            store,
            keys,
        )?)
    };
    #[cfg(all(windows, feature = "app-code-secrets"))]
    let granted_secrets = {
        let data_dir = app_data_dir(&config.identity);
        let store = Arc::new(windows_secrets::WindowsSecretStore::new_with_platform(
            config.identity.id.clone(),
            config.identity.dev,
            data_dir.join("dpapi-secrets"),
            config.platform_main.clone(),
        ));
        let keys = Arc::new(
            windows_secrets::WindowsTpmKeyStore::new_in_dir_with_platform(
                config.identity.id.clone(),
                config.identity.dev,
                data_dir.join("tpm2"),
                config.platform_main.clone(),
            ),
        );
        Arc::new(exact_service_secrets::native::GrantedSecrets::new(
            grants,
            std::collections::BTreeSet::new(),
            store,
            keys,
        )?)
    };
    Ok(PreparedDesktopServices {
        config,
        grants: grants.to_owned(),
        #[cfg(all(any(target_os = "linux", windows), feature = "app-code-secrets"))]
        granted_secrets,
    })
}

impl PreparedDesktopServices {
    /// Attaches every enabled desktop Step 5d service to `bundle` for one library opening.
    #[allow(unused_mut)]
    pub fn attach<H: Services>(
        self,
        mut bundle: ServiceBundle<H>,
        replies: Replies,
    ) -> ServiceBundle<H> {
        self.config.life_pusher.register(replies.clone());

        #[cfg(feature = "app-code-timers")]
        {
            bundle = bundle.with_timers(exact_library_session::services::OsTimerBackend::new(
                replies.clone(),
            ));
        }

        #[cfg(all(target_os = "linux", feature = "app-code-life"))]
        {
            bundle = bundle.with_life(linux_life::LinuxLifeBackend::new(
                self.config.identity.id.clone(),
                replies.clone(),
                self.config.life_pusher.clone(),
            ));
        }
        #[cfg(all(windows, feature = "app-code-life"))]
        {
            bundle = bundle.with_life(windows_life::WindowsLifeBackend::new(
                self.config.identity.id.clone(),
                replies.clone(),
                self.config.life_pusher.clone(),
            ));
        }

        #[cfg(all(any(target_os = "linux", windows), feature = "app-code-secrets"))]
        {
            bundle = bundle.with_secrets(
                exact_library_session::services::NativeSecretBackend::new(self.granted_secrets),
            );
        }

        #[cfg(all(target_os = "linux", feature = "app-code-files"))]
        {
            let folders = linux_files::xdg_app_folders(
                &self.config.identity.id,
                self.config.identity.dev,
                self.config.assets_dir.clone(),
            );
            let assets = Arc::new(exact_service_files::DirAssetBackend::new(
                folders.assets.clone(),
            ));
            let picker = Arc::new(linux_files::LinuxPortalPicker::new_with_platform(
                self.config.identity.id.clone(),
                self.config.platform_main.clone(),
            ));
            bundle = bundle.with_files(exact_library_session::services::NativeFileBackend::new(
                folders,
                assets,
                picker,
                replies.clone(),
            ));
        }
        #[cfg(all(windows, feature = "app-code-files"))]
        {
            let folders = windows_files::windows_app_folders(
                &self.config.identity.id,
                self.config.identity.dev,
                self.config.assets_dir.clone(),
            );
            let assets = Arc::new(exact_service_files::DirAssetBackend::new(
                folders.assets.clone(),
            ));
            let picker = Arc::new(windows_files::WindowsFilePicker::new_with_platform(
                self.config.platform_main.clone(),
            ));
            bundle = bundle.with_files(exact_library_session::services::NativeFileBackend::new(
                folders,
                assets,
                picker,
                replies.clone(),
            ));
        }

        #[cfg(all(target_os = "linux", feature = "app-code-background"))]
        {
            bundle = bundle.with_background(linux_background::LinuxSystemdBackgroundBackend::new(
                &self.grants,
                self.config.identity.id.clone(),
                self.config.identity.dev,
                self.config.exe_path.clone(),
            ));
        }
        #[cfg(all(windows, feature = "app-code-background"))]
        {
            bundle = bundle.with_background(windows_background::WindowsTaskSchedulerBackend::new(
                &self.grants,
                self.config.identity.id.clone(),
                self.config.identity.dev,
                self.config.exe_path.clone(),
            ));
        }

        let _ = &self.grants;
        bundle
    }
}

/// Removes all persisted background schedules (systemd user units on Linux, scheduled tasks on
/// Windows) owned by `(app_id, dev)`.
pub fn clean_background_schedules(app_id: &str, dev: bool) -> Result<usize, String> {
    exact_linux_api::bg_names::clean_app_schedules(app_id, dev)
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
pub(super) fn check_no_control_chars(
    label: &str,
    raw: &str,
) -> Result<(), exact_library_session::ServiceError> {
    if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(exact_library_session::ServiceError::new(
            "E_INVALID",
            format!("{label} must not contain control characters or line breaks"),
        ));
    }
    Ok(())
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
pub(super) struct BgTaskSpec<'a> {
    pub task_id: &'a str,
    pub source: &'a str,
    pub earliest_ms: Option<u64>,
    pub one_shot: bool,
    pub req_net: bool,
    pub req_power: bool,
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
pub(super) trait DesktopBgOps: Send + 'static {
    fn thread_name(&self) -> &'static str;
    fn availability(&self) -> (&'static str, String);
    fn schedule(&self, spec: &BgTaskSpec<'_>) -> Result<(), exact_library_session::ServiceError>;
    fn remove(&self, task_id: &str) -> Result<(), exact_library_session::ServiceError>;
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
enum BgJob {
    Availability {
        token: exact_library_session::Token,
        replies: Replies,
    },
    Register {
        token: exact_library_session::Token,
        task_id: String,
        source: String,
        earliest_ms: Option<u64>,
        req_net: bool,
        req_power: bool,
        replies: Replies,
    },
    Request {
        token: exact_library_session::Token,
        task_id: String,
        earliest_ms: Option<u64>,
        req_net: bool,
        req_power: bool,
        replies: Replies,
    },
    Unregister {
        token: exact_library_session::Token,
        task_id: String,
        replies: Replies,
    },
}

/// Shared off-thread FIFO worker for Linux `systemd` and Windows Task Scheduler background
/// backends so `register`/`request`/`unregister` never block the library's turn thread (B.6, P12).
#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
pub struct DesktopBgBackend<O: DesktopBgOps> {
    permitted: bool,
    ops: Option<O>,
    cancelled: Arc<Mutex<std::collections::BTreeSet<(u64, u64)>>>,
    worker_tx: Option<std::sync::mpsc::Sender<BgJob>>,
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
impl<O: DesktopBgOps> DesktopBgBackend<O> {
    pub(super) fn from_ops(grants: &str, ops: O) -> Self {
        let permitted = grants
            .lines()
            .any(|line| line.split_whitespace().next() == Some("background.sync"));
        Self {
            permitted,
            ops: Some(ops),
            cancelled: Arc::default(),
            worker_tx: None,
        }
    }

    fn opt_ms(v: Option<&exact_plan::Value>) -> Option<u64> {
        match v {
            Some(exact_plan::Value::Option(Some(inner))) => match inner.as_ref() {
                exact_plan::Value::Number(n) if *n >= 0.0 => Some(*n as u64),
                _ => None,
            },
            _ => None,
        }
    }

    fn sender(
        &mut self,
    ) -> Result<&std::sync::mpsc::Sender<BgJob>, exact_library_session::ServiceError> {
        use exact_library_session::{BgReply, ServiceError, ServiceReply};
        use exact_plan::Value;
        if self.worker_tx.is_none() {
            let ops = self
                .ops
                .take()
                .ok_or_else(|| ServiceError::new("E_UNAVAILABLE", "background worker exited"))?;
            let cancelled = self.cancelled.clone();
            let (tx, rx) = std::sync::mpsc::channel::<BgJob>();
            std::thread::Builder::new()
                .name(ops.thread_name().into())
                .spawn(move || {
                    let is_cancelled = |tok: exact_library_session::Token| {
                        cancelled
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .remove(&(tok.opening(), tok.request_id()))
                    };
                    let mut sources = std::collections::BTreeMap::<String, String>::new();
                    while let Ok(job) = rx.recv() {
                        match job {
                            BgJob::Availability { token, replies } => {
                                if is_cancelled(token) {
                                    continue;
                                }
                                let (lt, why) = ops.availability();
                                if !is_cancelled(token) {
                                    replies.give_service(
                                        token,
                                        ServiceReply::Bg(Ok(BgReply {
                                            value: Value::list(vec![
                                                Value::str(lt),
                                                Value::str(&why),
                                            ])
                                            .to_bytes(),
                                        })),
                                    );
                                }
                            }
                            BgJob::Register {
                                token,
                                task_id,
                                source,
                                earliest_ms,
                                req_net,
                                req_power,
                                replies,
                            } => {
                                if is_cancelled(token) {
                                    continue;
                                }
                                sources.insert(task_id.clone(), source.clone());
                                let res = ops
                                    .schedule(&BgTaskSpec {
                                        task_id: &task_id,
                                        source: &source,
                                        earliest_ms,
                                        one_shot: false,
                                        req_net,
                                        req_power,
                                    })
                                    .map(|()| BgReply {
                                        value: Value::Unit.to_bytes(),
                                    });
                                if !is_cancelled(token) {
                                    replies.give_service(token, ServiceReply::Bg(res));
                                }
                            }
                            BgJob::Request {
                                token,
                                task_id,
                                earliest_ms,
                                req_net,
                                req_power,
                                replies,
                            } => {
                                if is_cancelled(token) {
                                    continue;
                                }
                                let res = match sources.get(&task_id).cloned() {
                                    None => Err(ServiceError::new(
                                        "E_NOT_FOUND",
                                        format!("background task `{task_id}` is not registered"),
                                    )),
                                    Some(source) => ops
                                        .schedule(&BgTaskSpec {
                                            task_id: &task_id,
                                            source: &source,
                                            earliest_ms,
                                            one_shot: true,
                                            req_net,
                                            req_power,
                                        })
                                        .map(|()| BgReply {
                                            value: Value::Unit.to_bytes(),
                                        }),
                                };
                                if !is_cancelled(token) {
                                    replies.give_service(token, ServiceReply::Bg(res));
                                }
                            }
                            BgJob::Unregister {
                                token,
                                task_id,
                                replies,
                            } => {
                                sources.remove(&task_id);
                                let res = ops.remove(&task_id).map(|()| BgReply {
                                    value: Value::Unit.to_bytes(),
                                });
                                if !is_cancelled(token) {
                                    replies.give_service(token, ServiceReply::Bg(res));
                                }
                            }
                        }
                    }
                })
                .map_err(|e| ServiceError::new("E_IO", format!("spawn background worker: {e}")))?;
            self.worker_tx = Some(tx);
        }
        Ok(self.worker_tx.as_ref().unwrap())
    }
}

#[cfg(all(any(target_os = "linux", windows), feature = "app-code-background"))]
impl<O: DesktopBgOps> exact_library_session::services::BackgroundBackend for DesktopBgBackend<O> {
    fn handle(
        &mut self,
        token: exact_library_session::Token,
        req: exact_library_session::BgRequest,
        replies: &Replies,
    ) {
        use exact_library_session::{abi::bg_action as act, ServiceError, ServiceReply};
        use exact_plan::Value;
        let denied =
            || ServiceError::new("E_DENIED", "Add `background.sync` to grants in app.json");
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let job = match req.action {
            act::AVAILABILITY => Ok(BgJob::Availability {
                token,
                replies: replies.clone(),
            }),
            act::REGISTER if !self.permitted => Err(denied()),
            act::REGISTER => match &extra {
                Value::List(items) => {
                    let source = items.get(1).and_then(Value::as_str).unwrap_or("");
                    if source.is_empty() {
                        Err(ServiceError::new(
                            "E_INVALID",
                            "background task requires a source name",
                        ))
                    } else if let Err(err) = check_no_control_chars("background source", source) {
                        Err(err)
                    } else {
                        Ok(BgJob::Register {
                            token,
                            task_id: req.task_id,
                            source: source.to_owned(),
                            earliest_ms: Self::opt_ms(items.get(2)),
                            req_net: matches!(items.get(3), Some(Value::Bool(true))),
                            req_power: matches!(items.get(4), Some(Value::Bool(true))),
                            replies: replies.clone(),
                        })
                    }
                }
                _ => Err(ServiceError::new("E_INVALID", "invalid register payload")),
            },
            act::REQUEST if !self.permitted => Err(denied()),
            act::REQUEST => match &extra {
                Value::List(items) => Ok(BgJob::Request {
                    token,
                    task_id: req.task_id,
                    earliest_ms: Self::opt_ms(items.first()),
                    req_net: matches!(items.get(1), Some(Value::Bool(true))),
                    req_power: matches!(items.get(2), Some(Value::Bool(true))),
                    replies: replies.clone(),
                }),
                _ => Err(ServiceError::new("E_INVALID", "invalid request payload")),
            },
            act::UNREGISTER if !self.permitted => Err(denied()),
            act::UNREGISTER => Ok(BgJob::Unregister {
                token,
                task_id: req.task_id,
                replies: replies.clone(),
            }),
            other => Err(ServiceError::new(
                "E_INVALID",
                format!("unknown background action {other}"),
            )),
        };
        let send_res = job.and_then(|j| {
            self.sender().and_then(|tx| {
                tx.send(j)
                    .map_err(|_| ServiceError::new("E_UNAVAILABLE", "background worker exited"))
            })
        });
        if let Err(err) = send_res {
            replies.give_service(token, ServiceReply::Bg(Err(err)));
        }
    }

    fn stop(&mut self, token: exact_library_session::Token) {
        self.cancelled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((token.opening(), token.request_id()));
    }

    fn close_opening(&mut self, _opening: u64) {}
}

#[cfg(test)]
mod desktop_service_tests {
    use crate::app_code::{
        abi, AppCode, AppIdentity, DesktopPackageHost, PackageCallRequest, PackageReply,
        PackageSubscribeRequest, Replies, ServiceReply, Token,
    };
    use exact_library_session::AppLibraries;
    use exact_plan::Value;
    use std::ffi::c_void;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    unsafe extern "C" fn noop_rel(_: *mut c_void) {}
    unsafe extern "C" fn noop_drop(_: *mut c_void) {}
    fn make_stub_lib(
        exports: &std::sync::OnceLock<Vec<u8>>,
        lib: &std::sync::OnceLock<abi::Library>,
        source: &str,
        open: unsafe extern "C" fn(*const abi::Host) -> *mut c_void,
        turn: unsafe extern "C" fn(*mut c_void, *const abi::Batch, *mut abi::Batch) -> i32,
        close: unsafe extern "C" fn(*mut c_void),
    ) -> *const abi::Library {
        let ex = exports.get_or_init(|| {
            Value::list(vec![Value::list(vec![
                Value::Number(f64::from(abi::export::SOURCE)),
                Value::str(source),
                Value::str(""),
            ])])
            .to_bytes()
        });
        lib.get_or_init(|| abi::Library {
            version: abi::VERSION,
            size: std::mem::size_of::<abi::Library>() as u32,
            exports: abi::Bytes {
                data: ex.as_ptr(),
                length: ex.len(),
            },
            functions: std::ptr::null(),
            function_count: 0,
            open,
            turn,
            release: noop_rel,
            close,
            drop_view: None,
        })
    }

    #[cfg(feature = "app-code-timers")]
    #[test]
    fn single_opener_composes_services_packages_and_platform_main() {
        struct St {
            rec: Vec<u8>,
            cl: Vec<u8>,
            views: Vec<abi::View>,
            call: u64,
            mask: u8,
        }
        unsafe extern "C" fn noop(_: *mut c_void, _: *const abi::PlatformHandles) {}
        unsafe extern "C" fn open_c(_: *const abi::Host) -> *mut c_void {
            Box::into_raw(Box::new(St {
                rec: Vec::new(),
                cl: Vec::new(),
                views: Vec::new(),
                call: 0,
                mask: 0,
            }))
            .cast()
        }
        unsafe extern "C" fn turn_c(
            app: *mut c_void,
            ev: *const abi::Batch,
            work: *mut abi::Batch,
        ) -> i32 {
            let st = &mut *app.cast::<St>();
            st.rec.clear();
            st.views.clear();
            let ev = &*ev;
            let bytes = if ev.records.data.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(ev.records.data, ev.records.length)
            };
            let mut out = Vec::new();
            if let Ok(Value::List(list)) = Value::from_bytes(bytes) {
                for item in list.iter() {
                    let Value::List(f) = item else { continue };
                    let Some(Value::Number(kind)) = f.first() else {
                        continue;
                    };
                    match *kind as u8 {
                        k if k == abi::event::CALL => {
                            if let Some(Value::Number(n)) = f.get(1) {
                                st.call = *n as u64;
                                out.push(Value::list(vec![
                                    Value::Number(f64::from(abi::work::TIMER_SET)),
                                    Value::Number(*n),
                                    Value::Number(10.0),
                                    Value::Number(0.0),
                                    Value::Number(1_000_000.0),
                                ]));
                                out.push(Value::list(vec![
                                    Value::Number(f64::from(abi::work::PACKAGE_CALL)),
                                    Value::Number(*n),
                                    Value::Number(11.0),
                                    Value::str("@exact/probe"),
                                    Value::str("ping"),
                                    Value::list(vec![]),
                                    Value::list(vec![]),
                                ]));
                                let raw = abi::MainClosureRaw {
                                    run: noop,
                                    drop_ctx: noop_drop,
                                    user_data: std::ptr::null_mut(),
                                };
                                st.cl = std::slice::from_raw_parts(
                                    (&raw as *const abi::MainClosureRaw).cast::<u8>(),
                                    std::mem::size_of::<abi::MainClosureRaw>(),
                                )
                                .to_vec();
                                st.views.push(abi::View {
                                    handle: 0,
                                    bytes: abi::Bytes {
                                        data: st.cl.as_ptr(),
                                        length: st.cl.len(),
                                    },
                                });
                                out.push(Value::list(vec![
                                    Value::Number(f64::from(abi::work::PLATFORM_MAIN)),
                                    Value::Number(*n),
                                    Value::Number(12.0),
                                    Value::Number(0.0),
                                ]));
                            }
                        }
                        k if k == abi::event::TIMER_FIRED => st.mask |= 1,
                        k if k == abi::event::PACKAGE_RESULT
                            && matches!(f.get(2), Some(Value::Bool(true))) =>
                        {
                            st.mask |= 2
                        }
                        k if k == abi::event::PLATFORM_MAIN_RESULT
                            && matches!(f.get(2), Some(Value::Bool(true))) =>
                        {
                            st.mask |= 4
                        }
                        _ => {}
                    }
                    if st.mask == 7 && st.call != 0 {
                        out.push(Value::list(vec![
                            Value::Number(f64::from(abi::work::ANSWER)),
                            Value::Number(st.call as f64),
                            Value::str("all-three-ok"),
                        ]));
                        st.call = 0;
                    }
                }
            }
            st.rec = Value::list(out).to_bytes();
            (*work).records = abi::Bytes {
                data: st.rec.as_ptr(),
                length: st.rec.len(),
            };
            (*work).views = st.views.as_ptr();
            (*work).view_count = st.views.len();
            0
        }
        unsafe extern "C" fn close_c(app: *mut c_void) {
            drop(Box::from_raw(app.cast::<St>()));
        }
        extern "C" fn entry(_: *const abi::Platform) -> *const abi::Library {
            static E: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
            static L: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
            make_stub_lib(&E, &L, "combo", open_c, turn_c, close_c)
        }
        struct StubPkg;
        impl DesktopPackageHost for StubPkg {
            fn call(&self, token: Token, _: PackageCallRequest, replies: &Replies) {
                replies.give_service(
                    token,
                    ServiceReply::Package(Ok(PackageReply {
                        value: Value::str("pong").to_bytes(),
                        views: Vec::new(),
                    })),
                );
            }
            fn stop(&self, _: Token) {}
            fn subscribe(&self, _: u64, _: u64, _: PackageSubscribeRequest, _: &Replies) {}
            fn unsubscribe(&self, _: u64, _: u64) {}
            fn close_opening(&self, _: u64) {}
        }
        static ENTRIES: [abi::Entry; 1] = [entry];
        let app: &'static AppLibraries = Box::leak(Box::new(AppLibraries::linked(&ENTRIES, "")));
        let plan = exact_plan::builder::PlanBuilder::new(0, 0)
            .finish()
            .unwrap();
        let mut ac = AppCode::open_linked(
            app,
            &plan,
            false,
            AppIdentity::new("test.desktop.combo", false),
        )
        .unwrap();
        ac.set_package_host(Arc::new(StubPkg));
        ac.attach_platform_main(Arc::new(|c, done| {
            c.run_with(&abi::PlatformHandles::empty(abi::platform_kind::LINUX));
            done(Ok(()));
        }));
        assert_eq!(
            ac.run_source_blocking("combo", &[], Duration::from_secs(3))
                .unwrap(),
            Value::str("all-three-ok")
        );
    }

    #[test]
    fn app_identity_separates_dev_and_matches_api_app_dir() {
        for dev in [false, true] {
            let id = AppIdentity::new("com.example.identity", dev);
            let expected = exact_linux_api::desktop_app_dir("com.example.identity", dev);
            assert_eq!(crate::app_code_services::app_data_dir(&id), expected);
            #[cfg(feature = "app-code-http")]
            assert_eq!(crate::library_http::app_state_dir(&id), expected);
        }
        assert_ne!(
            crate::app_code_services::app_data_dir(&AppIdentity::new(
                "com.example.identity",
                false
            )),
            crate::app_code_services::app_data_dir(&AppIdentity::new("com.example.identity", true))
        );
    }

    #[cfg(feature = "app-code-life")]
    #[test]
    fn b8_suspend_resume_while_window_inactive_never_sends_foreground() {
        static SEEN: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        unsafe extern "C" fn open_l(_: *const abi::Host) -> *mut c_void {
            Box::into_raw(Box::new(Vec::<u8>::new())).cast()
        }
        unsafe extern "C" fn turn_l(
            app: *mut c_void,
            ev: *const abi::Batch,
            work: *mut abi::Batch,
        ) -> i32 {
            let buf = &mut *app.cast::<Vec<u8>>();
            let ev = &*ev;
            let bytes = if ev.records.data.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(ev.records.data, ev.records.length)
            };
            let mut out = Vec::new();
            if let Ok(Value::List(items)) = Value::from_bytes(bytes) {
                for item in items.iter() {
                    let Value::List(f) = item else { continue };
                    let Some(Value::Number(k)) = f.first() else {
                        continue;
                    };
                    if *k as u8 == abi::event::LIFE {
                        if let Some(Value::Number(kind)) = f.get(1) {
                            SEEN.lock().unwrap().push(*kind as u8);
                        }
                    } else if *k as u8 == abi::event::CALL {
                        out.push(Value::list(vec![
                            Value::Number(f64::from(abi::work::ANSWER)),
                            f.get(1).cloned().unwrap_or(Value::Number(1.0)),
                            Value::Unit,
                        ]));
                    }
                }
            }
            *buf = Value::list(out).to_bytes();
            (*work).records = abi::Bytes {
                data: buf.as_ptr(),
                length: buf.len(),
            };
            (*work).views = std::ptr::null();
            (*work).view_count = 0;
            0
        }
        unsafe extern "C" fn close_l(app: *mut c_void) {
            drop(Box::from_raw(app.cast::<Vec<u8>>()));
        }
        extern "C" fn entry(_: *const abi::Platform) -> *const abi::Library {
            static E: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
            static L: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
            make_stub_lib(&E, &L, "ping", open_l, turn_l, close_l)
        }
        SEEN.lock().unwrap().clear();
        static ENTRIES: [abi::Entry; 1] = [entry];
        let app: &'static AppLibraries = Box::leak(Box::new(AppLibraries::linked(&ENTRIES, "")));
        let plan = exact_plan::builder::PlanBuilder::new(0, 0)
            .finish()
            .unwrap();
        let mut ac = AppCode::open_linked(
            app,
            &plan,
            false,
            AppIdentity::new("test.desktop.b8", false),
        )
        .unwrap();
        let p = ac.life_pusher();
        ac.run_source_blocking("ping", &[], Duration::from_secs(2))
            .unwrap();
        crate::Calls::window_active(&mut ac, false);
        p.set_system_awake(false);
        p.set_system_awake(true);
        p.set_session_unlocked(false);
        p.set_session_unlocked(true);
        ac.run_source_blocking("ping", &[], Duration::from_secs(2))
            .unwrap();
        assert_eq!(*SEEN.lock().unwrap(), vec![abi::life_kind::BACKGROUND]);
        SEEN.lock().unwrap().clear();
        crate::Calls::window_active(&mut ac, true);
        crate::Calls::window_active(&mut ac, true);
        p.set_session_unlocked(false);
        p.set_system_awake(false);
        p.set_system_awake(true);
        assert!(!p.is_foreground());
        p.set_session_unlocked(true);
        assert!(p.is_foreground());
        ac.run_source_blocking("ping", &[], Duration::from_secs(2))
            .unwrap();
        assert_eq!(
            *SEEN.lock().unwrap(),
            vec![
                abi::life_kind::FOREGROUND,
                abi::life_kind::BACKGROUND,
                abi::life_kind::FOREGROUND
            ]
        );
    }
}
