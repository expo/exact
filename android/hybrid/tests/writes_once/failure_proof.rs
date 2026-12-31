use super::{adb, run, tools};
use std::{fs, path::Path};

// Each entry names the assertion that must fail, the source mutation, and its device-only scope.
const FAULTS: &[(usize, &str, &str, &str, bool)] = &[
    (
        1,
        "network code 3",
        "-> HTTP_FAIL_NETWORK to HTTP_FAIL_CATEGORY_NETWORK",
        "-> HTTP_FAIL_UNSENT to HTTP_FAIL_CATEGORY_NETWORK",
        false,
    ),
    (
        1,
        "network code 1",
        "if (unsentAllowed) HTTP_FAIL_UNSENT",
        "if (false) HTTP_FAIL_UNSENT",
        false,
    ),
    (
        1,
        "earlier attempt code 1",
        "if (unsentAllowed) HTTP_FAIL_UNSENT",
        "if (true) HTTP_FAIL_UNSENT",
        false,
    ),
    (
        0,
        "fallback after sending ConnectException",
        "else -> HTTP_FAIL_NETWORK\n",
        "else -> HTTP_FAIL_UNSENT\n",
        false,
    ),
    (
        0,
        "closed port",
        "var unsentAllowed = writes",
        "var unsentAllowed = false",
        false,
    ),
    (
        0,
        "fallback SSLException",
        "is SSLException -> HTTP_FAIL_CATEGORY_TLS",
        "is SSLException -> return HTTP_FAIL_CATEGORY_TLS",
        false,
    ),
    (
        0,
        "redirect",
        "if (code in 300..399 && code != 304)",
        "if (false)",
        false,
    ),
    (
        1,
        "closed port",
        "upload?.asked == false",
        "false",
        true,
    ),
    (
        1,
        "kept lost reply",
        "upload?.asked == false",
        "true",
        true,
    ),
    (
        1,
        "body request",
        "asked = true\n        val count",
        "val count",
        false,
    ),
    (
        0,
        "fallback NoRouteToHostException",
        "t is java.net.NoRouteToHostException) -> HTTP_FAIL_UNSENT",
        "false) -> HTTP_FAIL_UNSENT",
        false,
    ),
    (
        8,
        "one-shot write rewind",
        "if (writes) {\n            uploadDataSink.onRewindError(IOException(\"write request cannot be retried\"))\n        } else {\n            offset = 0",
        "if (false) {\n            uploadDataSink.onRewindError(IOException(\"write request cannot be retried\"))\n        } else {\n            offset = 0",
        false,
    ),
    (
        8,
        "one-shot empty length",
        "override fun getLength(): Long = if (chunkedEmpty) -1L else bytes.size.toLong()",
        "override fun getLength(): Long = bytes.size.toLong()",
        false,
    ),
    (
        7,
        "empty upload",
        "writes && bodyKind == LIB_HTTP_BODY_STREAM && bodyLength == 0L",
        "false",
        false,
    ),
    (
        7,
        "empty upload",
        "writes && toSend == 0L",
        "false",
        false,
    ),
    (
        8,
        "empty upload",
        "writes && ((bodyKind == LIB_HTTP_BODY_STREAM && bodyLength == 0L) || fileProvider?.getLength() == 0L)",
        "false",
        true,
    ),
    (
        0,
        "fallback after body",
        "unsentAllowed = false\n                output.use { it.write(body) }\n            }\n            unsentAllowed = false",
        "output.use { it.write(body) }\n            }",
        false,
    ),
    (
        7,
        "other clients",
        "conn.setFixedLengthStreamingMode(bodyBytes.size.toLong())",
        "Unit",
        false,
    ),
    (
        11,
        "write failure kind",
        "reply.status == 0 && reply.failureKind == HTTP_FAIL_NETWORK",
        "reply.status == 0",
        false,
    ),
    (
        1,
        "redirect",
        r#"refusal.compareAndSet(
                    null,
                    "redirect-admission: the engine must admit the next hop before a redirect; request the destination explicitly",
                )
                request.cancel()"#,
        "request.followRedirect()",
        true,
    ),
    (
        3,
        "app failure tag",
        "listOf(\":error\" to",
        "listOf(\":unsent\" to",
        false,
    ),
    (
        6,
        "expected 0, got 4",
        "internal fun classifyNetError(t: Throwable?, timedOut: Boolean): Int {",
        "internal fun classifyNetError(t: Throwable?, timedOut: Boolean): Int {\n    if (!timedOut) return 10",
        false,
    ),
    (
        8,
        "expected 0, got 4",
        "NetworkException.ERROR_CONNECTION_REFUSED,",
        "NetworkException.ERROR_CONNECTION_REFUSED -> 10\n                NetworkException.ERROR_OTHER,",
        true,
    ),
];

fn verify(device: bool) {
    if device {
        super::require_http_engine();
    }
    let jdk = tools::Jdk::resolve(&["java", "javac"]);
    let android_jar = tools::android_jar(36, false);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let stage = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let host = root.join("app/src/main/java/exact/android");
    let jar = stage.path().join("proofs.jar");
    let sources = [
        host.join("HttpTransport.kt"),
        host.join("PlatformHttpEngineBackend.kt"),
        root.join("tests/writes_once/FailureProof.kt"),
        host.join("ibex/AppHttp.kt"),
        host.join("ibex/AppUploadStub.kt"),
        host.join("ibex/AppDownloadStub.kt"),
        host.join("appcode/LibraryHttp.kt"),
        host.join("appcode/LibraryHttpUrlPool.kt"),
        host.join("appcode/LibraryHttpEngine.kt"),
        root.join("tests/writes_once/AppFailureProof.kt"),
        root.join("tests/writes_once/UploadProof.kt"),
        root.join("tests/writes_once/WritesOnce.kt"),
    ]
    .map(|path| fs::read_to_string(path).unwrap());
    let mut sources = sources;
    sources[0] = sources[0].replace(
        "parsed.openConnection() as HttpURLConnection",
        "testConnection(parsed)",
    );
    let cases: Vec<_> = std::iter::once((0, "", "", "", false))
        .chain(FAULTS.iter().copied().filter(|case| device || !case.4))
        .collect();
    let mut compile = kotlinc();
    compile
        .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-nowarn"])
        .arg("-cp")
        .arg(std::env::join_paths([&android_jar, &stdlib]).unwrap());
    for (i, (source, _, from, to, _)) in cases.iter().enumerate() {
        let found = sources[*source].matches(from).count();
        assert!(i == 0 || found == 1, "{from}: {found} places");
        for (j, code) in sources.iter().enumerate() {
            let code = if i == 0 || j != *source {
                code.clone()
            } else {
                code.replace(from, to)
            };
            let code = code.replacen(
                "package exact.android\n",
                &format!("package exact.android.proof{i}\n"),
                1,
            );
            let file = stage.path().join(format!("Proof{i}Source{j}.kt"));
            fs::write(&file, code).unwrap();
            compile.arg(file);
        }
    }
    run(compile.arg("-d").arg(&jar));

    let stubs = stage.path().join("jvm-stubs");
    if !device {
        fs::create_dir(&stubs).unwrap();
        let source = root.join("tests/writes_once/stubs/android/net/http");
        run(jdk
            .command("javac")
            .args(["--release", "17", "-d"])
            .arg(&stubs)
            .arg(source.join("UploadDataProvider.java"))
            .arg(source.join("UploadDataSink.java")));
    }

    let mains = (0..cases.len()).map(|i| format!("exact.android.proof{i}.Proof{i}Source2Kt"));
    let shown: Vec<String> = if device {
        let sdk = android_jar.ancestors().nth(3).unwrap();
        let d8 = fs::read_dir(sdk.join("build-tools"))
            .unwrap()
            .map(|entry| entry.unwrap().path().join("lib/d8.jar"))
            .filter(|jar| jar.is_file())
            .max()
            .expect("d8 in the SDK build tools");
        let dex = stage.path().join("proofs-dex.jar");
        run(jdk
            .command("java")
            .arg("-cp")
            .arg(&d8)
            .arg("com.android.tools.r8.D8")
            .args(["--min-api", "34", "--lib"])
            .arg(&android_jar)
            .arg("--output")
            .args([&dex, &jar, &stdlib]));
        let state = adb().arg("get-state").output().unwrap();
        if !state.status.success() {
            tools::unavailable(&String::from_utf8_lossy(&state.stderr));
        }
        let target = "/data/local/tmp/exact-failure-proofs.jar";
        run(adb().arg("push").arg(dex).arg(target));
        let shown = mains
            .map(|main| {
                run(adb().args([
                    "shell",
                    &format!("CLASSPATH={target} app_process / {main} device 2>&1; true"),
                ]))
            })
            .collect();
        run(adb().args(["shell", "rm", target]));
        shown
    } else {
        mains
            .map(|main| {
                let output = jdk
                    .command("java")
                    .arg("-cp")
                    .arg(std::env::join_paths([&stubs, &jar, &stdlib, &android_jar]).unwrap())
                    .arg(main)
                    .output()
                    .unwrap();
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                )
            })
            .collect()
    };
    let mut wrong = Vec::new();
    for (i, ((_, label, from, _, _), shown)) in cases.iter().zip(shown).enumerate() {
        let passed = shown.contains("failure proofs passed");
        if passed != (i == 0) || i != 0 && !shown.contains(label) {
            wrong.push(format!("{label}: {from}\n{shown}"));
        }
        println!(
            "{}: {}",
            if i == 0 { "real host" } else { label },
            shown.lines().next().unwrap_or_default()
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "compiles the HTTP failure proofs and runs the fallback on the JVM"]
fn failures_before_a_write_are_unsent() {
    verify(false);
}

#[test]
#[ignore = "runs the HTTP failure proofs on the assigned Android device"]
fn device_failures_before_a_write_are_unsent() {
    verify(true);
}
