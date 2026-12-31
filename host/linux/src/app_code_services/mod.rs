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

/// Thread-safe handle allowing a desktop window or OS event loop to push `LifeEvent`s to every
/// installed compiled library in one session without global mutable state (P12).
#[derive(Clone, Default)]
pub struct DesktopLifePusher {
    targets: Arc<Mutex<Vec<Replies>>>,
}

impl std::fmt::Debug for DesktopLifePusher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DesktopLifePusher").finish()
    }
}

impl DesktopLifePusher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, replies: Replies) {
        self.targets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(replies);
    }

    pub fn push(&self, event: LifeEvent) {
        let targets = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        for replies in targets.iter() {
            replies.push_life(None, event);
        }
    }
}

/// Per-session desktop host configuration for Step 5d services.
#[derive(Clone, Debug)]
pub struct DesktopServiceConfig {
    pub app_id: String,
    pub dev: bool,
    pub exe_path: Option<PathBuf>,
    pub assets_dir: Option<PathBuf>,
    pub life_pusher: DesktopLifePusher,
}

impl DesktopServiceConfig {
    pub fn new(app_id: impl Into<String>, dev: bool) -> Self {
        let exe_path = std::env::current_exe().ok();
        let assets_dir = exe_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|d| d.join("assets"))
            .filter(|d| d.is_dir());
        Self {
            app_id: app_id.into(),
            dev,
            exe_path,
            assets_dir,
            life_pusher: DesktopLifePusher::new(),
        }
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
        let folders = linux_files_data_dir(&config.app_id, config.dev);
        let store = Arc::new(linux_secrets::LinuxSecretServiceStore::new(
            config.app_id.clone(),
        ));
        let keys = Arc::new(linux_tpm::LinuxTpmKeyStore::new(
            config.app_id.clone(),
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
        let data_dir = windows_data_dir(&config.app_id, config.dev);
        let store = Arc::new(windows_secrets::WindowsSecretStore::new(
            config.app_id.clone(),
            data_dir.join("dpapi-secrets"),
        ));
        let keys = Arc::new(windows_secrets::WindowsTpmKeyStore::new(
            config.app_id.clone(),
        ));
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
                self.config.app_id.clone(),
                replies.clone(),
            ));
        }
        #[cfg(all(windows, feature = "app-code-life"))]
        {
            bundle = bundle.with_life(windows_life::WindowsLifeBackend::new(
                self.config.app_id.clone(),
                replies.clone(),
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
                &self.config.app_id,
                self.config.dev,
                self.config.assets_dir.clone(),
            );
            let assets = Arc::new(exact_service_files::DirAssetBackend::new(
                folders.assets.clone(),
            ));
            let picker = Arc::new(linux_files::LinuxPortalPicker::new(
                self.config.app_id.clone(),
                folders.data.clone(),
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
                &self.config.app_id,
                self.config.dev,
                self.config.assets_dir.clone(),
            );
            let assets = Arc::new(exact_service_files::DirAssetBackend::new(
                folders.assets.clone(),
            ));
            let picker = Arc::new(windows_files::WindowsFilePicker::new(folders.data.clone()));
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
                self.config.app_id.clone(),
                self.config.exe_path.clone(),
            ));
        }
        #[cfg(all(windows, feature = "app-code-background"))]
        {
            bundle = bundle.with_background(windows_background::WindowsTaskSchedulerBackend::new(
                &self.grants,
                self.config.app_id.clone(),
                self.config.exe_path.clone(),
            ));
        }

        let _ = &self.grants;
        bundle
    }
}

#[cfg(all(target_os = "linux", feature = "app-code-secrets"))]
fn linux_files_data_dir(app_id: &str, dev: bool) -> PathBuf {
    let space = if dev { "dev" } else { "apps" };
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".local").join("share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("exact").join(space).join(app_id)
}

#[cfg(all(windows, feature = "app-code-secrets"))]
fn windows_data_dir(app_id: &str, dev: bool) -> PathBuf {
    let space = if dev { "dev" } else { "apps" };
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    base.join("Exact").join(space).join(app_id)
}

/// Removes all persisted background schedules (systemd user units on Linux, scheduled tasks on
/// Windows) owned by `app_id`.
pub fn clean_background_schedules(app_id: &str) -> Result<usize, String> {
    #[cfg(all(target_os = "linux", feature = "app-code-background"))]
    {
        linux_background::clean_app_systemd_units(app_id)
    }
    #[cfg(all(windows, feature = "app-code-background"))]
    {
        windows_background::clean_app_scheduled_tasks(app_id)
    }
    #[cfg(not(any(
        all(target_os = "linux", feature = "app-code-background"),
        all(windows, feature = "app-code-background")
    )))]
    {
        let _ = app_id;
        Ok(0)
    }
}
