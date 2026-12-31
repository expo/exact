use exact_app::{
    background, blocking, files, interval, life, now_ms, random_bytes, secrets, sleep, spawn,
    timeout, Error, Instant, State, Table,
};
use exact_types::{ProbeLine, ProbeResult};
use std::io::Write;
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
struct PhoneCheck {
    life_events: Rc<State<Vec<String>>>,
    life_started: State<bool>,
}

exact_app::export!(PhoneCheck: runAuto, runProbe, bgRefresh, bgProcess);

fn emit_line(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
    let _ = err.flush();
    #[cfg(target_os = "android")]
    {
        if let Ok(c) = std::ffi::CString::new(line) {
            #[link(name = "log")]
            extern "C" {
                fn __android_log_write(
                    prio: std::ffi::c_int,
                    tag: *const std::ffi::c_char,
                    text: *const std::ffi::c_char,
                ) -> std::ffi::c_int;
            }
            // SAFETY: `c"Exact"` and `c` are valid NUL-terminated C strings.
            unsafe {
                __android_log_write(4, c"Exact".as_ptr(), c.as_ptr());
            }
        }
    }
}

fn ok(status: &str, detail: String) -> Result<ProbeResult, Error> {
    Ok(ProbeResult {
        status: status.into(),
        detail,
    })
}

fn auto_line(probe: &str, res: Result<ProbeResult, Error>) -> ProbeLine {
    let line = match res {
        Ok(r) => format!("PHONE {probe} OK: {}", r.detail),
        Err(err) => format!("PHONE {probe} WRONG: [{}] {}", err.code, err.message),
    };
    emit_line(&line);
    ProbeLine {
        id: probe.into(),
        line,
    }
}

impl PhoneCheck {
    /// Runs every probe that requires no person and asks for no permission at startup, printing
    /// one `PHONE <probe> OK: <values>` or `PHONE <probe> WRONG: <values>` line per probe to
    /// stderr and returning the same lines for display on screen.
    async fn run_auto(&self) -> Result<Table<ProbeLine>, Error> {
        let mut lines = Vec::with_capacity(6);
        lines.push(auto_line("timers", self.probe_timers().await));
        lines.push(auto_line("life", self.probe_life().await));
        lines.push(auto_line("secret", self.probe_secret().await));
        lines.push(auto_line("enclave", self.probe_hardware_keys().await));
        lines.push(auto_line("files", self.probe_files().await));
        lines.push(auto_line("background", self.probe_background().await));
        Ok(Table::from(lines))
    }

    async fn run_probe(&self, probe: String) -> Result<ProbeResult, Error> {
        let res = match probe.as_str() {
            "timers" => self.probe_timers().await,
            "life" => self.probe_life().await,
            "secret" => self.probe_secret().await,
            "face" => self.probe_face_unlock().await,
            "enclave" => self.probe_hardware_keys().await,
            "files" => self.probe_files().await,
            "picker" => self.probe_picker().await,
            "background" => self.probe_background().await,
            other => Err(Error::code("E_UNKNOWN", other)),
        };
        if let Ok(ref r) = res {
            emit_line(&format!("PHONE_CHECK {} | {}", r.status, r.detail));
        }
        res
    }

    async fn bg_refresh(&self) -> Result<String, Error> {
        let stamp = format!("refresh@{}", now_ms());
        let mut log = files::private::read("bg-log.txt")
            .await?
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        if !log.is_empty() {
            log.push('\n');
        }
        log.push_str(&stamp);
        files::private::write("bg-log.txt", log.as_bytes()).await?;
        Ok("bg-refresh-ok".into())
    }

    async fn bg_process(&self) -> Result<String, Error> {
        let stamp = format!("process@{}", now_ms());
        let mut log = files::private::read("bg-log.txt")
            .await?
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        if !log.is_empty() {
            log.push('\n');
        }
        log.push_str(&stamp);
        files::private::write("bg-log.txt", log.as_bytes()).await?;
        Ok("bg-process-ok".into())
    }

    async fn probe_timers(&self) -> Result<ProbeResult, Error> {
        let target = Duration::from_millis(5);
        let mut lateness_us = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            sleep(target).await;
            let elapsed = t0.elapsed();
            lateness_us.push(elapsed.saturating_sub(target).as_micros());
        }
        lateness_us.sort_unstable();
        let p50 = lateness_us[lateness_us.len() / 2];
        let p95 = lateness_us[(lateness_us.len() * 95) / 100];

        let mut iv = interval(Duration::from_millis(4));
        let _ = iv.tick().await;
        let _ = iv.tick().await;
        let timed_out = timeout(Duration::from_millis(5), sleep(Duration::from_secs(5)))
            .await
            .is_err();
        let r1 = random_bytes(32);
        let r2 = random_bytes(32);
        let rand_distinct = r1 != r2;
        let now = now_ms();
        let detail = format!(
            "5ms sleep x20 lateness p50={p50}us p95={p95}us | timeout={timed_out} | rand_distinct={rand_distinct} | now_ms={now}"
        );
        if !timed_out || !rand_distinct || now <= 1_600_000_000_000 {
            return Err(Error::code("E_CHECK", detail));
        }
        ok("TIMERS OK", detail)
    }

    async fn probe_life(&self) -> Result<ProbeResult, Error> {
        if !self.life_started.get() {
            self.life_started.set(true);
            let log = Rc::clone(&self.life_events);
            spawn(async move {
                let mut stream = exact_app::life();
                while let Some(ev) = stream.next().await {
                    log.with_mut(|entries| entries.push(format!("{ev:?}")));
                }
            });
        }
        let state = life::state();
        let bg_note = match life::begin_background_task("phone-check-flush").await {
            Ok(task) => {
                let rem = task
                    .remaining()
                    .map(|d| format!("{}s", d.as_secs()))
                    .unwrap_or_else(|| "unlimited".into());
                task.end();
                format!("begin_background_task OK (remaining={rem})")
            }
            Err(err) if err.code == "E_UNSUPPORTED" => format!(
                "begin_background_task refused [{}]: {}",
                err.code, err.message
            ),
            Err(err) => return Err(err),
        };
        let events = self.life_events.get().join(",");
        ok(
            "LIFE OK",
            format!("state={state:?} | {bg_note} | seen=[{events}]"),
        )
    }

    async fn probe_secret(&self) -> Result<ProbeResult, Error> {
        let payload = vec![0xA5u8; 80 * 1024];
        let opts =
            secrets::Options::new().accessible(secrets::Accessible::WhenUnlockedThisDeviceOnly);
        secrets::write_with("phone_secret", &payload, &opts).await?;
        let t0 = Instant::now();
        let got = secrets::read_with("phone_secret", &opts)
            .await?
            .ok_or_else(|| Error::code("E_MISSING", "phone_secret missing after write"))?;
        let read_us = t0.elapsed().as_micros();
        let matched = got == payload;
        secrets::delete_with("phone_secret", &opts).await?;
        let gone = secrets::read_with("phone_secret", &opts).await?.is_none();
        if !matched || !gone {
            return Err(Error::code(
                "E_MISMATCH",
                format!("matched={matched} deleted={gone}"),
            ));
        }
        ok(
            "SECRET OK",
            format!(
                "bytes={} match=true deleted=true | read={read_us}us",
                got.len()
            ),
        )
    }

    async fn probe_face_unlock(&self) -> Result<ProbeResult, Error> {
        let t0 = Instant::now();
        let opts = secrets::Options::new()
            .accessible(secrets::Accessible::WhenPasscodeSetThisDeviceOnly)
            .unlock(secrets::UnlockPolicy::UserPresence)
            .prompt("Confirm your identity to read the Exact phone-check secret");
        secrets::write_with("face_secret", b"verified-by-owner", &opts).await?;
        let got = secrets::read_with("face_secret", &opts)
            .await?
            .ok_or_else(|| Error::code("E_MISSING", "face_secret missing"))?;
        let elapsed_ms = t0.elapsed().as_millis();
        secrets::delete_with("face_secret", &opts).await?;
        ok(
            "FACE UNLOCK OK",
            format!(
                "value={} | elapsed={elapsed_ms}ms",
                String::from_utf8_lossy(&got)
            ),
        )
    }

    async fn probe_hardware_keys(&self) -> Result<ProbeResult, Error> {
        let t0 = Instant::now();
        let opts = secrets::keys::KeyOptions::new()
            .accessible(secrets::Accessible::WhenUnlockedThisDeviceOnly);
        let k1 = secrets::keys::make("enclave_key", &opts).await?;
        let k2 = secrets::keys::make("peer_key", &opts).await?;
        let sig = secrets::keys::sign("enclave_key", b"exact-phone-challenge", &opts).await?;
        // Android offers key agreement with a hardware key from version 12.
        let ecdh = match secrets::keys::agree("enclave_key", &k2.public_key, &opts).await {
            Ok(s1) => {
                let s2 = secrets::keys::agree("peer_key", &k1.public_key, &opts).await?;
                (s1 == s2 && s1.len() == 32).to_string()
            }
            Err(e) if e.code == "E_UNSUPPORTED" => "needs Android 12".into(),
            Err(e) => return Err(e),
        };
        let elapsed_ms = t0.elapsed().as_millis();
        let agree_ok = k1.public_key.len() == 65 && !sig.is_empty() && ecdh != "false";
        secrets::keys::delete("enclave_key", &opts).await?;
        secrets::keys::delete("peer_key", &opts).await?;
        if !agree_ok {
            return Err(Error::code("E_ECDH", "ECDH shared secrets disagreed"));
        }
        ok(
            "HARDWARE KEYS OK",
            format!(
                "hw={} strongbox={} | pub={}B sig={}B | ecdh_match={ecdh} | elapsed={elapsed_ms}ms",
                k1.hardware_backed,
                k1.strong_box,
                k1.public_key.len(),
                sig.len()
            ),
        )
    }

    async fn probe_files(&self) -> Result<ProbeResult, Error> {
        let t0 = Instant::now();
        let dirs = files::dirs().await?;
        let asset = files::asset_string("probe.txt").await?;
        let path = dirs.data.join("blocking-probe.txt");
        let written = blocking(move || {
            std::fs::write(&path, b"blocking-ok").and_then(|()| std::fs::read_to_string(&path))
        })
        .await
        .map_err(|e| Error::code("E_THREAD", e.to_string()))?
        .map_err(|e| Error::code("E_IO", e.to_string()))?;

        files::private::write("auto-private.txt", b"private-ok").await?;
        let priv_got = files::private::read("auto-private.txt")
            .await?
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        files::private::remove("auto-private.txt").await?;

        let watch_dir = dirs.temp.join("watch-probe");
        std::fs::create_dir_all(&watch_dir).map_err(|e| Error::code("E_IO", e.to_string()))?;
        let mut watcher = files::watch(&watch_dir, false).await?;
        let touch = watch_dir.join(format!("ping-{}.txt", now_ms()));
        blocking(move || std::fs::write(&touch, b"ping"))
            .await
            .map_err(|e| Error::code("E_THREAD", e.to_string()))?
            .map_err(|e| Error::code("E_IO", e.to_string()))?;
        let saw_event = timeout(Duration::from_secs(2), watcher.next())
            .await
            .ok()
            .flatten()
            .is_some();
        drop(watcher);
        let elapsed_ms = t0.elapsed().as_millis();

        let detail = format!(
            "data={} | asset={} | blocking={written} | private={priv_got} | watch_event={saw_event} | elapsed={elapsed_ms}ms",
            dirs.data.display(),
            asset.trim()
        );
        if asset.trim() != "exact-phone-check-asset-v1"
            || written != "blocking-ok"
            || priv_got != "private-ok"
            || !saw_event
        {
            return Err(Error::code("E_CHECK", detail));
        }
        ok("FILES OK", detail)
    }

    async fn probe_picker(&self) -> Result<ProbeResult, Error> {
        let t0 = Instant::now();
        let items = files::pick(&files::PickOptions::default()).await?;
        let first = items
            .first()
            .ok_or_else(|| Error::code("E_EMPTY", "no file selected"))?;
        let opened = files::open_picked(&first.token, false).await?;
        let bytes = if let Some(path) = opened.path.clone() {
            blocking(move || std::fs::read(&path))
                .await
                .map_err(|e| Error::code("E_THREAD", e.to_string()))?
                .map_err(|e| Error::code("E_IO", e.to_string()))?
        } else if let Some(fd) = opened.fd {
            #[cfg(unix)]
            {
                use std::io::Read;
                use std::os::unix::io::FromRawFd;
                blocking(move || {
                    // SAFETY: `open_picked` detached this POSIX fd for this call's exclusive read.
                    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
                    let mut buf = Vec::new();
                    file.read_to_end(&mut buf)?;
                    Ok::<_, std::io::Error>(buf)
                })
                .await
                .map_err(|e| Error::code("E_THREAD", e.to_string()))?
                .map_err(|e| Error::code("E_IO", e.to_string()))?
            }
            #[cfg(not(unix))]
            {
                let _ = fd;
                return Err(Error::code("E_UNSUPPORTED", "fd open requires unix"));
            }
        } else {
            return Err(Error::code(
                "E_IO",
                "picked handle returned neither path nor fd",
            ));
        };
        let elapsed_ms = t0.elapsed().as_millis();
        opened.close();
        let preview = String::from_utf8_lossy(&bytes);
        let snippet: String = preview.trim().chars().take(32).collect();
        ok(
            "PICKER OK",
            format!(
                "name={} | bytes={} | text={snippet} | elapsed={elapsed_ms}ms",
                first.name,
                bytes.len()
            ),
        )
    }

    async fn probe_background(&self) -> Result<ProbeResult, Error> {
        let t0 = Instant::now();
        let avail = background::availability().await?;
        background::register(
            "refresh",
            &background::TaskSpec::refresh("bgRefresh")
                .earliest(Duration::from_secs(15 * 60))
                .requires_network(true),
        )
        .await?;
        background::register(
            "process",
            &background::TaskSpec::processing("bgProcess")
                .earliest(Duration::from_secs(15 * 60))
                .requires_power(true),
        )
        .await?;
        background::request(
            "refresh",
            &background::RequestSpec::default().earliest(Duration::from_millis(1)),
        )
        .await?;
        let log = files::private::read("bg-log.txt")
            .await?
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let wakes = log.lines().count();
        let elapsed_ms = t0.elapsed().as_millis();
        ok(
            if wakes > 0 {
                "BG WOKE OK"
            } else {
                "BG REGISTERED OK"
            },
            format!(
                "lifetime={} ({}) | wakes={wakes} [{}] | elapsed={elapsed_ms}ms",
                avail.lifetime,
                avail.reason,
                log.replace('\n', "; ")
            ),
        )
    }
}
