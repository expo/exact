//! Windows Task Scheduler backend for compiled app-code background work (LLP 1279 step 5d, P12).
//!
//! Creates hidden per-user scheduled tasks under `\Exact\<app_id>\<task_id>` invoking
//! `"<exe>" --background <source>` with `CREATE_NO_WINDOW` / `<Hidden>true</Hidden>` so no window
//! opens on the user's desktop (LLP 1197.001). Unregistering or cleanup removes every task under
//! `\Exact\<app_id>\`.

use exact_library_session::{
    abi, services::BackgroundBackend, BgReply, BgRequest, Replies, ServiceError, ServiceReply,
    Token,
};
use exact_plan::Value;
use std::{
    collections::BTreeMap,
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sanitizes an app id or task id into a safe Task Scheduler path component (`[A-Za-z0-9._-]`).
pub fn sanitize_task_part(raw: &str) -> String {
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

/// Returns the Task Scheduler folder prefix for `app_id`, e.g. `\Exact\com.example.app\`.
pub fn task_folder(app_id: &str) -> String {
    format!("\\Exact\\{}", sanitize_task_part(app_id))
}

fn run_schtasks(args: &[&str]) -> Result<String, String> {
    let out = Command::new("schtasks.exe")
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

/// Lists all registered scheduled task names under `\Exact\<app_id>\`.
pub fn list_app_scheduled_tasks(app_id: &str) -> Result<Vec<String>, String> {
    let prefix = format!("{}\\", task_folder(app_id));
    let out = match run_schtasks(&["/Query", "/FO", "CSV", "/NH"]) {
        Ok(s) => s,
        Err(_) => return Ok(Vec::new()),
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

/// Removes every Windows scheduled task under `\Exact\<app_id>\`. Safe to run during uninstall or
/// cleanup.
pub fn clean_app_scheduled_tasks(app_id: &str) -> Result<usize, String> {
    let tasks = list_app_scheduled_tasks(app_id)?;
    let mut removed = 0usize;
    for tn in &tasks {
        if run_schtasks(&["/Delete", "/TN", tn, "/F"]).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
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
            _ => out.push(ch),
        }
    }
    out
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

/// Per-session Windows Task Scheduler background backend (P12).
pub struct WindowsTaskSchedulerBackend {
    permitted: bool,
    app_id: String,
    exe_path: Option<PathBuf>,
    registered_sources: BTreeMap<String, String>,
}

impl WindowsTaskSchedulerBackend {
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

    fn task_name(&self, task_id: &str, one_shot: bool) -> String {
        let part = sanitize_task_part(task_id);
        if one_shot {
            format!("{}\\{part}-once", task_folder(&self.app_id))
        } else {
            format!("{}\\{part}", task_folder(&self.app_id))
        }
    }

    fn create_task(
        &self,
        task_id: &str,
        source: &str,
        earliest_ms: Option<u64>,
        one_shot: bool,
        req_net: bool,
        req_power: bool,
    ) -> Result<String, ServiceError> {
        let exe = self
            .exe_path
            .clone()
            .or_else(|| std::env::current_exe().ok())
            .ok_or_else(|| {
                ServiceError::new("E_UNAVAILABLE", "cannot determine app executable path")
            })?;
        let tn = self.task_name(task_id, one_shot);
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
        let args = format!("--background {}", source);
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
            xml_escape(&self.app_id),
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
            sanitize_task_part(task_id)
        ));
        fs::write(&tmp_xml, &utf16)
            .map_err(|e| ServiceError::new("E_IO", format!("write task XML: {e}")))?;
        let xml_str = tmp_xml.to_string_lossy().into_owned();
        let res = run_schtasks(&["/Create", "/TN", &tn, "/XML", &xml_str, "/F"]);
        let _ = fs::remove_file(&tmp_xml);
        res.map_err(|e| ServiceError::new("E_UNAVAILABLE", e))?;
        Ok(tn)
    }
}

impl BackgroundBackend for WindowsTaskSchedulerBackend {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies) {
        use abi::bg_action as act;
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);
        let reply = match req.action {
            act::AVAILABILITY => match probe_task_scheduler() {
                Ok(()) => Ok(BgReply {
                    value: Value::list(vec![Value::str("system-relaunch"), Value::str("")])
                        .to_bytes(),
                }),
                Err(why) => Ok(BgReply {
                    value: Value::list(vec![Value::str("unavailable"), Value::str(&why)])
                        .to_bytes(),
                }),
            },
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
                    } else {
                        self.registered_sources
                            .insert(req.task_id.clone(), source.to_owned());
                        self.create_task(
                            &req.task_id,
                            source,
                            earliest_ms,
                            false,
                            req_net,
                            req_power,
                        )
                        .map(|_| BgReply {
                            value: Value::Unit.to_bytes(),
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
                    self.create_task(&req.task_id, &source, earliest_ms, true, req_net, req_power)
                        .map(|_| BgReply {
                            value: Value::Unit.to_bytes(),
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
                    self.registered_sources.remove(&req.task_id);
                    for one_shot in [false, true] {
                        let tn = self.task_name(&req.task_id, one_shot);
                        let _ = run_schtasks(&["/Delete", "/TN", &tn, "/F"]);
                    }
                    Ok(BgReply {
                        value: Value::Unit.to_bytes(),
                    })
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
