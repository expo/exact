//! Android live-reload runner for `exact dev android` (LLP 1279).
//!
//! Builds the development APK once, then on edits that change only `app.rs` compiles only `app.rs`
//! into a stripped `.so` with a new filename, pushes only that file to the selected device, and
//! restarts `ExactActivity` at the same URL without compiling any part of the Android host.

use super::dev_cache;
use exact_android_tool::app_code;
use exact_diag::Diagnostic;
use exact_op::Verdict;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
struct Device {
    adb: PathBuf,
    serial: String,
    abi: String,
    rust_target: String,
}

struct Running {
    pkg: String,
    api_level: u32,
    non_code_digest: String,
    code_digest: Option<String>,
    pushed_name: Option<String>,
}

pub(super) struct AndroidRunner {
    app: PathBuf,
    cache_dir: PathBuf,
    pub(super) generation: u64,
    pub(super) active: bool,
    device: Option<Device>,
    running: Option<Running>,
}

impl AndroidRunner {
    pub(super) fn new(app: PathBuf) -> Self {
        let cache_dir = dev_cache(&app, "dev-android");
        Self {
            app,
            cache_dir,
            generation: 0,
            active: false,
            device: None,
            running: None,
        }
    }

    pub(super) fn launch(&mut self) -> Result<(), Vec<Diagnostic>> {
        self.active = true;
        if self.device.is_none() {
            self.device = Some(select_device().map_err(|e| vec![super::refused(e, None)])?);
        }
        self.reload(true)
    }

    pub(super) fn build_once(&self) -> Result<PathBuf, Vec<Diagnostic>> {
        check_android(&self.app)?;
        let apk = self.cache_dir.join("app.apk");
        build_dev_apk(&self.app, "arm64-v8a", &apk).map_err(|e| vec![super::refused(e, None)])?;
        Ok(apk)
    }

    pub(super) fn reload(&mut self, force_full: bool) -> Result<(), Vec<Diagnostic>> {
        if !self.active {
            return Ok(());
        }
        let Some(device) = self.device.clone() else {
            return Ok(());
        };
        let non_code = non_code_digest(&self.app);
        let code = code_digest(&self.app);

        // Fast path: only `app.rs` changed. Compile only `app.rs`, push only the new `.so`, and
        // restart `ExactActivity` without rebuilding any part of the Android host.
        if !force_full {
            if let Some(running) = self.running.as_mut() {
                if running.non_code_digest == non_code && running.code_digest == code {
                    eprintln!(
                        "exact dev (Android): nothing in the app changed, so it keeps running"
                    );
                    return Ok(());
                }
                if running.non_code_digest == non_code
                    && app_code::present(&self.app)
                    && running.code_digest.is_some()
                    && code != running.code_digest
                {
                    let next_gen = self.generation + 1;
                    let work = self.cache_dir.join("app-code");
                    let out_dir = work.join("out");
                    let name = format!("libexact_app_code_{}_{}.so", std::process::id(), next_gen);
                    let local_so = out_dir.join(&name);
                    app_code::build(
                        &self.app,
                        &work,
                        &device.rust_target,
                        running.api_level,
                        false,
                        &local_so,
                    )
                    .map_err(|e| vec![super::refused(e, None)])?;

                    let remote_dir =
                        format!("/sdcard/Android/data/{}/files/exact-app-code", running.pkg);
                    let remote_so = format!("{remote_dir}/{name}");
                    run_adb(
                        &device,
                        &["push", &local_so.to_string_lossy(), &remote_so],
                        "push app.rs library",
                    )
                    .map_err(|e| vec![super::refused(e, None)])?;

                    let cleanup = running
                        .pushed_name
                        .as_deref()
                        .map(|prev| format!("rm -f '{remote_dir}/{prev}' && "))
                        .unwrap_or_default();
                    let script = format!(
                        "mkdir -p '{remote_dir}' && chmod 0755 '{remote_dir}' && printf '%s\\n' '{name}' > '{remote_dir}/current' && chmod 0644 '{remote_dir}/current' '{remote_so}' && {cleanup}am start -S -n '{}/exact.android.ExactActivity'",
                        running.pkg
                    );
                    run_adb(&device, &["shell", &script], "restart Android app")
                        .map_err(|e| vec![super::refused(e, None)])?;

                    if let Some(prev) = running.pushed_name.replace(name.clone()) {
                        let _ = fs::remove_file(out_dir.join(prev));
                    }
                    running.code_digest = code;
                    self.generation = next_gen;
                    eprintln!(
                        "exact dev (Android): reloaded {} ({name}) on {}",
                        running.pkg, device.serial
                    );
                    return Ok(());
                }
            }
        }

        // Full path: initial launch or non-`app.rs` files changed.
        check_android(&self.app)?;
        let settings = exact_android_tool::hybrid_settings(&self.app, false)
            .map_err(|e| vec![super::refused(e, None)])?;
        let app_id = settings
            .split(':')
            .nth(1)
            .ok_or_else(|| vec![super::refused("invalid Android manifest settings", None)])?;
        let pkg = app_id.replace('-', "_");
        let manifest =
            contract::Manifest::read(&self.app).map_err(|e| vec![super::refused(e, None)])?;
        let draws = manifest.json.pointer("/worlds/world").is_some()
            || manifest.json["surfaces"]
                .as_object()
                .is_some_and(|rows| !rows.is_empty());
        let api_level = exact_android_tool::minimum_sdk(&manifest.json, draws)
            .map_err(|e| vec![super::refused(e, None)])?;

        eprintln!(
            "exact dev (Android): building APK for {} ({})...",
            device.serial, device.abi
        );
        let apk = self.cache_dir.join("app.apk");
        build_dev_apk(&self.app, &device.abi, &apk).map_err(|e| vec![super::refused(e, None)])?;

        run_adb(
            &device,
            &["install", "-r", &apk.to_string_lossy()],
            "install Android APK",
        )
        .map_err(|e| vec![super::refused(e, None)])?;

        let remote_dir = format!("/sdcard/Android/data/{pkg}/files/exact-app-code");
        let launch_cmd = format!(
            "rm -rf '{remote_dir}' && mkdir -p '{remote_dir}' && chmod 0755 '{remote_dir}' && am start -S -n '{pkg}/exact.android.ExactActivity'"
        );
        run_adb(&device, &["shell", &launch_cmd], "launch Android app")
            .map_err(|e| vec![super::refused(e, None)])?;

        self.generation += 1;
        self.running = Some(Running {
            pkg: pkg.clone(),
            api_level,
            non_code_digest: non_code,
            code_digest: code,
            pushed_name: None,
        });
        eprintln!("exact dev (Android): running {pkg} on {}", device.serial);
        Ok(())
    }
}

fn check_android(app: &Path) -> Result<(), Vec<Diagnostic>> {
    let argv = ["check", "android"].map(String::from);
    let outcome = crate::parse::parse(&crate::grammar(), &argv, app)
        .map_or_else(exact_op::Outcome::refused, |(op, req)| (op.handler)(&req));
    if Verdict::of(&outcome.findings, false) != Verdict::Pass {
        return Err(outcome.findings);
    }
    Ok(())
}

fn build_dev_apk(app: &Path, abi: &str, out_apk: &Path) -> Result<(), String> {
    if std::env::var_os("EXACT_TOOLCHAIN_ROOT").is_some() {
        return Err(
            "Android cannot use app.rs with a prebuilt host pack yet; build from an Exact checkout on macOS or Linux without --host-pack."
                .into(),
        );
    }
    if let Some(parent) = out_apk.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let root = contract::root::checkout();
    let exact = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new("sh");
    cmd.current_dir(&root)
        .arg("android/hybrid/build.sh")
        .arg(app)
        .arg("--out")
        .arg(out_apk)
        .args([
            "--profile",
            "host-dev",
            "--core",
            "--steps",
            "--all-features",
        ])
        .args(["--abis", abi])
        .envs(exact_android_tool::builder_java()?)
        .env("EXACT_ANDROID_TOOLS", exact)
        .stdout(Stdio::inherit());
    let output = cmd
        .output()
        .map_err(|e| format!("start Android builder: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_owned());
    }
    Ok(())
}

fn find_adb() -> PathBuf {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(sdk) = std::env::var_os(var) {
            let candidate = PathBuf::from(sdk).join("platform-tools/adb");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    if let Some(home) = std::env::home_dir() {
        for rel in [
            "Library/Android/sdk/platform-tools/adb",
            "Android/Sdk/platform-tools/adb",
        ] {
            let candidate = home.join(rel);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("adb")
}

fn select_device() -> Result<Device, String> {
    let adb = find_adb();
    let out = Command::new(&adb)
        .arg("devices")
        .output()
        .map_err(|e| format!("run {}: {e}", adb.display()))?;
    if !out.status.success() {
        return Err(format!(
            "adb devices failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let online: Vec<String> = stdout
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            (state == "device").then(|| serial.to_owned())
        })
        .collect();

    let wanted = std::env::var("ANDROID_SERIAL")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let serial =
        match wanted {
            Some(serial) => {
                if !online.iter().any(|s| s == &serial) {
                    return Err(format!(
                    "Android device `{serial}` from ANDROID_SERIAL is not online (connected: {}).",
                    if online.is_empty() {
                        "none".to_owned()
                    } else {
                        online.join(", ")
                    }
                ));
                }
                serial
            }
            None => match online.as_slice() {
                [only] => only.clone(),
                [] => return Err(
                    "No Android device or emulator is connected; start one or set ANDROID_SERIAL."
                        .into(),
                ),
                many => {
                    return Err(format!(
                        "Multiple Android devices are connected ({}); set ANDROID_SERIAL=<serial>.",
                        many.join(", ")
                    ))
                }
            },
        };

    let abi_out = Command::new(&adb)
        .args(["-s", &serial, "shell", "getprop", "ro.product.cpu.abilist"])
        .output()
        .map_err(|e| format!("query ABI on {serial}: {e}"))?;
    let abilist = String::from_utf8_lossy(&abi_out.stdout);
    let abi = abilist
        .trim()
        .split(',')
        .find(|name| matches!(*name, "arm64-v8a" | "armeabi-v7a"))
        .unwrap_or("arm64-v8a")
        .to_owned();
    let rust_target = match abi.as_str() {
        "armeabi-v7a" => "armv7-linux-androideabi",
        _ => "aarch64-linux-android",
    }
    .to_owned();

    Ok(Device {
        adb,
        serial,
        abi,
        rust_target,
    })
}

fn run_adb(device: &Device, args: &[&str], step: &str) -> Result<(), String> {
    let out = Command::new(&device.adb)
        .args(["-s", &device.serial])
        .args(args)
        .output()
        .map_err(|e| format!("{step}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "{step} on {} failed: {}{}",
            device.serial,
            stderr.trim(),
            stdout.trim()
        ));
    }
    Ok(())
}

fn code_digest(app: &Path) -> Option<String> {
    let bytes = fs::read(app.join("app.rs")).ok()?;
    Some(exact_toolchain::digest(&bytes))
}

fn non_code_digest(app: &Path) -> String {
    let mut files = BTreeMap::new();
    collect_inputs(app, app, &mut files);
    exact_toolchain::digest(format!("{files:?}").as_bytes())
}

fn collect_inputs(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
    let Ok(read) = fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.')
            || matches!(name_str, "target" | "node_modules")
            || name_str.ends_with(".log")
        {
            continue;
        }
        let path = entry.path();
        if path == root.join("app.rs") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            collect_inputs(root, &path, out);
        } else if meta.is_file() {
            if let Ok(bytes) = fs::read(&path) {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_owned();
                out.insert(rel, exact_toolchain::digest(&bytes));
            }
        }
    }
}
