//! Real JVM verification of `LibraryServices.kt` and `LibraryBackgroundService.kt`:
//! compiles both production Kotlin files against Android 36 + a C JNI probe and executes
//! `LibraryServicesTest` verifying `BgCancelHandle` concurrency, `lifePusher` lock safety,
//! `AndroidPromptController` scoped cancellation, SAF picker cancellation, Activity recreation
//! on rotation, and asset path validation (`LLP 1279 step 5`, `P12`).
use super::*;

#[test]
#[ignore = "compiles LibraryServices.kt and LibraryBackgroundService.kt with kotlinc and runs LibraryServicesTest on the JVM"]
fn library_services_kotlin_teardown_cancellation_and_rotation() {
    let jdk = tools::Jdk::resolve(&["java", "javac"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let android_jar = tools::android_jar(36, true);
    let root = repo_root().join("android/hybrid");
    let host = root.join("app/src/main/java/exact/android");
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let stage = TempDir(std::env::temp_dir().join(format!(
        "exact-library-services-{}-{nanos}",
        std::process::id()
    )));
    fs::create_dir_all(&stage.0).unwrap();

    // Minimal JVM Android stubs placed ahead of `android.jar` so `Handler`, `Looper`,
    // `CancellationSignal`, `Context`, `Activity`, `Intent`, `Uri`, and `ContentResolver`
    // run cleanly on the desktop JVM without Robolectric.
    let stub_src = stage.0.join("stubs");
    let stub_classes = stage.0.join("stub-classes");
    fs::create_dir_all(&stub_classes).unwrap();
    let write_stub = |rel: &str, body: &str| {
        let p = stub_src.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        p
    };
    let java_stubs = vec![
        write_stub(
            "android/os/Looper.java",
            "package android.os;\npublic final class Looper { public static Looper getMainLooper() { return new Looper(); } }\n",
        ),
        write_stub(
            "android/os/Handler.java",
            r#"package android.os;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
public class Handler {
    private static final LinkedBlockingQueue<Runnable> posted = new LinkedBlockingQueue<>();
    public Handler(Looper l) {}
    public final boolean post(Runnable r) { return posted.add(r); }
    public static void runNext() throws InterruptedException {
        Runnable r = posted.poll(5, TimeUnit.SECONDS);
        if (r == null) throw new AssertionError("no posted main-thread task");
        r.run();
    }
    public static void waitPosted(int count) throws InterruptedException {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5);
        while (posted.size() < count) {
            if (System.nanoTime() > deadline) throw new AssertionError("expected " + count + " posted tasks, saw " + posted.size());
            Thread.sleep(2);
        }
    }
    public static void clearPosted() { posted.clear(); }
}
"#,
        ),
        write_stub(
            "android/os/CancellationSignal.java",
            r#"package android.os;
public final class CancellationSignal {
    private volatile boolean canceled = false;
    public boolean isCanceled() { return canceled; }
    public void cancel() { canceled = true; }
}
"#,
        ),
        write_stub(
            "android/net/Uri.java",
            r#"package android.net;
public class Uri {
    private final String value;
    private Uri(String v) { this.value = v; }
    public static Uri parse(String s) { return new Uri(s); }
    public String getLastPathSegment() {
        int i = value.lastIndexOf('/');
        return i >= 0 ? value.substring(i + 1) : value;
    }
    @Override public String toString() { return value; }
}
"#,
        ),
        write_stub(
            "android/content/ClipData.java",
            r#"package android.content;
import android.net.Uri;
public class ClipData {
    public static class Item { public Uri getUri() { return null; } }
    public int getItemCount() { return 0; }
    public Item getItemAt(int i) { return null; }
}
"#,
        ),
        write_stub(
            "android/content/Intent.java",
            r#"package android.content;
import android.net.Uri;
public class Intent {
    public static final String ACTION_OPEN_DOCUMENT = "android.intent.action.OPEN_DOCUMENT";
    public static final String ACTION_OPEN_DOCUMENT_TREE = "android.intent.action.OPEN_DOCUMENT_TREE";
    public static final String CATEGORY_OPENABLE = "android.intent.category.OPENABLE";
    public static final String EXTRA_MIME_TYPES = "android.intent.extra.MIME_TYPES";
    public static final String EXTRA_ALLOW_MULTIPLE = "android.intent.extra.ALLOW_MULTIPLE";
    public static final int FLAG_GRANT_READ_URI_PERMISSION = 1;
    public static final int FLAG_GRANT_WRITE_URI_PERMISSION = 2;
    public static final int FLAG_GRANT_PERSISTABLE_URI_PERMISSION = 64;
    private Uri data;
    private String type;
    public Intent() {}
    public Intent(String action) {}
    public Intent addFlags(int flags) { return this; }
    public Intent addCategory(String c) { return this; }
    public Intent putExtra(String k, String[] v) { return this; }
    public Intent putExtra(String k, boolean v) { return this; }
    public Uri getData() { return data; }
    public void setData(Uri u) { this.data = u; }
    public String getType() { return type; }
    public void setType(String t) { this.type = t; }
    public ClipData getClipData() { return null; }
}
"#,
        ),
        write_stub(
            "android/content/ContentResolver.java",
            r#"package android.content;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import java.io.FileNotFoundException;
public abstract class ContentResolver {
    public void takePersistableUriPermission(Uri uri, int modeFlags) {}
    public Cursor query(Uri uri, String[] proj, String sel, String[] args, String sort) { return null; }
    public ParcelFileDescriptor openFileDescriptor(Uri uri, String mode) throws FileNotFoundException { return null; }
}
"#,
        ),
        write_stub(
            "android/content/Context.java",
            r#"package android.content;
import android.content.res.AssetManager;
import java.io.File;
import java.util.concurrent.Executor;
public abstract class Context {
    public static final int MODE_PRIVATE = 0;
    public static final String JOB_SCHEDULER_SERVICE = "jobscheduler";
    public abstract Context getApplicationContext();
    public abstract File getFilesDir();
    public abstract File getCacheDir();
    public abstract File getNoBackupFilesDir();
    public abstract ContentResolver getContentResolver();
    public AssetManager getAssets() { return null; }
    public Executor getMainExecutor() { return Runnable::run; }
    public SharedPreferences getSharedPreferences(String name, int mode) { return null; }
    public Object getSystemService(String name) { return null; }
}
"#,
        ),
        write_stub(
            "android/app/Activity.java",
            r#"package android.app;
import android.content.Context;
import android.content.Intent;
public abstract class Activity extends Context {
    public static final int RESULT_OK = -1;
    public boolean isFinishing() { return false; }
    public boolean isDestroyed() { return false; }
    public void startActivityForResult(Intent intent, int requestCode) {}
}
"#,
        ),
    ];
    run_checked(
        jdk.command("javac")
            .args(["--release", "17", "-cp"])
            .arg(&android_jar)
            .arg("-d")
            .arg(&stub_classes)
            .args(&java_stubs),
        "javac LibraryServices JVM stubs",
    );

    // Compile the C JNI probe verifying exact-once frees and zero UAFs across JNI calls.
    let java_home = jdk
        .command("java")
        .get_envs()
        .find_map(|(k, v)| (k == "JAVA_HOME").then_some(v)?.map(PathBuf::from))
        .or_else(|| std::env::var_os("EXACT_JAVA_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("JAVA_HOME").map(PathBuf::from))
        .expect("JAVA_HOME");
    let mut jni_inc = java_home.join("include");
    let jni_os_inc = jni_inc.join(if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    });
    if !jni_inc.join("jni.h").is_file() {
        let newest = |dir: PathBuf| {
            fs::read_dir(&dir)
                .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                .map(|entry| entry.unwrap().path())
                .max()
                .unwrap()
        };
        let ndk = newest(android_jar.ancestors().nth(3).unwrap().join("ndk"));
        let host = newest(ndk.join("toolchains/llvm/prebuilt"));
        jni_inc = stage.0.join("include");
        fs::create_dir(&jni_inc).unwrap();
        fs::copy(
            host.join("sysroot/usr/include/jni.h"),
            jni_inc.join("jni.h"),
        )
        .unwrap();
    }
    let probe_c = stage.0.join("probe.c");
    fs::write(
        &probe_c,
        r#"
#include <jni.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>

typedef struct { atomic_int state; } Handle;
static atomic_int life_freed = 0;
static atomic_int life_uaf = 0;
static atomic_int bg_uaf = 0;
static atomic_int bg_double_free = 0;
static atomic_int bg_live = 0;

JNIEXPORT jlong JNICALL Java_exact_android_ProbeNative_lifeNew(JNIEnv *e, jclass c) {
    (void)e; (void)c;
    Handle *h = calloc(1, sizeof(Handle));
    atomic_store(&h->state, 1);
    return (jlong)(uintptr_t)h;
}
JNIEXPORT jint JNICALL Java_exact_android_ProbeNative_lifeFreeCount(JNIEnv *e, jclass c) {
    (void)e; (void)c; return atomic_load(&life_freed);
}
JNIEXPORT jint JNICALL Java_exact_android_ProbeNative_lifeUafCount(JNIEnv *e, jclass c) {
    (void)e; (void)c; return atomic_load(&life_uaf);
}
JNIEXPORT jint JNICALL Java_exact_android_ProbeNative_bgUafCount(JNIEnv *e, jclass c) {
    (void)e; (void)c; return atomic_load(&bg_uaf);
}
JNIEXPORT jint JNICALL Java_exact_android_ProbeNative_bgDoubleFreeCount(JNIEnv *e, jclass c) {
    (void)e; (void)c; return atomic_load(&bg_double_free);
}
JNIEXPORT jint JNICALL Java_exact_android_ProbeNative_bgLiveCount(JNIEnv *e, jclass c) {
    (void)e; (void)c; return atomic_load(&bg_live);
}

JNIEXPORT void JNICALL Java_exact_android_LibraryServicesNative_pushLife(
    JNIEnv *e, jclass c, jlong ptr, jint kind, jlong task_id
) {
    (void)e; (void)c; (void)kind; (void)task_id;
    Handle *h = (Handle *)(uintptr_t)ptr;
    if (!h) return;
    if (atomic_load(&h->state) != 1) atomic_fetch_add(&life_uaf, 1);
}
JNIEXPORT void JNICALL Java_exact_android_LibraryServicesNative_freeLife(
    JNIEnv *e, jclass c, jlong ptr
) {
    (void)e; (void)c;
    Handle *h = (Handle *)(uintptr_t)ptr;
    if (!h) return;
    if (atomic_exchange(&h->state, 2) != 1) atomic_fetch_add(&life_uaf, 1);
    atomic_fetch_add(&life_freed, 1);
}
JNIEXPORT jlong JNICALL Java_exact_android_LibraryServicesNative_bgCancelNew(JNIEnv *e, jclass c) {
    (void)e; (void)c;
    Handle *h = calloc(1, sizeof(Handle));
    atomic_store(&h->state, 1);
    atomic_fetch_add(&bg_live, 1);
    return (jlong)(uintptr_t)h;
}
JNIEXPORT void JNICALL Java_exact_android_LibraryServicesNative_bgCancelTrigger(
    JNIEnv *e, jclass c, jlong ptr
) {
    (void)e; (void)c;
    Handle *h = (Handle *)(uintptr_t)ptr;
    if (!h) return;
    if (atomic_load(&h->state) != 1) atomic_fetch_add(&bg_uaf, 1);
}
JNIEXPORT void JNICALL Java_exact_android_LibraryServicesNative_bgCancelFree(
    JNIEnv *e, jclass c, jlong ptr
) {
    (void)e; (void)c;
    Handle *h = (Handle *)(uintptr_t)ptr;
    if (!h) return;
    if (atomic_exchange(&h->state, 2) != 1) atomic_fetch_add(&bg_double_free, 1);
    atomic_fetch_sub(&bg_live, 1);
}
"#,
    )
    .unwrap();
    let probe_lib = stage.0.join(if cfg!(target_os = "macos") {
        "libservices_probe.dylib"
    } else {
        "libservices_probe.so"
    });
    let mut cc = Command::new("clang");
    if cfg!(target_os = "macos") {
        cc.arg("-dynamiclib");
    } else {
        cc.args(["-shared", "-fPIC"]);
    }
    run_checked(
        cc.arg("-I")
            .arg(&jni_inc)
            .arg("-I")
            .arg(&jni_os_inc)
            .arg(&probe_c)
            .arg("-o")
            .arg(&probe_lib),
        "clang libservices_probe",
    );

    // Compile production LibraryServices.kt + LibraryBackgroundService.kt + test harness.
    let native_stub = stage.0.join("NativeStub.kt");
    fs::write(
        &native_stub,
        "package exact.android\ninternal object Native { fun ensureLoaded() {} }\n",
    )
    .unwrap();
    let jar = stage.0.join("library-services.jar");
    run_checked(
        kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(std::env::join_paths([&stub_classes, &stdlib, &android_jar]).unwrap())
            .arg(&native_stub)
            .arg(host.join("appcode/LibraryServices.kt"))
            .arg(host.join("appcode/LibraryBackgroundService.kt"))
            .arg(root.join("tests/jvm/LibraryServicesTest.kt"))
            .arg("-d")
            .arg(&jar),
        "kotlinc LibraryServices",
    );

    let data_dir = stage.0.join("data");
    let stdout = run_checked(
        jdk.command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&stub_classes, &jar, &stdlib, &android_jar]).unwrap())
            .arg("exact.android.LibraryServicesTest")
            .arg(&probe_lib)
            .arg(&data_dir),
        "java LibraryServicesTest",
    );
    println!("{stdout}");
    assert!(
        stdout
            .lines()
            .any(|line| line == "LibraryServicesTest passed"),
        "{stdout}"
    );
}
