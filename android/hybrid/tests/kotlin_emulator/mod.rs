use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub(super) fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonical repo root")
}

pub(super) fn build_host_tools(packages: &[&str]) -> PathBuf {
    let status = Command::new("cargo")
        .args(["build", "--offline", "--manifest-path"])
        .arg(repo_root().join("Cargo.toml"))
        .args(["--profile", "host-dev", "--bins"])
        .args(packages.iter().flat_map(|package| ["-p", *package]))
        .status()
        .expect("cargo build host-dev tools");
    assert!(status.success(), "building host-dev tools failed");
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join("target"))
        .join("host-dev")
}

fn sdk_root() -> PathBuf {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val);
            if p.is_dir() {
                return p;
            }
        }
    }
    PathBuf::from(std::env::var_os("HOME").expect("HOME")).join("Library/Android/sdk")
}

fn adb_bin() -> PathBuf {
    let bin = sdk_root().join("platform-tools/adb");
    if bin.is_file() {
        bin
    } else {
        PathBuf::from("adb")
    }
}

pub(super) fn adb(serial: &str, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(adb_bin())
        .arg("-s")
        .arg(serial)
        .args(args)
        .output()
        .expect("invoke adb");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn pick_free_emulator_port() -> u16 {
    let out = Command::new(adb_bin())
        .arg("devices")
        .output()
        .expect("adb devices");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut port = 5572u16;
    while port <= 5598 {
        if !text.contains(&format!("emulator-{port}")) {
            return port;
        }
        port += 2;
    }
    panic!("no free Android emulator port in 5572..=5598:\n{text}");
}

pub(super) struct OwnedEmulator {
    name: String,
    pub(super) serial: String,
    avd_ini: PathBuf,
    avd_dir: PathBuf,
    child: Option<Child>,
}

impl OwnedEmulator {
    pub(super) fn boot_fresh() -> Self {
        let sdk = sdk_root();
        let emu_bin = sdk.join("emulator/emulator");
        assert!(emu_bin.is_file(), "missing {}", emu_bin.display());
        let (target, tag, display, play_store) = if sdk
            .join("system-images/android-36.1/google_apis_playstore/arm64-v8a")
            .is_dir()
        {
            ("android-36.1", "google_apis_playstore", "Google Play", true)
        } else {
            ("android-36", "google_apis", "Google APIs", false)
        };
        let sys_rel = format!("system-images/{target}/{tag}/arm64-v8a/");
        assert!(
            sdk.join(&sys_rel).is_dir(),
            "install the Android 36.1 Google Play arm64 image or the Android 36 Google APIs arm64 image at {}",
            sdk.join(&sys_rel).display()
        );

        let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
        let avd_root = home.join(".android/avd");
        fs::create_dir_all(&avd_root).unwrap();
        let name = format!("exact_kt_{}", std::process::id());
        let avd_ini = avd_root.join(format!("{name}.ini"));
        let avd_dir = avd_root.join(format!("{name}.avd"));
        fs::create_dir_all(&avd_dir).unwrap();

        fs::write(
            &avd_ini,
            format!(
                "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{name}.avd\ntarget={target}\n",
                avd_dir.display()
            ),
        )
        .unwrap();
        fs::write(
            avd_dir.join("config.ini"),
            format!(
                "AvdId={name}\n\
                 PlayStore.enabled={play_store}\n\
                 abi.type=arm64-v8a\n\
                 avd.ini.displayname={name}\n\
                 avd.ini.encoding=UTF-8\n\
                 disk.dataPartition.size=2G\n\
                 fastboot.forceColdBoot=yes\n\
                 fastboot.forceFastBoot=no\n\
                 hw.accelerometer=yes\n\
                 hw.arc=false\n\
                 hw.audioInput=no\n\
                 hw.battery=yes\n\
                 hw.camera.back=emulated\n\
                 hw.camera.front=emulated\n\
                 hw.cpu.arch=arm64\n\
                 hw.cpu.ncore=2\n\
                 hw.dPad=no\n\
                 hw.device.manufacturer=Generic\n\
                 hw.device.name=medium_phone\n\
                 hw.gps=yes\n\
                 hw.gpu.enabled=yes\n\
                 hw.gpu.mode=swiftshader_indirect\n\
                 hw.initialOrientation=portrait\n\
                 hw.keyboard=yes\n\
                 hw.lcd.density=420\n\
                 hw.lcd.height=2400\n\
                 hw.lcd.width=1080\n\
                 hw.mainKeys=no\n\
                 hw.ramSize=2048\n\
                 hw.sdCard=yes\n\
                 hw.trackBall=no\n\
                 image.sysdir.1={sys_rel}\n\
                 sdcard.size=256M\n\
                 showDeviceFrame=no\n\
                 tag.display={display}\n\
                 tag.id={tag}\n\
                 target={target}\n\
                 vm.heapSize=336\n"
            ),
        )
        .unwrap();

        let port = pick_free_emulator_port();
        let serial = format!("emulator-{port}");
        let child = Command::new(&emu_bin)
            .args([
                "-avd",
                &name,
                "-port",
                &port.to_string(),
                "-no-window",
                "-no-audio",
                "-no-boot-anim",
                "-no-snapshot",
                "-no-snapshot-save",
                "-gpu",
                "swiftshader_indirect",
            ])
            .env("ANDROID_HOME", &sdk)
            .env("ANDROID_SDK_ROOT", &sdk)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn Android emulator");
        eprintln!(
            "booting fresh Android emulator {name} ({serial}, pid={})",
            child.id()
        );

        let mut owned = Self {
            name,
            serial,
            avd_ini,
            avd_dir,
            child: Some(child),
        };
        owned.wait_boot(Duration::from_secs(240));
        owned
    }

    fn wait_boot(&mut self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(child) = self.child.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    panic!("emulator {} exited prematurely with {status}", self.name);
                }
            }
            let (ok, out, _) = adb(&self.serial, &["shell", "getprop", "sys.boot_completed"]);
            if ok && out.trim() == "1" {
                let (pm_ok, pm_out, _) = adb(&self.serial, &["shell", "pm", "path", "android"]);
                if pm_ok && pm_out.contains("package:") {
                    let _ = adb(
                        &self.serial,
                        &["shell", "input", "keyevent", "KEYCODE_WAKEUP"],
                    );
                    let _ = adb(&self.serial, &["shell", "wm", "dismiss-keyguard"]);
                    return;
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
        panic!("timed out waiting for {} ({})", self.name, self.serial);
    }
}

impl Drop for OwnedEmulator {
    fn drop(&mut self) {
        let _ = adb(&self.serial, &["emu", "kill"]);
        if let Some(mut child) = self.child.take() {
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline {
                if child.try_wait().ok().flatten().is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_file(&self.avd_ini);
        let _ = fs::remove_dir_all(&self.avd_dir);
        eprintln!("deleted temporary Android emulator {}", self.name);
    }
}

pub(super) fn find_cached_gradle_bin() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let dists = home.join(".gradle/wrapper/dists");
    let entries = fs::read_dir(&dists).ok()?;
    for e in entries.flatten() {
        for hash in fs::read_dir(e.path()).into_iter().flatten().flatten() {
            for inner in fs::read_dir(hash.path()).into_iter().flatten().flatten() {
                let bin = inner.path().join("bin");
                if bin.join("gradle").is_file() {
                    return Some(bin);
                }
            }
        }
    }
    None
}
