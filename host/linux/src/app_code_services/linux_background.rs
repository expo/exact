//! Linux `systemd` user timer backend for compiled app-code background work (LLP 1279 step 5d).
//!
//! Creates per-app, dev-isolated user units via [`exact_linux_api::bg_names`] under
//! `~/.config/systemd/user/` invoking `<exe> --background <source>` without opening any window.
//! Every `systemctl` invocation runs on a per-session FIFO worker thread so `register`, `request`,
//! and `unregister` never block the library's turn thread while preserving per-task call order.

use exact_library_session::{
    abi, services::BackgroundBackend, BgReply, BgRequest, Replies, ServiceError, ServiceReply,
    Token,
};
pub use exact_linux_api::bg_names::{
    clean_app_schedules, systemd_unit_base, systemd_unit_prefix, systemd_user_dir,
    systemd_user_running,
};
use exact_plan::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc, Mutex},
    thread,
};

/// Exit code returned by `--background <source> --require-network` when no non-loopback route is
/// up, telling `systemd` (`RestartForceExitStatus=75`) to retry after `RestartSec`.
pub const EX_TEMPFAIL: i32 = 75;

/// Removes every `systemd --user` unit owned by `(app_id, dev)`.
pub fn clean_app_systemd_units(app_id: &str, dev: bool) -> Result<usize, String> {
    clean_app_schedules(app_id, dev)
}

fn systemctl_program() -> String {
    std::env::var("EXACT_SYSTEMCTL_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "systemctl".to_owned())
}

fn run_systemctl(args: &[&str]) -> Result<(), String> {
    let out = Command::new(systemctl_program())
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

fn systemctl_user_running() -> bool {
    Command::new(systemctl_program())
        .args(["--user", "show-environment"])
        .output()
        .is_ok_and(|out| out.status.success())
}

fn check_no_control_chars(label: &str, raw: &str) -> Result<(), ServiceError> {
    if raw.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(ServiceError::new(
            "E_INVALID",
            format!("{label} must not contain control characters or line breaks"),
        ));
    }
    Ok(())
}

/// Sanitizes free text for systemd `Description=`: strips control characters/line breaks and
/// doubles `%` so specifier expansion cannot alter the text.
fn escape_systemd_description(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%%"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Escapes a systemd `ConditionFileIsExecutable=` path (doubles `%`, strips control chars).
fn escape_systemd_condition_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%%"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Quotes one `ExecStart=` argument for systemd: wraps in `"..."`, escapes `\` and `"`, and
/// doubles `%` (`%%`) and `$` (`$$`) so paths and arguments containing them stay literal.
fn quote_systemd_exec_arg(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for ch in arg.chars() {
        match ch {
            '\\' | '"' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Quotes one `Environment=` assignment for systemd, stripping control chars and escaping `\`,
/// `"`, and `%`.
fn quote_systemd_env_assignment(key: &str, value: &str) -> String {
    let mut out = String::with_capacity(key.len() + value.len() + 3);
    out.push('"');
    out.push_str(key);
    out.push('=');
    for ch in value.chars() {
        match ch {
            '\\' | '"' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Renders the `.service` and `.timer` unit text for one Linux background task (B.4).
pub fn render_systemd_units(
    app_id: &str,
    exe: &Path,
    task_id: &str,
    source: &str,
    earliest_ms: Option<u64>,
    one_shot: bool,
    req_net: bool,
    req_power: bool,
) -> Result<(String, String), ServiceError> {
    check_no_control_chars("background source", source)?;
    let exe_str = exe.to_string_lossy();
    check_no_control_chars("executable path", &exe_str)?;

    let delay_secs = earliest_ms.unwrap_or(60_000).max(1_000) / 1_000;
    let desc_task = escape_systemd_description(task_id);
    let desc_app = escape_systemd_description(app_id);
    let cond_exe = escape_systemd_condition_path(&exe_str);
    let cond_power = if req_power {
        "ConditionACPower=true\n"
    } else {
        ""
    };
    let mut exec = format!(
        "{} --background {}",
        quote_systemd_exec_arg(&exe_str),
        quote_systemd_exec_arg(source)
    );
    if req_net {
        exec.push_str(" --require-network");
    }
    let env_line = quote_systemd_env_assignment("EXACT_BACKGROUND_TASK", task_id);
    let service_restart = if req_net {
        format!(
            "Type=exec\n\
             Restart=on-failure\n\
             RestartForceExitStatus={EX_TEMPFAIL}\n\
             RestartSec=60s\n"
        )
    } else {
        "Type=oneshot\n".to_owned()
    };

    let service_text = format!(
        "[Unit]\n\
         Description=Exact background task {desc_task} for {desc_app}\n\
         ConditionFileIsExecutable={cond_exe}\n\
         {cond_power}\n\
         [Service]\n\
         {service_restart}\
         ExecStart={exec}\n\
         Environment={env_line}\n"
    );
    let repeat_line = if one_shot {
        String::new()
    } else {
        format!("OnUnitActiveSec={delay_secs}s\n")
    };
    let timer_text = format!(
        "[Unit]\n\
         Description=Exact background timer {desc_task} for {desc_app}\n\
         ConditionFileIsExecutable={cond_exe}\n\n\
         [Timer]\n\
         OnActiveSec={delay_secs}s\n\
         {repeat_line}\
         AccuracySec=1s\n\n\
         [Install]\n\
         WantedBy=timers.target\n"
    );
    Ok((service_text, timer_text))
}

/// Checks whether Linux currently has at least one non-loopback UP IPv4 or IPv6 route.
/// Honors `EXACT_LINUX_NET_ONLINE` (`"0"` / `"1"`) for deterministic tests.
pub fn linux_has_network_route() -> bool {
    if let Ok(override_val) = std::env::var("EXACT_LINUX_NET_ONLINE") {
        match override_val.trim() {
            "0" | "false" => return false,
            "1" | "true" => return true,
            _ => {}
        }
    }
    let v4 = fs::read_to_string("/proc/net/route")
        .ok()
        .is_some_and(|text| has_non_loopback_ipv4_route(&text));
    if v4 {
        return true;
    }
    fs::read_to_string("/proc/net/ipv6_route")
        .ok()
        .is_some_and(|text| has_non_loopback_ipv6_route(&text))
}

/// Parses `/proc/net/route` text and returns true if any non-loopback entry has `RTF_UP` (`0x1`).
pub fn has_non_loopback_ipv4_route(proc_net_route: &str) -> bool {
    for line in proc_net_route.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(iface) = cols.next() else { continue };
        let Some(_dest) = cols.next() else { continue };
        let Some(_gw) = cols.next() else { continue };
        let Some(flags_hex) = cols.next() else {
            continue;
        };
        if iface == "lo" {
            continue;
        }
        if let Ok(flags) = u32::from_str_radix(flags_hex, 16) {
            if flags & 0x1 != 0 {
                return true;
            }
        }
    }
    false
}

/// Parses `/proc/net/ipv6_route` text and returns true if any non-loopback entry has `RTF_UP` (`0x1`).
pub fn has_non_loopback_ipv6_route(proc_net_ipv6_route: &str) -> bool {
    for line in proc_net_ipv6_route.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let iface = cols[9];
        if iface == "lo" {
            continue;
        }
        if let Ok(flags) = u32::from_str_radix(cols[8], 16) {
            if flags & 0x1 != 0 {
                return true;
            }
        }
    }
    false
}

struct WorkerConfig {
    app_id: String,
    dev: bool,
    exe_path: Option<PathBuf>,
    cancelled: Arc<Mutex<BTreeSet<(u64, u64)>>>,
}

enum BgJob {
    Availability {
        token: Token,
        replies: Replies,
    },
    Register {
        token: Token,
        task_id: String,
        source: String,
        earliest_ms: Option<u64>,
        req_net: bool,
        req_power: bool,
        replies: Replies,
    },
    Request {
        token: Token,
        task_id: String,
        earliest_ms: Option<u64>,
        req_net: bool,
        req_power: bool,
        replies: Replies,
    },
    Unregister {
        token: Token,
        task_id: String,
        replies: Replies,
    },
}

fn is_cancelled(cancelled: &Mutex<BTreeSet<(u64, u64)>>, token: Token) -> bool {
    cancelled
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(token.opening(), token.request_id()))
}

fn write_units_to_dir(
    cfg: &WorkerConfig,
    dir: &Path,
    task_id: &str,
    source: &str,
    earliest_ms: Option<u64>,
    one_shot: bool,
    req_net: bool,
    req_power: bool,
) -> Result<String, ServiceError> {
    fs::create_dir_all(dir)
        .map_err(|e| ServiceError::new("E_IO", format!("mkdir {}: {e}", dir.display())))?;
    let exe = cfg
        .exe_path
        .clone()
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| {
            ServiceError::new("E_UNAVAILABLE", "cannot determine app executable path")
        })?;
    let base = systemd_unit_base(&cfg.app_id, cfg.dev, task_id, one_shot);
    let (service_text, timer_text) = render_systemd_units(
        &cfg.app_id,
        &exe,
        task_id,
        source,
        earliest_ms,
        one_shot,
        req_net,
        req_power,
    )?;
    fs::write(dir.join(format!("{base}.service")), service_text)
        .map_err(|e| ServiceError::new("E_IO", format!("write {base}.service: {e}")))?;
    fs::write(dir.join(format!("{base}.timer")), timer_text)
        .map_err(|e| ServiceError::new("E_IO", format!("write {base}.timer: {e}")))?;
    Ok(format!("{base}.timer"))
}

fn worker_loop(cfg: WorkerConfig, rx: mpsc::Receiver<BgJob>) {
    let mut registered_sources = BTreeMap::<String, String>::new();
    while let Ok(job) = rx.recv() {
        match job {
            BgJob::Availability { token, replies } => {
                if is_cancelled(&cfg.cancelled, token) {
                    continue;
                }
                let test_override = std::env::var("EXACT_SYSTEMD_USER_DIR")
                    .ok()
                    .is_some_and(|s| !s.is_empty());
                let (lifetime, reason) = if test_override || systemctl_user_running() {
                    ("system-relaunch", "")
                } else {
                    (
                        "unavailable",
                        "systemd --user is not running on this machine",
                    )
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(
                        token,
                        ServiceReply::Bg(Ok(BgReply {
                            value: Value::list(vec![Value::str(lifetime), Value::str(reason)])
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
                if is_cancelled(&cfg.cancelled, token) {
                    continue;
                }
                let reply = match systemd_user_dir() {
                    Ok((dir, test_override)) => {
                        if !test_override && !systemctl_user_running() {
                            Err(ServiceError::new(
                                "E_UNAVAILABLE",
                                "systemd --user is not running; background timers require a systemd user session",
                            ))
                        } else {
                            registered_sources.insert(task_id.clone(), source.clone());
                            match write_units_to_dir(
                                &cfg,
                                &dir,
                                &task_id,
                                &source,
                                earliest_ms,
                                false,
                                req_net,
                                req_power,
                            ) {
                                Ok(timer_name) => {
                                    if !test_override {
                                        run_systemctl(&["daemon-reload"])
                                            .and_then(|()| {
                                                run_systemctl(&["enable", "--now", &timer_name])
                                            })
                                            .map(|()| BgReply {
                                                value: Value::Unit.to_bytes(),
                                            })
                                            .map_err(|e| ServiceError::new("E_UNAVAILABLE", e))
                                    } else {
                                        Ok(BgReply {
                                            value: Value::Unit.to_bytes(),
                                        })
                                    }
                                }
                                Err(err) => Err(err),
                            }
                        }
                    }
                    Err(why) => Err(ServiceError::new("E_UNAVAILABLE", why)),
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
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
                if is_cancelled(&cfg.cancelled, token) {
                    continue;
                }
                let reply = match registered_sources.get(&task_id).cloned() {
                    None => Err(ServiceError::new(
                        "E_NOT_FOUND",
                        format!("background task `{task_id}` is not registered"),
                    )),
                    Some(source) => match systemd_user_dir() {
                        Ok((dir, test_override)) => {
                            if !test_override && !systemctl_user_running() {
                                Err(ServiceError::new(
                                    "E_UNAVAILABLE",
                                    "systemd --user is not running; background timers require a systemd user session",
                                ))
                            } else {
                                match write_units_to_dir(
                                    &cfg,
                                    &dir,
                                    &task_id,
                                    &source,
                                    earliest_ms,
                                    true,
                                    req_net,
                                    req_power,
                                ) {
                                    Ok(timer_name) => {
                                        if !test_override {
                                            run_systemctl(&["daemon-reload"])
                                                .and_then(|()| {
                                                    run_systemctl(&["start", &timer_name])
                                                })
                                                .map(|()| BgReply {
                                                    value: Value::Unit.to_bytes(),
                                                })
                                                .map_err(|e| ServiceError::new("E_UNAVAILABLE", e))
                                        } else {
                                            Ok(BgReply {
                                                value: Value::Unit.to_bytes(),
                                            })
                                        }
                                    }
                                    Err(err) => Err(err),
                                }
                            }
                        }
                        Err(why) => Err(ServiceError::new("E_UNAVAILABLE", why)),
                    },
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
                }
            }
            BgJob::Unregister {
                token,
                task_id,
                replies,
            } => {
                registered_sources.remove(&task_id);
                let reply = match systemd_user_dir() {
                    Ok((dir, test_override)) => {
                        let live_systemd = !test_override && systemctl_user_running();
                        let mut removed = false;
                        for one_shot in [false, true] {
                            let base = systemd_unit_base(&cfg.app_id, cfg.dev, &task_id, one_shot);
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
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
                }
            }
        }
    }
}

/// Per-session Linux systemd user-timer background scheduler with an off-thread FIFO worker (P12).
pub struct LinuxSystemdBackgroundBackend {
    permitted: bool,
    app_id: String,
    dev: bool,
    exe_path: Option<PathBuf>,
    cancelled: Arc<Mutex<BTreeSet<(u64, u64)>>>,
    worker_tx: Option<mpsc::Sender<BgJob>>,
}

impl LinuxSystemdBackgroundBackend {
    pub fn new(grants: &str, app_id: String, dev: bool, exe_path: Option<PathBuf>) -> Self {
        let permitted = grants
            .lines()
            .any(|line| line.split_whitespace().next() == Some("background.sync"));
        Self {
            permitted,
            app_id,
            dev,
            exe_path,
            cancelled: Arc::default(),
            worker_tx: None,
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

    fn sender(&mut self) -> Result<&mpsc::Sender<BgJob>, ServiceError> {
        if self.worker_tx.is_none() {
            let (tx, rx) = mpsc::channel();
            let cfg = WorkerConfig {
                app_id: self.app_id.clone(),
                dev: self.dev,
                exe_path: self.exe_path.clone(),
                cancelled: self.cancelled.clone(),
            };
            thread::Builder::new()
                .name("exact-linux-bg".into())
                .spawn(move || worker_loop(cfg, rx))
                .map_err(|e| {
                    ServiceError::new("E_IO", format!("spawn background worker thread: {e}"))
                })?;
            self.worker_tx = Some(tx);
        }
        Ok(self.worker_tx.as_ref().unwrap())
    }
}

impl BackgroundBackend for LinuxSystemdBackgroundBackend {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies) {
        use abi::bg_action as act;
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let job = match req.action {
            act::AVAILABILITY => Ok(BgJob::Availability {
                token,
                replies: replies.clone(),
            }),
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
                    let req_power = matches!(items.get(4), Some(Value::Bool(true)));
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
                            earliest_ms,
                            req_net,
                            req_power,
                            replies: replies.clone(),
                        })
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
                    let req_power = matches!(items.get(2), Some(Value::Bool(true)));
                    Ok(BgJob::Request {
                        token,
                        task_id: req.task_id,
                        earliest_ms,
                        req_net,
                        req_power,
                        replies: replies.clone(),
                    })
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
                    Ok(BgJob::Unregister {
                        token,
                        task_id: req.task_id,
                        replies: replies.clone(),
                    })
                }
            }
            other => Err(ServiceError::new(
                "E_INVALID",
                format!("unknown background action {other}"),
            )),
        };

        match job {
            Ok(job) => match self.sender().and_then(|tx| {
                tx.send(job).map_err(|_| {
                    ServiceError::new("E_UNAVAILABLE", "background worker thread exited")
                })
            }) {
                Ok(()) => {}
                Err(err) => replies.give_service(token, ServiceReply::Bg(Err(err))),
            },
            Err(err) => replies.give_service(token, ServiceReply::Bg(Err(err))),
        }
    }

    fn stop(&mut self, token: Token) {
        self.cancelled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((token.opening(), token.request_id()));
    }

    fn close_opening(&mut self, _opening: u64) {}
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn b4_systemd_units_escape_directives_percent_dollar_power_and_network() {
        let exe = Path::new("/opt/my%app/$bin/exact");
        let (svc, tmr) = render_systemd_units(
            "com.example.demo\nInjected=1",
            exe,
            "task\nExecStart=/bin/evil",
            "bgSync",
            Some(30_000),
            false,
            true,
            true,
        )
        .unwrap();

        // No directive injection via newlines in task_id or app_id.
        assert!(!svc.contains("\nInjected=1"), "{svc}");
        assert!(!svc.contains("\nExecStart=/bin/evil"), "{svc}");
        assert!(!tmr.contains("\nInjected=1"), "{tmr}");
        // % and $ doubled in ExecStart, % doubled in ConditionFileIsExecutable.
        assert!(
            svc.contains(
                r#"ExecStart="/opt/my%%app/$$bin/exact" --background "bgSync" --require-network"#
            ),
            "{svc}"
        );
        assert!(
            svc.contains("ConditionFileIsExecutable=/opt/my%%app/$bin/exact\n"),
            "{svc}"
        );
        // Power condition honored, no bogus Persistent=true or After=network-online.target.
        assert!(svc.contains("ConditionACPower=true\n"), "{svc}");
        assert!(!svc.contains("After=network-online.target"), "{svc}");
        assert!(svc.contains("Restart=on-failure\n"), "{svc}");
        assert!(svc.contains("RestartForceExitStatus=75\n"), "{svc}");
        assert!(!tmr.contains("Persistent=true"), "{tmr}");

        // Source containing a newline is refused outright.
        assert!(render_systemd_units(
            "com.example.demo",
            exe,
            "sync",
            "bg\nEvil=1",
            Some(30_000),
            false,
            false,
            false,
        )
        .is_err());

        // /proc/net/route parsing distinguishes loopback-only from real UP routes.
        let lo_only = "Iface\tDestination\tGateway\tFlags\nlo\t0000007F\t00000000\t0001\n";
        let with_eth =
            "Iface\tDestination\tGateway\tFlags\nlo\t0000007F\t00000000\t0001\neth0\t00000000\t0102A8C0\t0003\n";
        assert!(!has_non_loopback_ipv4_route(lo_only));
        assert!(has_non_loopback_ipv4_route(with_eth));
    }
}
