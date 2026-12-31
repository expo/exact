//! Linux `systemd` user timer backend for compiled app-code background work (LLP 1279 step 5d).
//!
//! Creates per-app user units (`exact-<app_id>-<task_id>.service` and `.timer`) under
//! `~/.config/systemd/user/` invoking `<exe> --background <source>` without opening any window.
//! Unregistering or uninstalling removes both unit files and disables the timer so nothing is left
//! behind.

use exact_library_session::{
    abi, services::BackgroundBackend, BgReply, BgRequest, Replies, ServiceError, ServiceReply,
    Token,
};
use exact_plan::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Sanitizes an app id or task id into a systemd-safe unit name component (`[A-Za-z0-9._-]`).
pub fn sanitize_unit_part(raw: &str) -> String {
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

/// Returns the prefix shared by all systemd user units belonging to `app_id`.
pub fn unit_prefix(app_id: &str) -> String {
    format!("exact-{}-", sanitize_unit_part(app_id))
}

/// Resolves the systemd user unit directory (`EXACT_SYSTEMD_USER_DIR` override for tests, else
/// `$XDG_CONFIG_HOME/systemd/user`, else `$HOME/.config/systemd/user`).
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

/// Checks whether a `systemd --user` manager is currently reachable on this machine.
pub fn systemd_user_running() -> bool {
    Command::new("systemctl")
        .args(["--user", "show-environment"])
        .output()
        .is_ok_and(|out| out.status.success())
}

fn quote_systemd_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for ch in arg.chars() {
        match ch {
            '\\' | '"' => {
                out.push('\\');
                out.push(ch);
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn run_systemctl(args: &[&str]) -> Result<(), String> {
    let out = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| format!("systemctl --user {}: {e}", args.join(" ")))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(format!(
            "systemctl --user {} failed: {}",
            args.join(" "),
            if stderr.is_empty() {
                format!("exit {}", out.status)
            } else {
                stderr
            }
        ))
    }
}

/// Removes every `exact-<app_id>-*.{timer,service}` user unit owned by `app_id`, disabling active
/// timers when `systemd --user` is running. Safe to call during uninstall or cleanup.
pub fn clean_app_systemd_units(app_id: &str) -> Result<usize, String> {
    let (dir, test_override) = systemd_user_dir()?;
    if !dir.is_dir() {
        return Ok(0);
    }
    let prefix = unit_prefix(app_id);
    let live_systemd = !test_override && systemd_user_running();
    let mut removed = 0usize;
    let mut timers_to_disable = Vec::new();
    let mut files_to_remove = Vec::new();

    for entry in fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(&prefix) {
            continue;
        }
        if name_str.ends_with(".timer") {
            timers_to_disable.push(name_str.to_owned());
            files_to_remove.push(entry.path());
        } else if name_str.ends_with(".service") {
            files_to_remove.push(entry.path());
        }
    }

    if live_systemd {
        for timer in &timers_to_disable {
            let _ = run_systemctl(&["disable", "--now", timer]);
        }
    }
    for path in &files_to_remove {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    if live_systemd && removed > 0 {
        let _ = run_systemctl(&["daemon-reload"]);
    }
    Ok(removed)
}

/// Per-session Linux systemd user-timer background scheduler (P12).
pub struct LinuxSystemdBackgroundBackend {
    permitted: bool,
    app_id: String,
    exe_path: Option<PathBuf>,
    registered_sources: BTreeMap<String, String>,
}

impl LinuxSystemdBackgroundBackend {
    pub fn new(grants: &str, app_id: String, exe_path: Option<PathBuf>) -> Self {
        let permitted = grants
            .lines()
            .any(|line| line.split_whitespace().next() == Some("background.sync"));
        Self {
            permitted,
            app_id,
            exe_path,
            registered_sources: BTreeMap::new(),
        }
    }

    fn opt_ms(v: Option<&Value>) -> Option<u64> {
        match v {
            Some(Value::Option(Some(inner))) => match inner.as_ref() {
                Value::Number(n) if *n >= 0.0 => Some(*n as u64),
                _ => None,
            },
            _ => None,
        }
    }

    fn unit_base(&self, task_id: &str, one_shot: bool) -> String {
        if one_shot {
            format!(
                "{}{}-once",
                unit_prefix(&self.app_id),
                sanitize_unit_part(task_id)
            )
        } else {
            format!(
                "{}{}",
                unit_prefix(&self.app_id),
                sanitize_unit_part(task_id)
            )
        }
    }

    fn write_units(
        &self,
        dir: &Path,
        task_id: &str,
        source: &str,
        earliest_ms: Option<u64>,
        one_shot: bool,
        req_net: bool,
    ) -> Result<String, ServiceError> {
        fs::create_dir_all(dir)
            .map_err(|e| ServiceError::new("E_IO", format!("mkdir {}: {e}", dir.display())))?;
        let exe = self
            .exe_path
            .clone()
            .or_else(|| std::env::current_exe().ok())
            .ok_or_else(|| {
                ServiceError::new("E_UNAVAILABLE", "cannot determine app executable path")
            })?;
        let base = self.unit_base(task_id, one_shot);
        let delay_secs = earliest_ms.unwrap_or(60_000).max(1_000) / 1_000;
        let exec = format!(
            "{} --background {}",
            quote_systemd_arg(&exe.to_string_lossy()),
            quote_systemd_arg(source)
        );
        let after = if req_net {
            "After=network-online.target\n"
        } else {
            ""
        };
        let service_text = format!(
            "[Unit]\n\
             Description=Exact background task {task_id} for {}\n\
             {after}\n\
             [Service]\n\
             Type=oneshot\n\
             ExecStart={exec}\n\
             Environment=EXACT_BACKGROUND_TASK={task_id}\n",
            self.app_id
        );
        let repeat_line = if one_shot {
            String::new()
        } else {
            format!("OnUnitActiveSec={delay_secs}s\n")
        };
        let timer_text = format!(
            "[Unit]\n\
             Description=Exact background timer {task_id} for {}\n\n\
             [Timer]\n\
             OnActiveSec={delay_secs}s\n\
             {repeat_line}\
             Persistent=true\n\
             AccuracySec=1s\n\n\
             [Install]\n\
             WantedBy=timers.target\n",
            self.app_id
        );
        fs::write(dir.join(format!("{base}.service")), service_text)
            .map_err(|e| ServiceError::new("E_IO", format!("write {base}.service: {e}")))?;
        fs::write(dir.join(format!("{base}.timer")), timer_text)
            .map_err(|e| ServiceError::new("E_IO", format!("write {base}.timer: {e}")))?;
        Ok(format!("{base}.timer"))
    }
}

impl BackgroundBackend for LinuxSystemdBackgroundBackend {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies) {
        use abi::bg_action as act;
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let reply = match req.action {
            act::AVAILABILITY => {
                let test_override = std::env::var("EXACT_SYSTEMD_USER_DIR")
                    .ok()
                    .is_some_and(|s| !s.is_empty());
                let (lifetime, reason) = if test_override || systemd_user_running() {
                    ("system-relaunch", "")
                } else {
                    (
                        "unavailable",
                        "systemd --user is not running on this machine",
                    )
                };
                Ok(BgReply {
                    value: Value::list(vec![Value::str(lifetime), Value::str(reason)]).to_bytes(),
                })
            }
            act::REGISTER => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else if let Value::List(items) = &extra {
                    let source = items.get(1).and_then(Value::as_str).unwrap_or("");
                    let earliest_ms = Self::opt_ms(items.get(2));
                    let req_net = matches!(items.get(3), Some(Value::Bool(true)));
                    if source.is_empty() {
                        Err(ServiceError::new(
                            "E_INVALID",
                            "background task requires a source name",
                        ))
                    } else {
                        match systemd_user_dir() {
                            Ok((dir, test_override)) => {
                                if !test_override && !systemd_user_running() {
                                    Err(ServiceError::new(
                                        "E_UNAVAILABLE",
                                        "systemd --user is not running; background timers require a systemd user session",
                                    ))
                                } else {
                                    self.registered_sources
                                        .insert(req.task_id.clone(), source.to_owned());
                                    match self.write_units(
                                        &dir,
                                        &req.task_id,
                                        source,
                                        earliest_ms,
                                        false,
                                        req_net,
                                    ) {
                                        Ok(timer_name) => {
                                            if !test_override {
                                                if let Err(e) = run_systemctl(&["daemon-reload"])
                                                    .and_then(|()| {
                                                        run_systemctl(&[
                                                            "enable",
                                                            "--now",
                                                            &timer_name,
                                                        ])
                                                    })
                                                {
                                                    replies.give_service(
                                                        token,
                                                        ServiceReply::Bg(Err(ServiceError::new(
                                                            "E_UNAVAILABLE",
                                                            e,
                                                        ))),
                                                    );
                                                    return;
                                                }
                                            }
                                            Ok(BgReply {
                                                value: Value::Unit.to_bytes(),
                                            })
                                        }
                                        Err(err) => Err(err),
                                    }
                                }
                            }
                            Err(why) => Err(ServiceError::new("E_UNAVAILABLE", why)),
                        }
                    }
                } else {
                    Err(ServiceError::new("E_INVALID", "invalid register payload"))
                }
            }
            act::REQUEST => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else if let Value::List(items) = &extra {
                    let earliest_ms = Self::opt_ms(items.first());
                    let req_net = matches!(items.get(1), Some(Value::Bool(true)));
                    let Some(source) = self.registered_sources.get(&req.task_id).cloned() else {
                        replies.give_service(
                            token,
                            ServiceReply::Bg(Err(ServiceError::new(
                                "E_NOT_FOUND",
                                format!("background task `{}` is not registered", req.task_id),
                            ))),
                        );
                        return;
                    };
                    match systemd_user_dir() {
                        Ok((dir, test_override)) => {
                            if !test_override && !systemd_user_running() {
                                Err(ServiceError::new(
                                    "E_UNAVAILABLE",
                                    "systemd --user is not running; background timers require a systemd user session",
                                ))
                            } else {
                                match self.write_units(
                                    &dir,
                                    &req.task_id,
                                    &source,
                                    earliest_ms,
                                    true,
                                    req_net,
                                ) {
                                    Ok(timer_name) => {
                                        if !test_override {
                                            if let Err(e) = run_systemctl(&["daemon-reload"])
                                                .and_then(|()| {
                                                    run_systemctl(&["start", &timer_name])
                                                })
                                            {
                                                replies.give_service(
                                                    token,
                                                    ServiceReply::Bg(Err(ServiceError::new(
                                                        "E_UNAVAILABLE",
                                                        e,
                                                    ))),
                                                );
                                                return;
                                            }
                                        }
                                        Ok(BgReply {
                                            value: Value::Unit.to_bytes(),
                                        })
                                    }
                                    Err(err) => Err(err),
                                }
                            }
                        }
                        Err(why) => Err(ServiceError::new("E_UNAVAILABLE", why)),
                    }
                } else {
                    Err(ServiceError::new("E_INVALID", "invalid request payload"))
                }
            }
            act::UNREGISTER => {
                if !self.permitted {
                    Err(ServiceError::new(
                        "E_DENIED",
                        "Add `background.sync` to grants in app.json",
                    ))
                } else {
                    self.registered_sources.remove(&req.task_id);
                    match systemd_user_dir() {
                        Ok((dir, test_override)) => {
                            let live_systemd = !test_override && systemd_user_running();
                            let mut removed = false;
                            for one_shot in [false, true] {
                                let base = self.unit_base(&req.task_id, one_shot);
                                let timer_name = format!("{base}.timer");
                                if live_systemd {
                                    let _ = run_systemctl(&["disable", "--now", &timer_name]);
                                }
                                if fs::remove_file(dir.join(&timer_name)).is_ok() {
                                    removed = true;
                                }
                                if fs::remove_file(dir.join(format!("{base}.service"))).is_ok() {
                                    removed = true;
                                }
                            }
                            if live_systemd && removed {
                                let _ = run_systemctl(&["daemon-reload"]);
                            }
                            Ok(BgReply {
                                value: Value::Unit.to_bytes(),
                            })
                        }
                        Err(why) => Err(ServiceError::new("E_IO", why)),
                    }
                }
            }
            other => Err(ServiceError::new(
                "E_INVALID",
                format!("unknown background action {other}"),
            )),
        };
        replies.give_service(token, ServiceReply::Bg(reply));
    }

    fn stop(&mut self, _: Token) {}
    fn close_opening(&mut self, _: u64) {}
}
