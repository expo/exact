//! Android ART runtime benchmark for 4,096-row typed Kotlin tables (`Table<Order>`, `Rows<Order>`,
//! `TableBuilder`, `Table.fromList`, and `List<T>` `filter` + `sortedBy`) running inside a real
//! release APK on a freshly created and deleted arm64-v8a Android emulator (`LLP 1279` step 6b).

use std::fs;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

mod kotlin_emulator;
use kotlin_emulator::{adb, find_cached_gradle_bin, repo_root, OwnedEmulator};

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
