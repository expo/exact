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
