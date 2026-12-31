//! Android ART runtime benchmark for 4,096-row typed Kotlin tables (`Table<Order>`, `Rows<Order>`,
//! `TableBuilder`, `Table.fromList`, and `List<T>` `filter` + `sortedBy`) running inside a real
//! release APK on a freshly created and deleted arm64-v8a Android emulator (`LLP 1279` step 6b).

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonical repo root")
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

fn adb(serial: &str, args: &[&str]) -> (bool, String, String) {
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

struct OwnedEmulator {
    name: String,
    serial: String,
    avd_ini: PathBuf,
    avd_dir: PathBuf,
    child: Option<Child>,
}

impl OwnedEmulator {
    fn boot_fresh() -> Self {
        let sdk = sdk_root();
        let emu_bin = sdk.join("emulator/emulator");
        assert!(emu_bin.is_file(), "missing {}", emu_bin.display());
        let sys_rel = "system-images/android-36.1/google_apis_playstore/arm64-v8a/";
        assert!(
            sdk.join(sys_rel).is_dir(),
            "missing {}",
            sdk.join(sys_rel).display()
        );

        let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
        let avd_root = home.join(".android/avd");
        fs::create_dir_all(&avd_root).unwrap();
        let name = format!("exact_kt_bench_{}", std::process::id());
        let avd_ini = avd_root.join(format!("{name}.ini"));
        let avd_dir = avd_root.join(format!("{name}.avd"));
        fs::create_dir_all(&avd_dir).unwrap();

        fs::write(
            &avd_ini,
            format!(
                "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{name}.avd\ntarget=android-36.1\n",
                avd_dir.display()
            ),
        )
        .unwrap();
        fs::write(
            avd_dir.join("config.ini"),
            format!(
                "AvdId={name}\n\
                 PlayStore.enabled=true\n\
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
                 tag.display=Google Play\n\
                 tag.id=google_apis_playstore\n\
                 target=android-36.1\n\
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
    }
}

fn find_cached_gradle_bin() -> Option<PathBuf> {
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

const BENCH_CONTRACT: &str = r#"type Order = {
  price: number,
  quantity: number,
  active: bool,
  name: string,
}

component App:
  resource orders = makeOrders(4096) as shape Order[] else empty()
  resource report = runBench(orders) as shape string else empty()
  view:
    text `${report}`
"#;

const BENCH_APP_KT: &str = r#"import android.os.Build
import android.util.Log
import exact.app.*
import exact.types.*

class ArtBenchApp {
    fun makeOrders(n: Double): Table<Order> = buildViaBuilder(n.toInt())

    fun runBench(orders: Table<Order>): String {
        if (orders.size != 4096) return "waiting"
        require(orders is List<Order> && orders is RandomAccess) { "Table must be RandomAccess List" }
        val rows = orders.rows()
        require(rows is List<Order> && rows is RandomAccess) { "Rows must be RandomAccess List" }

        var sum = 0.0
        for (row in orders) {
            if (row.active) sum += row.price * row.quantity
        }
        val kept = orders.filter { it.active && it.price > 50.0 }.sortedBy { it.name }.size
        if (sum.toLong() != 913039L || kept != 1288) {
            val bad = "ART_BENCH WRONG: sum=${sum.toLong()} kept=$kept"
            Log.i("EXACT_ART_BENCH", bad)
            return bad
        }

        val warmup = 80
        val samples = 150
        val t = DoubleArray(samples)

        // 1. Direct-buffer Rows<Order> read (4,096 rows, zero hold check)
        var sink = 0.0
        for (w in 0 until warmup) sink += sumRows(rows)
        for (s in 0 until samples) {
            val t0 = System.nanoTime()
            for (k in 0 until 10) sink += sumRows(rows)
            t[s] = (System.nanoTime() - t0) / 10000.0
        }
        t.sort()
        val rowsP50 = t[samples / 2]
        val rowsP95 = t[samples * 95 / 100]

        // 2. Direct-buffer Table<Order> read (4,096 rows, with autoHold check)
        for (w in 0 until warmup) sink += sumTable(orders)
        for (s in 0 until samples) {
            val t0 = System.nanoTime()
            for (k in 0 until 10) sink += sumTable(orders)
            t[s] = (System.nanoTime() - t0) / 10000.0
        }
        t.sort()
        val tblP50 = t[samples / 2]
        val tblP95 = t[samples * 95 / 100]

        // 3. Build 4,096 rows via TableBuilder
        var builtLen = 0
        for (w in 0 until warmup / 2) builtLen = buildViaBuilder(4096).byteLength
        for (s in 0 until samples) {
            val t0 = System.nanoTime()
            builtLen = buildViaBuilder(4096).byteLength
            t[s] = (System.nanoTime() - t0) / 1000.0
        }
        t.sort()
        val bldP50 = t[samples / 2]
        val bldP95 = t[samples * 95 / 100]

        // 4. Build 4,096 rows via Table.fromList
        for (w in 0 until warmup / 2) builtLen = buildViaList(4096).byteLength
        for (s in 0 until samples) {
            val t0 = System.nanoTime()
            builtLen = buildViaList(4096).byteLength
            t[s] = (System.nanoTime() - t0) / 1000.0
        }
        t.sort()
        val listP50 = t[samples / 2]
        val listP95 = t[samples * 95 / 100]

        // 5. Idiomatic List<Order> filter + sortedBy on direct-buffer Table<Order>
        var fsCount = 0
        for (w in 0 until warmup / 2) fsCount = filterSort(orders)
        for (s in 0 until samples) {
            val t0 = System.nanoTime()
            fsCount = filterSort(orders)
            t[s] = (System.nanoTime() - t0) / 1000.0
        }
        t.sort()
        val fsP50 = t[samples / 2]
        val fsP95 = t[samples * 95 / 100]

        val line = "ART_BENCH OK (api=${Build.VERSION.SDK_INT} abi=${Build.SUPPORTED_ABIS.firstOrNull()} slab=${builtLen}B sum=${sum.toLong()} kept=$fsCount sink=${sink.toLong()}): " +
            "rows_read=${fmt(rowsP50)}/${fmt(rowsP95)}us | table_read=${fmt(tblP50)}/${fmt(tblP95)}us | " +
            "build_builder=${fmt(bldP50)}/${fmt(bldP95)}us | build_list=${fmt(listP50)}/${fmt(listP95)}us | " +
            "filter_sort=${fmt(fsP50)}/${fmt(fsP95)}us"
        Log.i("EXACT_ART_BENCH", line)
        return line
    }
}

private fun fmt(v: Double): String = "%.2f".format(java.util.Locale.US, v)

private fun sumRows(orders: Rows<Order>): Double {
    var total = 0.0
    for (row in orders) {
        if (row.active) total += row.price * row.quantity
    }
    return total
}

private fun sumTable(orders: Table<Order>): Double {
    var total = 0.0
    for (row in orders) {
        if (row.active) total += row.price * row.quantity
    }
    return total
}

private fun filterSort(orders: Table<Order>): Int =
    orders.filter { it.active && it.price > 50.0 }.sortedBy { it.name }.size

private fun buildViaBuilder(count: Int): Table<Order> {
    val b = TableBuilder(Order, count)
    for (i in 0 until count) {
        b.push(
            Order(
                price = (i % 97).toDouble(),
                quantity = (1 + (i % 13)).toDouble(),
                active = i % 3 != 0,
                name = "order-$i",
            )
        )
    }
    return b.finish()
}

private fun buildViaList(count: Int): Table<Order> {
    val rows = ArrayList<Order>(count)
    for (i in 0 until count) {
        rows.add(
            Order(
                price = (i % 97).toDouble(),
                quantity = (1 + (i % 13)).toDouble(),
                active = i % 3 != 0,
                name = "order-$i",
            )
        )
    }
    return Table.fromList(Order, rows)
}

val exactApp = exactExport(::ArtBenchApp, "makeOrders", "runBench")
"#;

#[test]
#[ignore = "benchmarks 4,096-row Kotlin typed tables inside a release APK on an Android ART emulator"]
fn kotlin_4096_row_table_bench_on_android_art_emulator() {
    let uptime = Command::new("uptime")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    eprintln!("UPTIME: {uptime}");

    let root = repo_root();
    let status = Command::new("cargo")
        .args([
            "build",
            "--offline",
            "--manifest-path",
            root.join("Cargo.toml").to_str().unwrap(),
            "--profile",
            "host-dev",
            "--bins",
            "-p",
            "exact-android-tool",
        ])
        .status()
        .expect("build exact-android-tool");
    assert!(status.success(), "building exact-android-tool failed");

    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("art-bench-app");
    let work_dir = dir.path().join("work");
    let apk = dir.path().join("art-bench.apk");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&work_dir).unwrap();

    let pkg_id = "dev.exact.artbench";
    fs::write(
        app_dir.join("app.json"),
        format!(r#"{{"app":{{"id":"{pkg_id}","name":"ArtBench"}}}}"#),
    )
    .unwrap();
    fs::write(app_dir.join("app.contract"), BENCH_CONTRACT).unwrap();
    fs::write(app_dir.join("app.kt"), BENCH_APP_KT).unwrap();

    let extra_gradle = find_cached_gradle_bin();
    let mut build_cmd = Command::new(root.join("android/hybrid/build.sh"));
    build_cmd
        .arg(&app_dir)
        .args([
            "--abis",
            "arm64-v8a",
            "--profile",
            "release",
            "--core",
            "--out",
        ])
        .arg(&apk)
        .env("EXACT_APP_CODE_WORK", &work_dir);
    if let Some(p) = extra_gradle.as_deref() {
        let cur = std::env::var("PATH").unwrap_or_default();
        build_cmd.env("PATH", format!("{}:{cur}", p.display()));
    }
    let build_out = build_cmd.output().expect("run android/hybrid/build.sh");
    assert!(
        build_out.status.success(),
        "release APK build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr),
    );

    let emu = OwnedEmulator::boot_fresh();
    let _ = adb(&emu.serial, &["uninstall", pkg_id]);
    let (ok, out, err) = adb(&emu.serial, &["install", "-r", apk.to_str().unwrap()]);
    assert!(ok, "adb install failed:\n{out}\n{err}");
    let _ = adb(&emu.serial, &["logcat", "-c"]);
    let activity = format!("{pkg_id}/exact.android.ExactActivity");
    let (sok, sout, serr) = adb(
        &emu.serial,
        &["shell", "am", "start", "-W", "-n", &activity],
    );
    assert!(sok, "am start failed:\n{sout}\n{serr}");

    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        let (_, log, _) = adb(
            &emu.serial,
            &[
                "logcat",
                "-d",
                "-s",
                "EXACT_ART_BENCH:I",
                "AndroidRuntime:E",
            ],
        );
        if let Some(line) = log.lines().find(|l| l.contains("ART_BENCH OK")) {
            println!("{line}");
            let _ = adb(&emu.serial, &["shell", "am", "force-stop", pkg_id]);
            let _ = adb(&emu.serial, &["uninstall", pkg_id]);
            return;
        }
        if let Some(line) = log.lines().find(|l| l.contains("ART_BENCH WRONG")) {
            panic!("Android ART bench failed:\n{line}\n{log}");
        }
        if log.contains("FATAL EXCEPTION") {
            panic!("Android ART bench crashed:\n{log}");
        }
        thread::sleep(Duration::from_millis(500));
    }
    let (_, log, _) = adb(&emu.serial, &["logcat", "-d"]);
    let tail: Vec<&str> = log.lines().rev().take(80).collect();
    panic!(
        "timed out waiting for ART_BENCH OK; logcat tail:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    );
}
