use exact_app::{
    background, blocking, files, interval, life, now_ms, random_bytes, secrets, sleep, spawn,
    timeout, Error, Instant, State,
};
use exact_types::ProbeResult;
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
struct PhoneCheck {
    life_events: Rc<State<Vec<String>>>,
    life_started: State<bool>,
}

exact_app::export!(PhoneCheck: runProbe, bgRefresh, bgProcess);

fn ok(status: &str, detail: String) -> Result<ProbeResult, Error> {
    Ok(ProbeResult {
        status: status.into(),
        detail,
    })
}

impl PhoneCheck {
    async fn run_probe(&self, probe: String) -> Result<ProbeResult, Error> {
        match probe.as_str() {
            "timers" => self.probe_timers().await,
            "life" => self.probe_life().await,
            "secret" => self.probe_secret().await,
            "face" => self.probe_face_unlock().await,
            "enclave" => self.probe_hardware_keys().await,
            "files" => self.probe_files().await,
            "background" => self.probe_background().await,
            other => Err(Error::code("E_UNKNOWN", other)),
        }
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
        ok(
            "TIMERS OK",
            format!(
                "5ms sleep x20 lateness p50={p50}us p95={p95}us | timeout={timed_out} | rand_distinct={} | now_ms={}",
                r1 != r2,
                now_ms()
            ),
        )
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
            Err(err) => format!("begin_background_task refused [{}]: {}", err.code, err.message),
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
        if !matched {
            return Err(Error::code("E_MISMATCH", "secret payload mismatch"));
        }
        ok(
            "SECRET OK",
            format!("bytes={} match=true | read={read_us}us", got.len()),
        )
    }

    async fn probe_face_unlock(&self) -> Result<ProbeResult, Error> {
        let opts = secrets::Options::new()
            .accessible(secrets::Accessible::WhenPasscodeSetThisDeviceOnly)
            .unlock(secrets::UnlockPolicy::UserPresence)
            .prompt("Confirm your identity to read the Exact phone-check secret");
        secrets::write_with("face_secret", b"verified-by-owner", &opts).await?;
        let got = secrets::read_with("face_secret", &opts)
            .await?
            .ok_or_else(|| Error::code("E_MISSING", "face_secret missing"))?;
        secrets::delete_with("face_secret", &opts).await?;
        ok(
            "FACE UNLOCK OK",
            format!("value={}", String::from_utf8_lossy(&got)),
        )
    }

    async fn probe_hardware_keys(&self) -> Result<ProbeResult, Error> {
        let opts = secrets::keys::KeyOptions::new()
            .accessible(secrets::Accessible::WhenUnlockedThisDeviceOnly)
            .prompt("Sign phone-check challenge");
        let k1 = secrets::keys::make("enclave_key", &opts).await?;
        let k2 = secrets::keys::make("peer_key", &opts).await?;
        let sig = secrets::keys::sign("enclave_key", b"exact-phone-challenge", &opts).await?;
        let s1 = secrets::keys::agree("enclave_key", &k2.public_key, &opts).await?;
        let s2 = secrets::keys::agree("peer_key", &k1.public_key, &opts).await?;
        let agree_ok = s1 == s2 && s1.len() == 32;
        secrets::keys::delete("enclave_key", &opts).await?;
        secrets::keys::delete("peer_key", &opts).await?;
        if !agree_ok {
            return Err(Error::code("E_ECDH", "ECDH shared secrets disagreed"));
        }
        ok(
            "HARDWARE KEYS OK",
            format!(
                "hw={} strongbox={} | pub={}B sig={}B | ecdh_match=true",
                k1.hardware_backed,
                k1.strong_box,
                k1.public_key.len(),
                sig.len()
            ),
        )
    }

    async fn probe_files(&self) -> Result<ProbeResult, Error> {
        let dirs = files::dirs().await?;
        let asset = files::asset_string("probe.txt").await?;
        let path = dirs.data.join("blocking-probe.txt");
        let written = blocking(move || {
            std::fs::write(&path, b"blocking-ok")
                .and_then(|()| std::fs::read_to_string(&path))
        })
        .await
        .map_err(|e| Error::code("E_THREAD", e.to_string()))?
        .map_err(|e| Error::code("E_IO", e.to_string()))?;

        let watch_dir = dirs.temp.join("watch-probe");
        std::fs::create_dir_all(&watch_dir).map_err(|e| Error::code("E_IO", e.to_string()))?;
        let mut watcher = files::watch(&watch_dir, false).await?;
        let touch = watch_dir.join("ping.txt");
        blocking(move || std::fs::write(touch, b"ping"))
            .await
            .map_err(|e| Error::code("E_THREAD", e.to_string()))?
            .map_err(|e| Error::code("E_IO", e.to_string()))?;
        let saw_event = timeout(Duration::from_secs(2), watcher.next())
            .await
            .ok()
            .flatten()
            .is_some();
        drop(watcher);

        ok(
            "FILES OK",
            format!(
                "data={} | asset={} | blocking={written} | watch_event={saw_event}",
                dirs.data.display(),
                asset.trim()
            ),
        )
    }

    async fn probe_background(&self) -> Result<ProbeResult, Error> {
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
            &background::RequestSpec::default().earliest(Duration::from_secs(15 * 60)),
        )
        .await?;
        let log = files::private::read("bg-log.txt")
            .await?
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let wakes = log.lines().count();
        ok(
            if wakes > 0 { "BG WOKE OK" } else { "BG REGISTERED OK" },
            format!(
                "lifetime={} ({}) | wakes={wakes} [{}]",
                avail.lifetime,
                avail.reason,
                log.replace('\n', "; ")
            ),
        )
    }
}
