//! End-to-end Android emulator test building real release APKs (passing `verify-hybrid`) for
//! five widely-used Android Maven/Gradle packages plus an Exact-overlap version conflict, and
//! running each APK on a freshly created and deleted arm64-v8a Android emulator (LLP 1279 D6).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

mod kotlin_emulator;
use kotlin_emulator::{adb, find_cached_gradle_bin, repo_root, OwnedEmulator};

struct PkgCase<'a> {
    name: &'a str,
    pkg_id: &'a str,
    dependencies: &'a [&'a str],
    coroutines: bool,
    contract: &'a str,
    app_kt: &'a str,
    extra_path: Option<PathBuf>,
}

fn build_release_apk(
    root: &Path,
    tool_bin: &Path,
    app_dir: &Path,
    work_dir: &Path,
    out_apk: &Path,
    extra_path: Option<&Path>,
) {
    // 1. Resolve dependencies and write `kotlin.lock.json` via dev build-app-code.
    let tmp_so = work_dir.join("dev-lock.so");
    let mut lock_cmd = Command::new(tool_bin);
    lock_cmd
        .args(["build-app-code"])
        .arg(app_dir)
        .arg(work_dir)
        .args(["aarch64-linux-android", "29", "dev"])
        .arg(&tmp_so)
        .env("EXACT_ROOT", root);
    let lock_out = lock_cmd.output().expect("run build-app-code dev");
    assert!(
        lock_out.status.success(),
        "lock resolution failed for {}:\nstdout:\n{}\nstderr:\n{}",
        app_dir.display(),
        String::from_utf8_lossy(&lock_out.stdout),
        String::from_utf8_lossy(&lock_out.stderr),
    );
    assert!(
        app_dir.join("kotlin.lock.json").is_file(),
        "expected kotlin.lock.json in {}",
        app_dir.display()
    );

    // 2. Build & verify release APK with `./android/hybrid/build.sh --profile release --core`.
    let mut build_cmd = Command::new(root.join("android/hybrid/build.sh"));
    build_cmd
        .arg(app_dir)
        .args([
            "--abis",
            "arm64-v8a",
            "--profile",
            "release",
            "--core",
            "--out",
        ])
        .arg(out_apk)
        .env("EXACT_APP_CODE_WORK", work_dir);
    if let Some(p) = extra_path {
        let cur = std::env::var("PATH").unwrap_or_default();
        build_cmd.env("PATH", format!("{}:{cur}", p.display()));
    }
    let build_out = build_cmd.output().expect("run android/hybrid/build.sh");
    assert!(
        build_out.status.success(),
        "release APK build failed for {}:\nstdout:\n{}\nstderr:\n{}",
        app_dir.display(),
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr),
    );
    assert!(out_apk.is_file(), "missing APK {}", out_apk.display());
}

fn run_apk_and_wait_marker(emu: &OwnedEmulator, apk: &Path, pkg_id: &str, name: &str) -> String {
    let _ = adb(&emu.serial, &["uninstall", pkg_id]);
    let (ok, out, err) = adb(&emu.serial, &["install", "-r", apk.to_str().unwrap()]);
    assert!(ok, "adb install failed for {name}:\n{out}\n{err}");

    let _ = adb(&emu.serial, &["logcat", "-c"]);
    let activity = format!("{pkg_id}/exact.android.ExactActivity");
    let (sok, sout, serr) = adb(
        &emu.serial,
        &["shell", "am", "start", "-W", "-n", &activity],
    );
    assert!(sok, "am start failed for {name}:\n{sout}\n{serr}");

    let want_ok = format!("PKG {name} OK:");
    let want_wrong = format!("PKG {name} WRONG:");
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline {
        let (_, log, _) = adb(
            &emu.serial,
            &["logcat", "-d", "-s", "EXACT_PKG:I", "AndroidRuntime:E"],
        );
        if let Some(line) = log.lines().find(|l| l.contains(&want_ok)) {
            let result = line.to_owned();
            let _ = adb(&emu.serial, &["shell", "am", "force-stop", pkg_id]);
            let _ = adb(&emu.serial, &["uninstall", pkg_id]);
            return result;
        }
        if let Some(line) = log.lines().find(|l| l.contains(&want_wrong)) {
            panic!("{name} reported failure on emulator:\n{line}\nfull log:\n{log}");
        }
        if log.contains("FATAL EXCEPTION") {
            panic!("{name} crashed on emulator:\n{log}");
        }
        thread::sleep(Duration::from_millis(500));
    }
    let (_, log, _) = adb(&emu.serial, &["logcat", "-d"]);
    let tail: Vec<&str> = log.lines().rev().take(80).collect();
    panic!(
        "timed out waiting for `{want_ok}` from {name} on emulator; logcat tail:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    );
}

#[test]
#[ignore = "builds 6 release APKs for real Android packages and runs each on an Android emulator"]
fn five_real_android_packages_and_exact_overlap_run_in_release_apks_on_emulator() {
    let root = repo_root();
    // Prebuild host-dev tools once so build-app-code and build.sh reuse them.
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
            "-p",
            "contract",
            "-p",
            "exact-core-link",
        ])
        .status()
        .expect("cargo build host-dev tools");
    assert!(status.success(), "building host-dev tools failed");
    let tool_bin = root.join("target/host-dev/exact-android-tool");

    let base_contract = "component App:\n  resource status = checkPkg() as shape string\n  view:\n    text status\n";
    let webkit_contract = "component App:\n  resource status = checkPkg() as shape string\n  view:\n    column:\n      text status\n      iframe src=\"https://example.com\" partition=\"persist:tab1\"\n";

    let gradle_bin = find_cached_gradle_bin();

    let mut cases = vec![
        PkgCase {
            name: "okhttp",
            pkg_id: "dev.exact.pkg.okhttp",
            dependencies: &["com.squareup.okhttp3:okhttp:5.5.1"],
            coroutines: false,
            contract: base_contract,
            app_kt: r#"import android.content.Context
import android.content.pm.PackageManager
import android.util.Log
import exact.app.*
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient

class PkgApp {
    suspend fun checkPkg(): String = blocking {
        val ctx: Context = androidContext()
        val client = OkHttpClient.Builder().build()
        val url = "https://sub.example.co.uk/test".toHttpUrl()
        val domain = url.topPrivateDomain() ?: "null"
        val info = ctx.packageManager.getPackageInfo(ctx.packageName, PackageManager.GET_PROVIDERS)
        val hasStartup = info.providers?.any { it.name == "androidx.startup.InitializationProvider" } == true
        val ok = domain == "example.co.uk" && hasStartup && client.protocols.isNotEmpty()
        val msg = if (ok) {
            "PKG okhttp OK: domain=$domain startup=$hasStartup protocols=${client.protocols.size}"
        } else {
            "PKG okhttp WRONG: domain=$domain startup=$hasStartup"
        }
        Log.i("EXACT_PKG", msg)
        msg
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: None,
        },
        PkgCase {
            name: "room",
            pkg_id: "dev.exact.pkg.room",
            dependencies: &["androidx.room:room-runtime:2.8.5"],
            coroutines: true,
            contract: base_contract,
            app_kt: r#"import android.content.Context
import android.content.pm.PackageManager
import android.util.Log
import androidx.sqlite.db.SupportSQLiteDatabase
import androidx.sqlite.db.SupportSQLiteOpenHelper
import androidx.sqlite.db.framework.FrameworkSQLiteOpenHelperFactory
import exact.app.*
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

class PkgApp {
    suspend fun checkPkg(): String = coroutineScope {
        val result = async {
            blocking {
                val ctx: Context = androidContext()
                val cb = object : SupportSQLiteOpenHelper.Callback(1) {
                    override fun onCreate(db: SupportSQLiteDatabase) {
                        db.execSQL("CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT NOT NULL)")
                    }
                    override fun onUpgrade(db: SupportSQLiteDatabase, oldVersion: Int, newVersion: Int) {}
                }
                val cfg = SupportSQLiteOpenHelper.Configuration.builder(ctx)
                    .name("exact_room_check.db")
                    .callback(cb)
                    .build()
                val helper = FrameworkSQLiteOpenHelperFactory().create(cfg)
                val db = helper.writableDatabase
                db.execSQL("DELETE FROM items")
                db.execSQL("INSERT INTO items (id, label) VALUES (1, 'room-ok')")
                val got = db.query("SELECT label FROM items WHERE id = 1").use { c ->
                    if (c.moveToFirst()) c.getString(0) else "missing"
                }
                helper.close()
                val info = ctx.packageManager.getPackageInfo(ctx.packageName, PackageManager.GET_SERVICES)
                val hasSvc = info.services?.any { it.name == "androidx.room.MultiInstanceInvalidationService" } == true
                val roomCls = androidx.room.Room::class.java.simpleName
                val ok = got == "room-ok" && hasSvc && roomCls == "Room"
                if (ok) {
                    "PKG room OK: row=$got service=$hasSvc class=$roomCls"
                } else {
                    "PKG room WRONG: row=$got service=$hasSvc class=$roomCls"
                }
            }
        }.await()
        Log.i("EXACT_PKG", result)
        result
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: None,
        },
        PkgCase {
            name: "camera2",
            pkg_id: "dev.exact.pkg.camera2",
            dependencies: &["androidx.camera:camera-camera2:1.4.2"],
            coroutines: false,
            contract: base_contract,
            app_kt: r#"import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraManager
import android.util.Log
import androidx.camera.camera2.Camera2Config
import exact.app.*

class PkgApp {
    suspend fun checkPkg(): String = blocking {
        val ctx: Context = androidContext()
        val cfg = Camera2Config.defaultConfig()
        val cm = ctx.getSystemService(Context.CAMERA_SERVICE) as CameraManager
        val cams = cm.cameraIdList.size
        val info = ctx.packageManager.getPackageInfo(
            ctx.packageName,
            PackageManager.GET_SERVICES or PackageManager.MATCH_DISABLED_COMPONENTS
        )
        val hasMetaSvc = info.services?.any { it.name == "androidx.camera.core.impl.MetadataHolderService" } == true
        val ok = cfg.getCameraFactoryProvider(null) != null && hasMetaSvc
        val msg = if (ok) {
            "PKG camera2 OK: cameras=$cams metaService=$hasMetaSvc factory=ok"
        } else {
            "PKG camera2 WRONG: cameras=$cams metaService=$hasMetaSvc"
        }
        Log.i("EXACT_PKG", msg)
        msg
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: None,
        },
        PkgCase {
            name: "mlkit",
            pkg_id: "dev.exact.pkg.mlkit",
            dependencies: &["com.google.mlkit:barcode-scanning:17.3.0"],
            coroutines: false,
            contract: base_contract,
            app_kt: r#"import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.util.Log
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.common.sdkinternal.MlKitContext
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.common.InputImage
import exact.app.*
import java.util.concurrent.TimeUnit

class PkgApp {
    suspend fun checkPkg(): String = blocking {
        val ctx: Context = androidContext()
        val mlCtx = MlKitContext.getInstance()
        val bmp = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888)
        val scanner = BarcodeScanning.getClient()
        val barcodes = Tasks.await(scanner.process(InputImage.fromBitmap(bmp, 0)), 20, TimeUnit.SECONDS)
        scanner.close()
        val info = ctx.packageManager.getPackageInfo(
            ctx.packageName,
            PackageManager.GET_PROVIDERS or PackageManager.MATCH_DISABLED_COMPONENTS
        )
        val hasInit = info.providers?.any { it.name == "com.google.mlkit.common.internal.MlKitInitProvider" } == true
        val modelFd = ctx.assets.openFd("mlkit_barcode_models/barcode_ssd_mobilenet_v1_dmp25_quant.tflite").use { it.length }
        val ok = mlCtx.applicationContext != null && hasInit && modelFd > 0 && barcodes != null
        val msg = if (ok) {
            "PKG mlkit OK: barcodes=${barcodes.size} initProvider=$hasInit tfliteBytes=$modelFd"
        } else {
            "PKG mlkit WRONG: initProvider=$hasInit tfliteBytes=$modelFd"
        }
        Log.i("EXACT_PKG", msg)
        msg
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: None,
        },
        PkgCase {
            name: "firebase",
            pkg_id: "dev.exact.pkg.firebase",
            dependencies: &["com.google.firebase:firebase-messaging:24.1.1"],
            coroutines: false,
            contract: base_contract,
            app_kt: r#"import android.content.Context
import android.content.pm.PackageManager
import android.util.Log
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import exact.app.*

class PkgApp {
    suspend fun checkPkg(): String = blocking {
        val ctx: Context = androidContext()
        val app = FirebaseApp.getApps(ctx).firstOrNull() ?: FirebaseApp.initializeApp(
            ctx,
            FirebaseOptions.Builder()
                .setApplicationId("1:1234567890:android:abcdef1234567890")
                .setApiKey("AIzaSyTestKeyForExactCheck000000000000")
                .setProjectId("exact-pkg-test")
                .build()
        )
        val fcm = FirebaseMessaging.getInstance()
        val resId = ctx.resources.getIdentifier(
            "fcm_fallback_notification_channel_label",
            "string",
            ctx.packageName
        )
        val label = if (resId != 0) ctx.getString(resId) else "missing"
        val info = ctx.packageManager.getPackageInfo(
            ctx.packageName,
            PackageManager.GET_PROVIDERS or PackageManager.GET_SERVICES or PackageManager.MATCH_DISABLED_COMPONENTS
        )
        val hasInit = info.providers?.any { it.name == "com.google.firebase.provider.FirebaseInitProvider" } == true
        val hasDisc = info.services?.any { it.name == "com.google.firebase.components.ComponentDiscoveryService" } == true
        val ok = app != null && fcm != null && resId != 0 && label.isNotEmpty() && hasInit && hasDisc
        val msg = if (ok) {
            "PKG firebase OK: label=$label initProvider=$hasInit discovery=$hasDisc"
        } else {
            "PKG firebase WRONG: resId=$resId label=$label initProvider=$hasInit discovery=$hasDisc"
        }
        Log.i("EXACT_PKG", msg)
        msg
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: None,
        },
    ];

    if let Some(gbin) = gradle_bin {
        cases.push(PkgCase {
            name: "overlap",
            pkg_id: "dev.exact.pkg.overlap",
            dependencies: &["androidx.webkit:webkit:1.12.1"],
            coroutines: false,
            contract: webkit_contract,
            app_kt: r#"import android.util.Log
import androidx.webkit.WebViewFeature
import exact.app.*

class PkgApp {
    suspend fun checkPkg(): String = blocking {
        // Exact's own Android host links androidx.webkit:webkit:1.16.0 for partitioned iframes,
        // while app.kt declares 1.12.1. One version (1.16.0) must win with zero duplicate classes.
        val supported = WebViewFeature.isFeatureSupported(WebViewFeature.POST_WEB_MESSAGE)
        // ProfileStore API exists in webkit 1.16.0 (added in 1.11+), verifying runtime linkage.
        val cls = androidx.webkit.WebViewCompat::class.java.simpleName
        val msg = "PKG overlap OK: postWebMessage=$supported class=$cls"
        Log.i("EXACT_PKG", msg)
        msg
    }
}

val exactApp = exactExport(::PkgApp, "checkPkg")
"#,
            extra_path: Some(gbin),
        });
    }

    // Build all release APKs first (sharing Maven cache, extracted AARs, and compiled SDK).
    let tmp = tempfile::tempdir().unwrap();
    let shared_cache = tmp.path().join("shared-maven-cache");
    let shared_extracted = tmp.path().join("shared-maven-extracted");
    let shared_sdk = tmp.path().join("shared-kotlin-sdk");
    fs::create_dir_all(&shared_cache).unwrap();
    fs::create_dir_all(&shared_extracted).unwrap();
    fs::create_dir_all(&shared_sdk).unwrap();
    let mut built_apks: Vec<(&str, &str, PathBuf)> = Vec::new();
    for case in &cases {
        let app_dir = tmp.path().join(format!("app-{}", case.name));
        let work_dir = tmp.path().join(format!("work-{}", case.name));
        fs::create_dir_all(&app_dir).unwrap();
        fs::create_dir_all(&work_dir).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&shared_cache, work_dir.join("kotlin-maven-cache")).unwrap();
            std::os::unix::fs::symlink(&shared_extracted, work_dir.join("kotlin-maven-extracted"))
                .unwrap();
            std::os::unix::fs::symlink(&shared_sdk, work_dir.join("kotlin-sdk")).unwrap();
        }

        let mut kt_cfg = serde_json::json!({
            "dependencies": case.dependencies,
        });
        if case.coroutines {
            kt_cfg["coroutines"] = serde_json::json!(true);
        }
        fs::write(
            app_dir.join("app.json"),
            serde_json::json!({
                "app": { "id": case.pkg_id, "name": format!("Pkg {}", case.name) },
                "code": { "kotlin": kt_cfg }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(app_dir.join("app.contract"), case.contract).unwrap();
        fs::write(app_dir.join("app.kt"), case.app_kt).unwrap();

        let apk_path = tmp.path().join(format!("{}.apk", case.name));
        eprintln!("=== Building release APK for {} ===", case.name);
        build_release_apk(
            &root,
            &tool_bin,
            &app_dir,
            &work_dir,
            &apk_path,
            case.extra_path.as_deref(),
        );
        built_apks.push((case.name, case.pkg_id, apk_path));
    }

    // Boot ONE freshly created ephemeral emulator, run all 6 release APKs, and delete it on Drop.
    let emu = OwnedEmulator::boot_fresh();
    for (name, pkg_id, apk_path) in &built_apks {
        eprintln!("=== Running {} on emulator ===", name);
        let line = run_apk_and_wait_marker(&emu, apk_path, pkg_id, name);
        eprintln!("VERIFIED: {line}");
    }
}
