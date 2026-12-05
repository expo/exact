// Native crashes outside Rust, from the exit reasons Android keeps for the app
// (`ApplicationExitInfo`), which the shell sends at launch as `android.exits`.
// An exit names its process, so each service records its process ID beside its
// session; the next launch matches the exit to the session that crashed.

/// The processes remembered, newest last: enough for the launches between two reads.
const PROCESSES: usize = 16;

/// `ApplicationExitInfo.REASON_SIGNALED` and `REASON_CRASH_NATIVE`.
const SIGNALED: i64 = 2;
const CRASH_NATIVE: i64 = 5;

fn signal_name(signal: i64) -> String {
    match signal {
        4 => "SIGILL".into(),
        5 => "SIGTRAP".into(),
        6 => "SIGABRT".into(),
        7 => "SIGBUS".into(),
        8 => "SIGFPE".into(),
        11 => "SIGSEGV".into(),
        n => format!("SIG{n}"),
    }
}

impl Service {
    fn processes_path(&self) -> PathBuf {
        self.dir.join("processes.json")
    }

    /// Records this process's session, its start and build, for the exit a later launch reads.
    fn started(&self) {
        let mut o = read_json(&self.processes_path());
        let mut list = o["processes"].as_array().cloned().unwrap_or_default();
        list.push(
            json!({ "pid": std::process::id(), "session": self.session, "entry": self.entry }),
        );
        let skip = list.len().saturating_sub(PROCESSES);
        o["processes"] = list.into_iter().skip(skip).collect();
        let _ = std::fs::write(self.processes_path(), o.to_string());
    }

    /// Turns each exit by a fatal signal, newer than the last one read, into its session's
    /// `native.exception`, unless that session's panic or Kotlin exception is already its crash.
    fn exits(&mut self, e: &Value) {
        let mut o = read_json(&self.processes_path());
        let seen = o["seen"].as_f64().unwrap_or(0.0);
        let processes = o["processes"].as_array().cloned().unwrap_or_default();
        let mut latest = seen;
        for exit in e["exits"].as_array().into_iter().flatten() {
            let time = exit["timestamp"].as_f64().unwrap_or(0.0) / 1000.0;
            latest = latest.max(time);
            let (reason, signal) = (
                exit["reason"].as_i64(),
                exit["status"].as_i64().unwrap_or(0),
            );
            let fatal = reason == Some(CRASH_NATIVE)
                || (reason == Some(SIGNALED) && matches!(signal, 4 | 5 | 6 | 7 | 8 | 11));
            if time <= seen || !fatal {
                continue;
            }
            // A process ID is reused: the newest process with it that started before the exit.
            let Some(process) = processes.iter().rev().find(|p| {
                p["pid"].as_i64() == exit["pid"].as_i64()
                    && p["entry"]["start"]
                        .as_f64()
                        .is_some_and(|start| start <= time)
            }) else {
                continue;
            };
            let Some(crashed) = process["session"].as_str() else {
                continue;
            };
            if crashed == self.session || self.crashed.iter().any(|c| c == crashed) {
                continue;
            }
            self.crashed.push(crashed.into());
            if !self.sessions.contains_key(crashed) {
                self.sessions
                    .insert(crashed.into(), process["entry"].clone());
            }
            let message = exit["description"]
                .as_str()
                .filter(|d| !d.is_empty())
                .map_or_else(|| format!("fatal signal {signal}"), str::to_string);
            let attrs = object(json!({
                "exception.type": signal_name(signal),
                "exception.message": message,
                "expo.error.source": "nativeCrash",
                "expo.error.is_fatal": true,
                "expo.crash.signal": signal_name(signal),
                "expo.crash.signal_number": signal,
            }));
            self.log(
                crashed.into(),
                time,
                "fatal",
                "native.exception",
                None,
                (attrs, 0),
            );
        }
        if latest > seen {
            o["seen"] = latest.into();
            let _ = std::fs::write(self.processes_path(), o.to_string());
        }
    }
}
