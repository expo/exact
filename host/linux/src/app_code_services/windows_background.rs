//! Windows Task Scheduler backend for compiled app-code background work (LLP 1279 step 5d, P12).
//!
//! Creates hidden per-user, dev-isolated scheduled tasks via [`exact_linux_api::bg_names`]
//! (`\Exact\app\<enc_app>\<enc_task>-{r|o}` or `\Exact\dev\<enc_app>\<enc_task>-{r|o}`) invoking
//! `"<exe>" --background <source>` with `CREATE_NO_WINDOW` / `<Hidden>true</Hidden>` so no window
//! opens on the user's desktop (LLP 1197.001). Every `schtasks.exe` invocation runs on a
//! per-session FIFO worker thread so `register`, `request`, and `unregister` never block the
//! library's turn thread while preserving per-task call order.

use exact_library_session::{
    abi, services::BackgroundBackend, BgReply, BgRequest, Replies, ServiceError, ServiceReply,
    Token,
};
pub use exact_linux_api::bg_names::{
    clean_app_schedules, list_windows_scheduled_tasks as list_app_scheduled_tasks,
    windows_task_folder, windows_task_name,
};
use exact_plan::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Removes every Windows scheduled task owned by `(app_id, dev)`.
pub fn clean_app_scheduled_tasks(app_id: &str, dev: bool) -> Result<usize, String> {
    clean_app_schedules(app_id, dev)
}

fn schtasks_program() -> String {
    std::env::var("EXACT_SCHTASKS_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "schtasks.exe".to_owned())
}

fn run_schtasks(args: &[&str]) -> Result<String, String> {
    let out = Command::new(schtasks_program())
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("schtasks.exe {}: {e}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(format!(
            "schtasks.exe {} failed: {}",
            args.join(" "),
            if stderr.is_empty() {
                stdout.trim().to_owned()
            } else {
                stderr
            }
        ))
    }
}

/// Checks whether Windows Task Scheduler (`schtasks.exe`) is reachable on this machine.
pub fn probe_task_scheduler() -> Result<(), String> {
    run_schtasks(&["/?"]).map(|_| ())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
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

fn format_utc_start_boundary(delay_secs: u64) -> String {
    let target = SystemTime::now()
        .checked_add(Duration::from_secs(delay_secs))
        .unwrap_or_else(SystemTime::now);
    let secs = target
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    // Civil date from Unix days (Howard Hinnant algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

struct WorkerConfig {
    app_id: String,
    dev: bool,
    exe_path: Option<PathBuf>,
    cancelled: Arc<Mutex<BTreeSet<(u64, u64)>>>,
}

enum WinBgJob {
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

fn create_task(
    cfg: &WorkerConfig,
    task_id: &str,
    source: &str,
    earliest_ms: Option<u64>,
    one_shot: bool,
    req_net: bool,
    req_power: bool,
) -> Result<String, ServiceError> {
    check_no_control_chars("background source", source)?;
    let exe = cfg
        .exe_path
        .clone()
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| {
            ServiceError::new("E_UNAVAILABLE", "cannot determine app executable path")
        })?;
    let tn = windows_task_name(&cfg.app_id, cfg.dev, task_id, one_shot);
    let delay_secs = (earliest_ms.unwrap_or(60_000) / 1_000).max(60);
    let start_boundary = format_utc_start_boundary(delay_secs);
    let repetition = if one_shot {
        String::new()
    } else {
        let mins = (delay_secs / 60).max(1);
        format!(
            "      <Repetition>\n        <Interval>PT{mins}M</Interval>\n        <StopAtDurationEnd>false</StopAtDurationEnd>\n      </Repetition>\n"
        )
    };
    let args = format!("--background \"{}\"", source.replace('"', "\\\""));
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
           <RegistrationInfo>\r\n\
             <Description>Exact background task {} for {}</Description>\r\n\
           </RegistrationInfo>\r\n\
           <Triggers>\r\n\
             <TimeTrigger>\r\n\
               <StartBoundary>{start_boundary}</StartBoundary>\r\n\
               <Enabled>true</Enabled>\r\n\
         {repetition}\
             </TimeTrigger>\r\n\
           </Triggers>\r\n\
           <Principals>\r\n\
             <Principal id=\"Author\">\r\n\
               <LogonType>InteractiveToken</LogonType>\r\n\
               <RunLevel>LeastPrivilege</RunLevel>\r\n\
             </Principal>\r\n\
           </Principals>\r\n\
           <Settings>\r\n\
             <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
             <DisallowStartIfOnBatteries>{}</DisallowStartIfOnBatteries>\r\n\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
             <StartWhenAvailable>true</StartWhenAvailable>\r\n\
             <RunOnlyIfNetworkAvailable>{}</RunOnlyIfNetworkAvailable>\r\n\
             <Enabled>true</Enabled>\r\n\
             <Hidden>true</Hidden>\r\n\
             <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>\r\n\
           </Settings>\r\n\
           <Actions Context=\"Author\">\r\n\
             <Exec>\r\n\
               <Command>{}</Command>\r\n\
               <Arguments>{}</Arguments>\r\n\
             </Exec>\r\n\
           </Actions>\r\n\
         </Task>\r\n",
        xml_escape(task_id),
        xml_escape(&cfg.app_id),
        if req_power { "true" } else { "false" },
        if req_net { "true" } else { "false" },
        xml_escape(&exe.to_string_lossy()),
        xml_escape(&args),
    );
    // Task Scheduler expects UTF-16LE with BOM when `encoding="UTF-16"` is declared.
    let mut utf16 = Vec::with_capacity(2 + xml.len() * 2);
    utf16.extend_from_slice(&[0xFF, 0xFE]);
    for u in xml.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let tmp_xml = std::env::temp_dir().join(format!(
        "exact-task-{}-{}.xml",
        std::process::id(),
        exact_linux_api::bg_names::encode_component(task_id)
    ));
    fs::write(&tmp_xml, &utf16)
        .map_err(|e| ServiceError::new("E_IO", format!("write task XML: {e}")))?;
    let xml_str = tmp_xml.to_string_lossy().into_owned();
    let res = run_schtasks(&["/Create", "/TN", &tn, "/XML", &xml_str, "/F"]);
    let _ = fs::remove_file(&tmp_xml);
    res.map_err(|e| ServiceError::new("E_UNAVAILABLE", e))?;
    Ok(tn)
}

fn worker_loop(cfg: WorkerConfig, rx: mpsc::Receiver<WinBgJob>) {
    let mut registered_sources = BTreeMap::<String, String>::new();
    while let Ok(job) = rx.recv() {
        match job {
            WinBgJob::Availability { token, replies } => {
                if is_cancelled(&cfg.cancelled, token) {
                    continue;
                }
                let reply = match probe_task_scheduler() {
                    Ok(()) => Ok(BgReply {
                        value: Value::list(vec![Value::str("system-relaunch"), Value::str("")])
                            .to_bytes(),
                    }),
                    Err(why) => Ok(BgReply {
                        value: Value::list(vec![Value::str("unavailable"), Value::str(&why)])
                            .to_bytes(),
                    }),
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
                }
            }
            WinBgJob::Register {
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
                registered_sources.insert(task_id.clone(), source.clone());
                let reply = create_task(
                    &cfg,
                    &task_id,
                    &source,
                    earliest_ms,
                    false,
                    req_net,
                    req_power,
                )
                .map(|_| BgReply {
                    value: Value::Unit.to_bytes(),
                });
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
                }
            }
            WinBgJob::Request {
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
                    Some(source) => create_task(
                        &cfg,
                        &task_id,
                        &source,
                        earliest_ms,
                        true,
                        req_net,
                        req_power,
                    )
                    .map(|_| BgReply {
                        value: Value::Unit.to_bytes(),
                    }),
                };
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(token, ServiceReply::Bg(reply));
                }
            }
            WinBgJob::Unregister {
                token,
                task_id,
                replies,
            } => {
                registered_sources.remove(&task_id);
                for one_shot in [false, true] {
                    let tn = windows_task_name(&cfg.app_id, cfg.dev, &task_id, one_shot);
                    let _ = run_schtasks(&["/Delete", "/TN", &tn, "/F"]);
                }
                if !is_cancelled(&cfg.cancelled, token) {
                    replies.give_service(
                        token,
                        ServiceReply::Bg(Ok(BgReply {
                            value: Value::Unit.to_bytes(),
                        })),
                    );
                }
            }
        }
    }
}

/// Per-session Windows Task Scheduler background backend with an off-thread FIFO worker (P12).
pub struct WindowsTaskSchedulerBackend {
    permitted: bool,
    app_id: String,
    dev: bool,
    exe_path: Option<PathBuf>,
    cancelled: Arc<Mutex<BTreeSet<(u64, u64)>>>,
    worker_tx: Option<mpsc::Sender<WinBgJob>>,
}

impl WindowsTaskSchedulerBackend {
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

    fn sender(&mut self) -> Result<&mpsc::Sender<WinBgJob>, ServiceError> {
        if self.worker_tx.is_none() {
            let (tx, rx) = mpsc::channel();
            let cfg = WorkerConfig {
                app_id: self.app_id.clone(),
                dev: self.dev,
                exe_path: self.exe_path.clone(),
                cancelled: self.cancelled.clone(),
            };
            thread::Builder::new()
                .name("exact-win-bg".into())
                .spawn(move || worker_loop(cfg, rx))
                .map_err(|e| {
                    ServiceError::new("E_IO", format!("spawn background worker thread: {e}"))
                })?;
            self.worker_tx = Some(tx);
        }
        Ok(self.worker_tx.as_ref().unwrap())
    }
}

impl BackgroundBackend for WindowsTaskSchedulerBackend {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies) {
        use abi::bg_action as act;
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let job = match req.action {
            act::AVAILABILITY => Ok(WinBgJob::Availability {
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
                        Ok(WinBgJob::Register {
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
                    Ok(WinBgJob::Request {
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
                    Ok(WinBgJob::Unregister {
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
