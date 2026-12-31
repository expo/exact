//! Machine-readiness probes for Step 5d compiled app-code services (Linux, Windows, watchOS)
//! and background-schedule cleanup (`systemd --user` timers on Linux, Task Scheduler on Windows)
//! (`LLP 1279 step 5d`).

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::{path::Path, process::Command};

/// Sanitizes an app id into a safe systemd unit / Windows Task Scheduler path component.
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub(crate) fn sanitize_app_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("app");
    }
    out
}

/// Checks Linux runtime prerequisites for Step 5d services and returns one sentence per missing
/// component (`org.freedesktop.secrets`, TPM `/dev/tpmrm0` + `tss2`, `systemd --user`,
/// `xdg-desktop-portal`).
#[cfg(target_os = "linux")]
pub(crate) fn linux_service_gaps() -> Vec<String> {
    let mut gaps = Vec::new();
    if !has_shared_lib(c"libsecret-1.so.0") {
        gaps.push(
            "secrets: libsecret-1.so.0 is missing (install libsecret-1-0) for org.freedesktop.secrets"
                .into(),
        );
    } else if !dbus_session_has("org.freedesktop.secrets") {
        gaps.push(
            "secrets: Secret Service (org.freedesktop.secrets) is not running or activatable on the D-Bus session bus (start gnome-keyring or KWallet; Exact never writes secrets to plain files)"
                .into(),
        );
    }
    if let Some(tpm_gap) = linux_tpm_gap() {
        gaps.push(tpm_gap);
    }
    if !dbus_session_has("org.freedesktop.portal.Desktop") {
        gaps.push(
            "files: xdg-desktop-portal (org.freedesktop.portal.Desktop) is not running on the D-Bus session bus (file pickers require a portal backend)"
                .into(),
        );
    }
    let systemd_ok = Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !systemd_ok {
        gaps.push(
            "background: systemd --user is not running (closed-app Linux background timers require a systemd user manager)"
                .into(),
        );
    }
    gaps
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn linux_service_gaps() -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn has_shared_lib(name: &std::ffi::CStr) -> bool {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }
    const RTLD_LAZY: c_int = 1;
    let h = unsafe { dlopen(name.as_ptr(), RTLD_LAZY) };
    if h.is_null() {
        false
    } else {
        unsafe {
            let _ = dlclose(h);
        }
        true
    }
}

#[cfg(target_os = "linux")]
fn dbus_session_has(bus_name: &str) -> bool {
    let quoted = format!("\"{bus_name}\"");
    let single = format!("'{bus_name}'");
    for method in [
        "org.freedesktop.DBus.ListNames",
        "org.freedesktop.DBus.ListActivatableNames",
    ] {
        let out = Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                method,
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&quoted) {
                return true;
            }
        }
        let gdbus = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "-d",
                "org.freedesktop.DBus",
                "-o",
                "/org/freedesktop/DBus",
                "-m",
                method,
            ])
            .output();
        if let Ok(o) = gdbus {
            if o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&single) {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn linux_tpm_gap() -> Option<String> {
    use std::fs::OpenOptions;
    use std::io::ErrorKind;
    let mut found_device = false;
    let mut perm_denied: Option<&str> = None;
    for dev in ["/dev/tpmrm0", "/dev/tpm0"] {
        if !Path::new(dev).exists() {
            continue;
        }
        found_device = true;
        match OpenOptions::new().read(true).write(true).open(dev) {
            Ok(_) => {
                perm_denied = None;
                break;
            }
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                perm_denied.get_or_insert(dev);
            }
            Err(_) => {}
        }
    }
    if !found_device
        && std::env::var("TSS2_TCTI")
            .ok()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Some(
            "hardware keys: no TPM 2.0 device (/dev/tpmrm0 or /dev/tpm0) is present (hardware keys will return E_UNSUPPORTED)"
                .into(),
        );
    }
    if let Some(dev) = perm_denied {
        return Some(format!(
            "hardware keys: TPM 2.0 device {dev} cannot be opened by the current user (add the user to the `tss` group)"
        ));
    }
    if !has_shared_lib(c"libtss2-tctildr.so.0") {
        return Some(
            "hardware keys: libtss2-tctildr.so.0 is not installed (install libtss2-tctildr0 for TPM 2.0 keys)"
                .into(),
        );
    }
    None
}

/// Checks Windows runtime prerequisites for Step 5d services (Platform Crypto Provider TPM and
/// Task Scheduler).
#[cfg(windows)]
pub(crate) fn windows_service_gaps() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut gaps = Vec::new();
    #[link(name = "ncrypt")]
    unsafe extern "system" {
        fn NCryptOpenStorageProvider(prov: *mut usize, name: *const u16, flags: u32) -> i32;
        fn NCryptFreeObject(obj: usize) -> i32;
    }
    let name: Vec<u16> = "Microsoft Platform Crypto Provider"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut prov: usize = 0;
    let rc = unsafe { NCryptOpenStorageProvider(&mut prov, name.as_ptr(), 0) };
    if rc != 0 || prov == 0 {
        gaps.push(format!(
            "hardware keys: Windows Platform Crypto Provider (TPM 2.0) is unavailable (status=0x{:08x})",
            rc as u32
        ));
    } else {
        unsafe { NCryptFreeObject(prov) };
    }
    let schtasks_ok = Command::new("schtasks.exe")
        .args(["/Query", "/TN", "\\"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success());
    if !schtasks_ok {
        gaps.push(
            "background: Windows Task Scheduler (schtasks.exe) is not reachable on this machine"
                .into(),
        );
    }
    gaps
}

#[cfg(not(windows))]
pub(crate) fn windows_service_gaps() -> Vec<String> {
    Vec::new()
}

/// Checks macOS prerequisites for building and running Apple Watch (`watchos`) compiled app code.
#[cfg(target_os = "macos")]
pub(crate) fn watchos_service_gaps() -> Vec<String> {
    let mut gaps = Vec::new();
    let sdk_ok = Command::new("xcrun")
        .args(["--sdk", "watchsimulator", "--show-sdk-path"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !sdk_ok {
        gaps.push(
            "watchos: watchOS Simulator SDK is not installed in Xcode (install the watchOS platform component)"
                .into(),
        );
    }
    let target_ok = Command::new("rustc")
        .args([
            "--print",
            "target-libdir",
            "--target",
            "aarch64-apple-watchos-sim",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir());
    if !target_ok {
        gaps.push(
            "watchos: Rust target `aarch64-apple-watchos-sim` is missing (run `rustup target add aarch64-apple-watchos-sim`)"
                .into(),
        );
    }
    gaps
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn watchos_service_gaps() -> Vec<String> {
    Vec::new()
}

/// Returns non-blocking machine-prerequisite warnings for the services an app actually uses on
/// the current host (for `exact check`).
pub(crate) fn app_machine_service_warnings(
    app_dir: &Path,
    manifest: &serde_json::Value,
    host: Option<&str>,
) -> Vec<String> {
    let need = exact_library_build::services_need(app_dir, manifest);
    if !need.any() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let check_linux = cfg!(target_os = "linux") && matches!(host, None | Some("linux"));
    let check_windows = cfg!(windows) && matches!(host, None | Some("windows"));
    let check_watch =
        cfg!(target_os = "macos") && (host == Some("watchos") || manifest.get("watch").is_some());

    if check_linux {
        for gap in linux_service_gaps() {
            if (gap.starts_with("secrets:") && need.secrets)
                || (gap.starts_with("hardware keys:") && need.secrets)
                || (gap.starts_with("files:") && need.files)
                || (gap.starts_with("background:") && need.background)
            {
                out.push(gap);
            }
        }
    }
    if check_windows {
        for gap in windows_service_gaps() {
            if (gap.starts_with("hardware keys:") && need.secrets)
                || (gap.starts_with("background:") && need.background)
            {
                out.push(gap);
            }
        }
    }
    if check_watch {
        out.extend(watchos_service_gaps());
    }
    out
}

/// Removes persisted OS background schedules (systemd user units on Linux, Windows Task Scheduler
/// tasks under `\Exact\<app_id>\` on Windows) for the app in `app_dir`, returning
/// `Ok(Some((app_id, removed_count)))` when `app.json` exists.
pub(crate) fn clean_app_background_schedules(
    app_dir: &Path,
) -> Result<Option<(String, usize)>, String> {
    let manifest = match contract::Manifest::read(app_dir) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    let Some(app_id) = manifest
        .json
        .pointer("/app/id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let removed = clean_schedules_for_id(app_id)?;
    Ok(Some((app_id.to_owned(), removed)))
}

#[cfg(target_os = "linux")]
pub(crate) fn clean_schedules_for_id(app_id: &str) -> Result<usize, String> {
    let (dir, test_override) = if let Ok(custom) = std::env::var("EXACT_SYSTEMD_USER_DIR") {
        if !custom.is_empty() {
            (PathBuf::from(custom), true)
        } else {
            (default_systemd_user_dir()?, false)
        }
    } else {
        (default_systemd_user_dir()?, false)
    };
    if !dir.is_dir() {
        return Ok(0);
    }
    let prefix = format!("exact-{}-", sanitize_app_id(app_id));
    let live_systemd = !test_override
        && Command::new("systemctl")
            .args(["--user", "show-environment"])
            .output()
            .is_ok_and(|o| o.status.success());
    let mut removed = 0usize;
    let mut timers = Vec::new();
    let mut files = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !name.starts_with(&prefix) {
            continue;
        }
        if name.ends_with(".timer") {
            timers.push(name);
            files.push(entry.path());
        } else if name.ends_with(".service") {
            files.push(entry.path());
        }
    }
    if live_systemd {
        for timer in &timers {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "--now", timer])
                .output();
        }
    }
    for path in &files {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    if live_systemd && removed > 0 {
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
    }
    Ok(removed)
}

#[cfg(target_os = "linux")]
fn default_systemd_user_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })
        .ok_or_else(|| "HOME or XDG_CONFIG_HOME is not set".to_owned())?;
    Ok(base.join("systemd").join("user"))
}

#[cfg(windows)]
pub(crate) fn clean_schedules_for_id(app_id: &str) -> Result<usize, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let prefix = format!("\\Exact\\{}\\", sanitize_app_id(app_id));
    let Ok(out) = Command::new("schtasks.exe")
        .args(["/Query", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Ok(0);
    };
    if !out.status.success() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                let tn = &rest[..end];
                if tn.starts_with(&prefix) && seen.insert(tn.to_owned()) {
                    if Command::new("schtasks.exe")
                        .args(["/Delete", "/TN", tn, "/F"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .output()
                        .is_ok_and(|o| o.status.success())
                    {
                        removed += 1;
                    }
                }
            }
        }
    }
    Ok(removed)
}

#[cfg(not(any(target_os = "linux", windows)))]
pub(crate) fn clean_schedules_for_id(_app_id: &str) -> Result<usize, String> {
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_app_id_replaces_unsafe_characters() {
        assert_eq!(sanitize_app_id("org.example/app:1"), "org.example_app_1");
        assert_eq!(sanitize_app_id(""), "app");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn clean_schedules_removes_matching_systemd_units_only() {
        let root = std::env::temp_dir().join(format!("exact-clean-sched-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let a_timer = root.join("exact-org.example.demo-sync.timer");
        let a_svc = root.join("exact-org.example.demo-sync.service");
        let other = root.join("exact-org.other.app-sync.timer");
        fs::write(&a_timer, "[Timer]\n").unwrap();
        fs::write(&a_svc, "[Service]\n").unwrap();
        fs::write(&other, "[Timer]\n").unwrap();
        let prev = std::env::var_os("EXACT_SYSTEMD_USER_DIR");
        unsafe {
            std::env::set_var("EXACT_SYSTEMD_USER_DIR", &root);
        }
        let removed = clean_schedules_for_id("org.example.demo").unwrap();
        match prev {
            Some(v) => unsafe { std::env::set_var("EXACT_SYSTEMD_USER_DIR", v) },
            None => unsafe { std::env::remove_var("EXACT_SYSTEMD_USER_DIR") },
        }
        assert_eq!(removed, 2);
        assert!(!a_timer.exists());
        assert!(!a_svc.exists());
        assert!(other.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
