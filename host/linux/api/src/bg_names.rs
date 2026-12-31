//! Canonical one-to-one naming and cleanup for desktop background schedules (Linux `systemd` user
//! units and Windows Task Scheduler tasks, LLP 1279 step 5d).
//!
//! Shared by both desktop hosts (`exact-linux` / `exact-windows`) and the CLI (`exact-cli`) so
//! unit/task names, `dev` vs installed separation, and schedule cleanup have a single source of
//! truth.

use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Encodes an arbitrary string into a strictly one-to-one, lowercase ASCII component safe for
/// both Linux `systemd` unit names and Windows Task Scheduler path segments (including Windows'
/// case-insensitive matching).
///
/// - Bytes in `a..=z`, `0..=9`, `.` pass through unchanged.
/// - Every other byte (including `-`, `_`, `/`, `:`, uppercase `A..=Z`, and non-ASCII UTF-8) is
///   encoded as `_xx` (two lowercase hex digits). Because `-` never appears in the output, `-` is
///   an unambiguous delimiter between components.
/// - The empty string encodes as `_z` (`z` is not a hex digit, so it is disjoint from `_xx`).
/// - Strings whose escaped form exceeds 80 bytes use `<prefix>_h<32-hex-sha256>` (`h` is not a
///   hex digit, so hashed forms are disjoint from unhashed forms and keep unit names well below
///   systemd's 255-byte filename limit).
pub fn encode_component(raw: &str) -> String {
    if raw.is_empty() {
        return "_z".to_owned();
    }
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        if matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.') {
            out.push(b as char);
        } else {
            out.push('_');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    if out.len() <= 80 {
        return out;
    }
    let digest = Sha256::digest(raw.as_bytes());
    let mut prefix = String::with_capacity(40);
    for &b in raw.as_bytes() {
        if matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.') {
            prefix.push(b as char);
            if prefix.len() >= 40 {
                break;
            }
        }
    }
    let mut hashed = String::with_capacity(prefix.len() + 2 + 32);
    hashed.push_str(&prefix);
    hashed.push_str("_h");
    for &b in &digest[..16] {
        hashed.push(HEX[(b >> 4) as usize] as char);
        hashed.push(HEX[(b & 0x0f) as usize] as char);
    }
    hashed
}

const HEX: &[u8; 16] = b"0123456789abcdef";

fn mode_tag(dev: bool) -> &'static str {
    if dev {
        "dev"
    } else {
        "app"
    }
}

/// Prefix shared by every Linux systemd user unit owned by `(app_id, dev)`.
///
/// Because [`encode_component`] never emits `-`, `systemd_unit_prefix("com.foo", false)`
/// (`"exact-app-com.foo-"`) can never match any unit of `"com.foo-bar"`
/// (`"exact-app-com.foo_2dbar-..."`) or of a dev build (`"exact-dev-com.foo-..."`).
pub fn systemd_unit_prefix(app_id: &str, dev: bool) -> String {
    format!("exact-{}-{}-", mode_tag(dev), encode_component(app_id))
}

/// Base unit name (without `.timer`/`.service`) for one Linux background task.
///
/// Recurring tasks end with `-r` and one-shot requests end with `-o`; because `-` is escaped
/// inside `task_id`, a task named `"sync-o"` never collides with a one-shot request for `"sync"`.
pub fn systemd_unit_base(app_id: &str, dev: bool, task_id: &str, one_shot: bool) -> String {
    format!(
        "{}{}-{}",
        systemd_unit_prefix(app_id, dev),
        encode_component(task_id),
        if one_shot { "o" } else { "r" }
    )
}

/// Windows Task Scheduler folder path for `(app_id, dev)`, e.g. `\Exact\app\com.example.demo` or
/// `\Exact\dev\com.example.demo`.
pub fn windows_task_folder(app_id: &str, dev: bool) -> String {
    format!("\\Exact\\{}\\{}", mode_tag(dev), encode_component(app_id))
}

/// Full Windows Task Scheduler task name for one background task.
pub fn windows_task_name(app_id: &str, dev: bool, task_id: &str, one_shot: bool) -> String {
    format!(
        "{}\\{}-{}",
        windows_task_folder(app_id, dev),
        encode_component(task_id),
        if one_shot { "o" } else { "r" }
    )
}

/// Resolves the Linux systemd user unit directory (`EXACT_SYSTEMD_USER_DIR` test override, else
/// `$XDG_CONFIG_HOME/systemd/user`, else `$HOME/.config/systemd/user`). Returns `(dir, is_override)`.
pub fn systemd_user_dir() -> Result<(PathBuf, bool), String> {
    if let Ok(dir) = std::env::var("EXACT_SYSTEMD_USER_DIR") {
        if !dir.is_empty() {
            return Ok((PathBuf::from(dir), true));
        }
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })
        .ok_or_else(|| "set HOME or XDG_CONFIG_HOME to an absolute path".to_owned())?;
    Ok((config.join("systemd").join("user"), false))
}

/// Checks whether a `systemd --user` manager is currently reachable on Linux.
#[cfg(target_os = "linux")]
pub fn systemd_user_running() -> bool {
    std::process::Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// Removes every `.timer` and `.service` unit belonging to `(app_id, dev)` inside `dir`.
/// When `live_systemd` is true (Linux only), disables matching timers and runs `daemon-reload`.
pub fn clean_systemd_units_in_dir(
    dir: &Path,
    app_id: &str,
    dev: bool,
    live_systemd: bool,
) -> Result<usize, String> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let prefix = systemd_unit_prefix(app_id, dev);
    let mut removed = 0usize;
    let mut timers = Vec::new();
    let mut files = Vec::new();

    for entry in fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(&prefix) {
            continue;
        }
        if name_str.ends_with(".timer") {
            timers.push(name_str.to_owned());
            files.push(entry.path());
        } else if name_str.ends_with(".service") {
            files.push(entry.path());
        }
    }

    #[cfg(target_os = "linux")]
    if live_systemd {
        for timer in &timers {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "disable", "--now", timer])
                .output();
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&timers, live_systemd);

    for path in &files {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }

    #[cfg(target_os = "linux")]
    if live_systemd && removed > 0 {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
    }

    Ok(removed)
}

/// Lists all Windows Task Scheduler task names belonging to `(app_id, dev)`.
#[cfg(windows)]
pub fn list_windows_scheduled_tasks(app_id: &str, dev: bool) -> Result<Vec<String>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let prefix = format!("{}\\", windows_task_folder(app_id, dev));
    let out = match std::process::Command::new("schtasks.exe")
        .args(["/Query", "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        _ => return Ok(Vec::new()),
    };
    let mut names = Vec::new();
    for line in out.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('"') {
            if let Some(end) = rest.find('"') {
                let tn = &rest[..end];
                if tn.starts_with(&prefix) && !names.iter().any(|n| n == tn) {
                    names.push(tn.to_owned());
                }
            }
        }
    }
    Ok(names)
}

/// Removes every persisted background schedule owned by `(app_id, dev)` on the current OS
/// (Linux systemd user units or Windows Task Scheduler tasks).
pub fn clean_app_schedules(app_id: &str, dev: bool) -> Result<usize, String> {
    #[cfg(target_os = "linux")]
    {
        let (dir, test_override) = systemd_user_dir()?;
        let live_systemd = !test_override && systemd_user_running();
        clean_systemd_units_in_dir(&dir, app_id, dev, live_systemd)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let tasks = list_windows_scheduled_tasks(app_id, dev)?;
        let mut removed = 0usize;
        for tn in &tasks {
            if std::process::Command::new("schtasks.exe")
                .args(["/Delete", "/TN", tn, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .is_ok_and(|o| o.status.success())
            {
                removed += 1;
            }
        }
        Ok(removed)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (app_id, dev);
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_component_is_injective_and_case_safe() {
        assert_ne!(encode_component("a/b"), encode_component("a_b"));
        assert_ne!(encode_component("com.foo"), encode_component("com.foo-bar"));
        assert_ne!(
            encode_component("App").to_ascii_lowercase(),
            encode_component("app").to_ascii_lowercase()
        );
        assert_ne!(encode_component(""), encode_component("_z"));
        assert!(!encode_component("com.foo-bar").contains('-'));

        let long_a = format!("{}/a", "x".repeat(90));
        let long_b = format!("{}_a", "x".repeat(90));
        assert_ne!(encode_component(&long_a), encode_component(&long_b));
        assert!(encode_component(&long_a).len() <= 80);
    }

    #[test]
    fn prefixes_and_dev_mode_never_collide() {
        let foo_prefix = systemd_unit_prefix("com.foo", false);
        let foobar_unit = format!(
            "{}.timer",
            systemd_unit_base("com.foo-bar", false, "sync", false)
        );
        assert!(!foobar_unit.starts_with(&foo_prefix));

        let prod_unit = systemd_unit_base("com.foo", false, "sync", false);
        let dev_unit = systemd_unit_base("com.foo", true, "sync", false);
        assert_ne!(prod_unit, dev_unit);
        assert!(!prod_unit.starts_with(&systemd_unit_prefix("com.foo", true)));
        assert!(!dev_unit.starts_with(&systemd_unit_prefix("com.foo", false)));

        // Task named "sync-o" recurring must not collide with "sync" one-shot.
        assert_ne!(
            systemd_unit_base("com.foo", false, "sync-o", false),
            systemd_unit_base("com.foo", false, "sync", true)
        );
        assert_ne!(
            windows_task_folder("com.foo", false),
            windows_task_folder("com.foo", true)
        );
        assert_ne!(
            windows_task_name("com.foo", false, "a/b", false),
            windows_task_name("com.foo", false, "a_b", false)
        );
    }

    #[test]
    fn clean_systemd_units_separates_prefix_lookalikes_and_dev_from_installed() {
        let dir = tempfile::tempdir().unwrap();
        let foo_prod = dir.path().join(format!(
            "{}.timer",
            systemd_unit_base("com.foo", false, "sync", false)
        ));
        let foo_prod_svc = dir.path().join(format!(
            "{}.service",
            systemd_unit_base("com.foo", false, "sync", false)
        ));
        let foo_dev = dir.path().join(format!(
            "{}.timer",
            systemd_unit_base("com.foo", true, "sync", false)
        ));
        let foobar_prod = dir.path().join(format!(
            "{}.timer",
            systemd_unit_base("com.foo-bar", false, "sync", false)
        ));
        for p in [&foo_prod, &foo_prod_svc, &foo_dev, &foobar_prod] {
            fs::write(p, "[Unit]\n").unwrap();
        }

        // Cleaning dev build of com.foo must delete ONLY dev units, leaving installed com.foo and com.foo-bar intact.
        let removed_dev = clean_systemd_units_in_dir(dir.path(), "com.foo", true, false).unwrap();
        assert_eq!(removed_dev, 1);
        assert!(!foo_dev.exists());
        assert!(foo_prod.exists());
        assert!(foo_prod_svc.exists());
        assert!(foobar_prod.exists());

        // Cleaning installed com.foo must NOT delete com.foo-bar.
        let removed_prod = clean_systemd_units_in_dir(dir.path(), "com.foo", false, false).unwrap();
        assert_eq!(removed_prod, 2);
        assert!(!foo_prod.exists());
        assert!(!foo_prod_svc.exists());
        assert!(foobar_prod.exists());
    }
}
