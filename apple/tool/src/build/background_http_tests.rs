//! A wake of a background task sends the `exact:http` requests of its handler.
use super::*;

#[test]
fn a_handler_is_verified_with_what_a_wake_supplies() {
    let plan = sample_plan();
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "background_tasks": [{ "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" }]
    });
    for (import, grant) in [
        ("exact:secrets", "secret.keep totp.entries"),
        ("exact:http", "net.fetch https://api.example.test"),
    ] {
        let keeps = import == "exact:secrets";
        let name = if keeps { "read" } else { "fetch" };
        let source = |handler: &str| {
            format!(
                "import {{ {name} }} from \"{import}\";\nfunction {handler}() {{ return true; }}\nfunction other() {{ return {name}(\"totp.entries\"); }}\nexport {{ {handler}, other }};"
            )
        };
        let bytes = |handler: &str| {
            let text = source(handler);
            let range = text.rfind("export {").unwrap()..text.len();
            let bindings = [handler, "other"].map(|n| (n.to_owned(), n.to_owned()));
            let input = exact_js_ibex_compile::BundleInput::admit(&text, range.clone(), &bindings);
            let input = input.unwrap();
            let input = if keeps {
                input.with_secrets()
            } else {
                input.with_http()
            };
            let module =
                exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range));
            let (module, lines) = (module.unwrap(), [grant.to_owned()]);
            if keeps {
                module.with_secret_grants(&lines).bytes
            } else {
                module.with_fetch_grants(&lines).bytes
            }
        };
        let verify = |ibc: &[u8]| prepare("com.example.dash", &manifest, &plan, Some(ibc), false);
        let verified = verify(&bytes("refreshVehicle"));
        assert_eq!(verified.unwrap().len(), 1);
        if !keeps {
            let refused = prepare(
                "com.example.dash",
                &pressed_manifest("answer"),
                &pressed_plan(),
                Some(&bytes("answer")),
                false,
            )
            .unwrap_err()
            .to_string();
            assert!(
                refused.contains("Live Activity press") && refused.contains("exact:http"),
                "{refused}"
            );
        }
        let missing = verify(&bytes("renamed")).unwrap_err().to_string();
        assert!(missing.contains("refreshVehicle"), "{missing}");
    }
    // 1.5: A Live Activity press cannot run an app.ts that imports `exact:app`.
    let text = "function answer(a, n, v) { return a + n + v; }\nexport { answer };";
    let range = text.rfind("export {").unwrap()..text.len();
    let bindings = [("answer".into(), "answer".into())];
    let input = exact_js_ibex_compile::BundleInput::admit(text, range.clone(), &bindings).unwrap();
    let direct_trailer = exact_js_api::direct::DirectTrailer {
        tables: Vec::new(),
        functions: vec![exact_js_api::direct::DirectFunction {
            name: "best".into(),
            params: Vec::new(),
            ret: exact_js_api::direct::DirectReturn::Number,
        }],
    };
    let direct_ibc = exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range))
        .unwrap()
        .with_direct_trailer(&direct_trailer)
        .bytes;
    let refused = prepare(
        "com.example.dash",
        &pressed_manifest("answer"),
        &pressed_plan(),
        Some(&direct_ibc),
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(
        refused.contains("Live Activity press") && refused.contains("exact:app"),
        "{refused}"
    );
}

/// The transport reaches each task of an app that imports `exact:http`, and no press.
#[test]
fn only_the_tasks_of_an_app_with_http_get_a_transport() {
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "background_tasks": [
            { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
            { "id": "nights", "kind": "module", "handler": "drainOutbox" }
        ]
    });
    let ibc = valid_sample_ibc();
    let tasks = prepare(
        "com.example.dash",
        &manifest,
        &sample_plan(),
        Some(&ibc),
        false,
    )
    .unwrap();
    let presses = [("fast".to_owned(), "refreshVehicle".to_owned())];
    let sends = "exactInvokeBundledBackgroundHandler(name, context, prepareHTTP: { WakeHTTP($0, context, name) })";
    let plain = "exactInvokeBundledBackgroundHandler(name, context)";
    for app_modules in [false, true] {
        let emit = |tasks: &[_], http| {
            let mut out = String::new();
            emit_hooks(
                &mut out,
                tasks,
                &presses,
                &std::collections::BTreeSet::new(),
                app_modules,
                http,
                false,
                false,
                true,
                false,
                false,
            );
            out
        };
        let with = emit(&tasks, true);
        assert_eq!(with.matches(sends).count(), 2, "{with}");
        assert!(!with.contains(plain), "{with}");
        assert_eq!(with.matches("WakeHTTP").count(), 2, "{with}");
        assert!(
            with.contains("exactInvokeBundledBackgroundHandler(source, context, args)"),
            "{with}"
        );
        let without = emit(&tasks, false);
        assert_eq!(without.matches(plain).count(), 2, "{without}");
        assert!(!without.contains("WakeHTTP"), "{without}");
        assert!(!emit(&[], true).contains("WakeHTTP"));
    }
}

/// Runs the emitted hook and `WakeHTTP.swift` with doubles of the native functions.
#[cfg(target_os = "macos")]
#[test]
fn a_wake_installs_its_transport_and_expiry_cancels_it() {
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "background_tasks": [{ "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" }]
    });
    let ibc = valid_sample_ibc();
    let tasks = prepare(
        "com.example.dash",
        &manifest,
        &sample_plan(),
        Some(&ibc),
        false,
    )
    .unwrap();
    let presses = [("fast".to_owned(), "refreshVehicle".to_owned())];
    let mut hook = String::from("import Foundation\n");
    emit_hooks(
        &mut hook,
        &tasks,
        &presses,
        &std::collections::BTreeSet::new(),
        false,
        true,
        false,
        false,
        true,
        false,
        false,
    );

    let system = SCHEDULER.replace(
        "public final class AppDelegate: NSObject {}\n",
        "public class UIApplication: NSObject { public struct LaunchOptionsKey: Hashable {} }\n\
         @MainActor public final class AppDelegate: NSObject {}\n",
    );
    assert_ne!(system, SCHEDULER);
    let probe = r#"
import Foundation

typealias Start = @convention(c) (
  UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int, UnsafeRawPointer?, UnsafeRawPointer?
) -> UnsafeMutableRawPointer?
typealias Control = @convention(c) (UnsafeMutableRawPointer?, Bool) -> Void
func startIbexHTTP(
  _: UnsafePointer<UInt8>?, _: Int, _: UnsafePointer<UInt8>?, _: Int, _: UnsafeRawPointer?,
  _: UnsafeRawPointer?
) -> UnsafeMutableRawPointer? { nil }
func controlIbexHTTP(_: UnsafeMutableRawPointer?, _: Bool) {}

final class Native: @unchecked Sendable {
  var log: [String] = []
  var installs = true
  var duringCall: () -> Void = {}
  let reply = UnsafeMutablePointer<UInt8>.allocate(capacity: 2)
}
let native = Native()

func exact_wake_http_install(
  _: UnsafeMutableRawPointer, _ name: UnsafePointer<UInt8>?, _ count: Int, _: Start, _: Control
) -> UnsafeMutableRawPointer? {
  let handler = String(decoding: UnsafeBufferPointer(start: name, count: count), as: UTF8.self)
  native.log.append("install \(handler)")
  return native.installs ? UnsafeMutableRawPointer(bitPattern: 2) : nil
}
func exact_wake_http_cancel(_: UnsafeMutableRawPointer) { native.log.append("cancel") }
func exact_wake_http_free(_: UnsafeMutableRawPointer) { native.log.append("free") }
func exact_ibex_carrier_call(
  _: UnsafeMutableRawPointer, _: UnsafePointer<UInt8>?, _: Int, _: UnsafePointer<UInt8>?, _: Int,
  _ out: UnsafeMutablePointer<UnsafePointer<UInt8>?>, _ count: UnsafeMutablePointer<Int>
) -> Bool {
  native.log.append("call")
  native.duringCall()
  native.reply[0] = 1
  native.reply[1] = 1
  out.pointee = UnsafePointer(native.reply)
  count.pointee = 2
  return true
}
func loadBundledPlan() throws -> Data { Data([1]) }

@main struct Probe {
  @MainActor static func main() {
    func check(_ log: [String], _ outcome: Bool, _ what: String) {
      guard native.log == log, outcome else {
        fputs("FAIL: \(what): \(native.log)\n", stderr)
        exit(1)
      }
      native.log = []
    }
    let app = AppDelegate()
    _ = app.application(UIApplication(), didFinishLaunchingWithOptions: nil)
    let handler = exactBackgroundHost(for: app)!.handler(for: "vehicle")!

    var wake = ExactBackgroundWakeContext(moduleTask: "vehicle")
    var outcome = handler.run(context: wake)
    check(["install refreshVehicle", "call", "free"], outcome == .done, "a wake sends")

    // The ticket is gone, so a late expiry reaches nothing.
    wake.expire()
    check([], true, "expiry after the wake")

    wake = ExactBackgroundWakeContext(moduleTask: "vehicle")
    native.duringCall = { wake.expire() }
    outcome = handler.run(context: wake)
    check(
      ["install refreshVehicle", "call", "cancel", "free"], outcome == .retry,
      "expiry cancels the request and discards the reply")
    native.duringCall = {}

    native.installs = false
    outcome = handler.run(context: ExactBackgroundWakeContext(moduleTask: "vehicle"))
    check(["install refreshVehicle"], outcome == .retry, "a refused transport runs no handler")
    native.installs = true

    outcome = exactRunActivityPress(
      "refreshVehicle", ExactBackgroundWakeContext(moduleTask: "press"), Data([6, 0, 0, 0, 0]))
    check(["call"], outcome == .done, "a press gets no transport")
  }
}
"#;
    let adapted = |source: &str| {
        [
            "BackgroundTasks",
            "ExactBackgroundAdapter",
            "ExactModules",
            "UIKit",
        ]
        .iter()
        .fold(source.to_owned(), |text, module| {
            text.replace(&format!("import {module}\n"), "")
        })
    };
    let read = |path: &str| adapted(&fs::read_to_string(root().join(path)).unwrap());
    let hook = adapted(&hook);
    let transport = read("apple/background/WakeHTTP.swift");
    let host = format!(
        "{}\n{}",
        read("apple/background/BackgroundHost.swift"),
        read("apple/background/BackgroundIbex.swift")
    );
    let store = read("modules/packages/background/swift/ExactBackgroundStore.swift");
    let run = |hook: &str, transport: &str| -> std::result::Result<(), String> {
        let dir = tempfile::tempdir().unwrap();
        let mut compile = std::process::Command::new("swiftc");
        compile.args(["-swift-version", "5", "-o"]);
        compile.arg(dir.path().join("probe"));
        for (name, text) in [
            ("System", &*system),
            ("Store", &*store),
            ("Host", &*host),
            ("Transport", transport),
            ("Hook", hook),
            ("Probe", probe),
        ] {
            let path = dir.path().join(name).with_extension("swift");
            fs::write(&path, text).unwrap();
            compile.arg(path);
        }
        let built = compile.output().unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        fs::write(dir.path().join("app.ibc"), [1]).unwrap();
        let out = std::process::Command::new(dir.path().join("probe"))
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        out.status.success().then_some(()).ok_or(error)
    };
    let without = |text: &str, part: &str| {
        assert_eq!(text.matches(part).count(), 1, "{text}");
        text.replace(part, "")
    };
    let unwired = without(&hook, ", prepareHTTP: { WakeHTTP($0, context, name) }");
    let deaf = without(
        &transport,
        "    context.onExpire { [weak self] in self?.cancel() }\n",
    );
    std::thread::scope(|scope| {
        let whole = scope.spawn(|| run(&hook, &transport));
        let unwired = scope.spawn(|| run(&unwired, &transport));
        let deaf = scope.spawn(|| run(&hook, &deaf));
        whole.join().unwrap().unwrap();
        let error = unwired.join().unwrap().unwrap_err();
        assert!(error.contains("FAIL: a wake sends"), "{error}");
        let error = deaf.join().unwrap().unwrap_err();
        assert!(error.contains("FAIL: expiry cancels"), "{error}");
    });
}

#[test]
fn adapter_preserves_missing_compiler_diagnostic() {
    use std::process::Command;

    const CHILD: &str = "EXACT_TEST_MISSING_COMPILER";
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path();
    if std::env::var_os(CHILD).is_none() {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "adapter_preserves_missing_compiler_diagnostic",
                "--nocapture",
            ])
            .env("EXACT_APPLE_TOOLS", out)
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        return;
    }
    let error = crate::build::clipboard::attach(
        out,
        "missing",
        "arm64-apple-ios17.0",
        out,
        &mut Vec::new(),
        None,
    )
    .unwrap_err();
    let crate::Failure::Environment(message) = error else {
        panic!("unexpected adapter failure: {error:?}");
    };
    let missing = Command::new(out.join("xcrun")).output().unwrap_err();
    assert_eq!(
        message,
        format!("cannot start xcrun: {missing}; install the pinned toolchain and the Xcode SDK")
    );
}

#[test]
fn multi_language_compiled_background_tasks_and_live_activity_press_allow_http_and_delivery() {
    use exact_delivery::{
        encode_hex,
        host::{HostSession, SignedUpdateBundle},
        Blob, BundleManifest, DeliveryBootstrap, PriorTermination, Schema,
    };
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet};

    let plan = contract::compile(
        r#"component App:
  resource sync = refreshVehicle() as shape bool else empty()
  resource act = answer("a", "stop", "") as shape string else empty()
  view:
    column:
      text (sync ? "ok" : "wait")
      text act
"#,
    )
    .unwrap();
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "app": { "id": "com.example.dash", "name": "Dash" },
        "grants": ["net.fetch https://api.example.test"],
        "background_tasks": [{ "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" }],
        "live_activities": [{
            "kind": "fast", "component": "Fast", "state": "State", "preview": {}, "press": "answer"
        }]
    });

    // Every iOS compiled language (and a mixed multi-language app) allows both background_tasks
    // and live_activities press beside over-the-air delivery.json without app.ibc.
    let single_langs: &[(&str, &str)] = &[
        (
            "app.rs",
            "exact_app::export!(Dash: refreshVehicle, answer);\n",
        ),
        ("app.c", "EXACT_EXPORT(Dash, refreshVehicle, answer);\n"),
        ("app.cpp", "EXACT_EXPORT(Dash, refreshVehicle, answer);\n"),
        (
            "app.zig",
            "pub const exact_sources = .{\"refreshVehicle\", \"answer\"};\n",
        ),
        (
            "app.lsr",
            "const EXACT_SOURCES = \"refreshVehicle, answer\"\n",
        ),
        (
            "app.blood",
            "pub const EXACT_SOURCES: str = \"refreshVehicle, answer\"\n",
        ),
        (
            "app.swift",
            "let exactApp = exactExport(Dash.self, \"refreshVehicle\", \"answer\")\n",
        ),
    ];
    for &(file, source) in single_langs {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(file), source).unwrap();
        let (tasks, compiled) = prepare_for_app(
            Some(dir.path()),
            "com.example.dash",
            &manifest,
            &plan,
            None,
            true,
        )
        .unwrap_or_else(|e| panic!("{file} with delivery.json failed: {e}"));
        assert_eq!(tasks.len(), 1, "{file}");
        assert!(
            compiled.contains("refreshVehicle") && compiled.contains("answer"),
            "{file}: {compiled:?}"
        );
    }

    // Mixed multi-language app: app.rs owns refreshVehicle, app.cpp owns answer -> allowed with delivery!
    let mixed = tempfile::tempdir().unwrap();
    fs::write(
        mixed.path().join("app.rs"),
        "exact_app::export!(DashRs: refreshVehicle);\n",
    )
    .unwrap();
    fs::write(
        mixed.path().join("app.cpp"),
        "EXACT_EXPORT(DashCpp, answer);\n",
    )
    .unwrap();
    let (tasks, compiled) = prepare_for_app(
        Some(mixed.path()),
        "com.example.dash",
        &manifest,
        &plan,
        None,
        true,
    )
    .expect("mixed compiled handlers allow delivery.json");
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        compiled,
        BTreeSet::from(["refreshVehicle".to_owned(), "answer".to_owned()])
    );

    // If ANY handler is in app.ts alongside delivery.json, refuse it.
    let mixed_ts = tempfile::tempdir().unwrap();
    fs::write(
        mixed_ts.path().join("app.rs"),
        "exact_app::export!(DashRs: refreshVehicle);\n",
    )
    .unwrap();
    let ts_ibc = sample_ibc("export function answer(a, n, v) { return 'done'; }\n");
    let refused = prepare_for_app(
        Some(mixed_ts.path()),
        "com.example.dash",
        &manifest,
        &plan,
        Some(&ts_ibc),
        true,
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("over-the-air delivery"), "{refused}");

    // Emitted hooks: no `allowHTTP` restriction; compiled Live Activity press uses
    // `exact_library_background_call_http`, and `has_delivery = true` reads `DeliveryHost.activePlan()`.
    let presses = [("fast".to_owned(), "answer".to_owned())];
    let mut hook = String::new();
    emit_hooks(
        &mut hook, &tasks, &presses, &compiled, false, false, true, false, false, true, false,
    );
    assert!(
        !hook.contains("allowHTTP"),
        "allowHTTP must be removed: {hook}"
    );
    assert!(
        hook.contains("exact_library_background_call_http("),
        "compiled task & press must use HTTP call when grants exist: {hook}"
    );
    assert!(
        hook.contains("DeliveryHost.activePlan() ?? (try? loadBundledPlan())"),
        "delivery-enabled hook must load active delivered plan: {hook}"
    );
    // P9: without delivery, no DeliveryHost reference is emitted.
    let mut plain_hook = String::new();
    emit_hooks(
        &mut plain_hook,
        &tasks,
        &presses,
        &compiled,
        false,
        false,
        true,
        false,
        false,
        false,
        false,
    );
    assert!(
        !plain_hook.contains("DeliveryHost"),
        "plain hook must not mention DeliveryHost (P9): {plain_hook}"
    );

    // Real signed OTA update test: install Contract v2 into a delivery store, then read the
    // active plan for a compiled background task and verify it gets v2's plan (not v1) without
    // recording a UI boot attempt.
    let plan_v1 = plan.encode();
    let plan_v2 = contract::compile(
        r#"component App:
  resource sync = refreshVehicle() as shape bool else empty()
  resource act = answer("a", "stop", "") as shape string else empty()
  view:
    column:
      text "updated-contract-v2"
      text (sync ? "ok" : "wait")
      text act
"#,
    )
    .unwrap()
    .encode();
    assert_ne!(plan_v1, plan_v2);

    let tmp = tempfile::tempdir().unwrap();
    let emb_dir = tmp.path().join("embedded");
    let store_dir = tmp.path().join("store");
    fs::create_dir_all(&emb_dir).unwrap();
    fs::write(emb_dir.join("hello.plan"), &plan_v1).unwrap();

    let digest32 = |b: &[u8]| -> [u8; 32] { Sha256::digest(b).into() };
    let hex_of = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mk_key = |seed: u8| Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let (k_root, k_targets, k_ts) = (mk_key(41), mk_key(42), mk_key(43));
    let kid = |k: &Ed25519KeyPair| encode_hex(digest32(k.public_key().as_ref()));
    let sign = |body: &str, k: &Ed25519KeyPair| {
        let sig = k.sign(body.as_bytes());
        format!("{body}\n---\nsig {} {}\n", kid(k), hex_of(sig.as_ref()))
    };
    let now = 1_750_000_000u64;
    let domain = "app.exact.bg";
    let channel = "prod";
    let root_text = sign(
        &format!(
            "exact-trust-v1:root\ndomain {domain}\nchannel {channel}\nversion 1\n\
             issued_at {now}\nexpires_at {}\nfreshness automated:86400\n\
             max_targets_validity 86400\nroot_threshold 1\nroot_keys 1\n{} {}\n\
             targets_threshold 1\ntargets_keys 1\n{} {}\n\
             timestamp_threshold 1\ntimestamp_keys 1\n{} {}",
            now + 86_400 * 90,
            kid(&k_root),
            hex_of(k_root.public_key().as_ref()),
            kid(&k_targets),
            hex_of(k_targets.public_key().as_ref()),
            kid(&k_ts),
            hex_of(k_ts.public_key().as_ref()),
        ),
        &k_root,
    );
    let bootstrap = DeliveryBootstrap {
        origin: "https://updates.example.test".into(),
        domain: domain.into(),
        channel: channel.into(),
        target: "ios-arm64".into(),
        runtime_abi: 1,
        plan_format: 1,
        schema_version: 1,
        min_schema_version: Some(1),
        root_version: 1,
        root_text,
        targets_seq_floor: 0,
        time_floor: 0,
        embedded_bundle_id: Some("embed-v1".into()),
        linked_capabilities: BTreeSet::new(),
        grants: BTreeSet::new(),
    };
    let bootstrap_json = serde_json::to_vec(&bootstrap).unwrap();
    let embedded_assets_json = serde_json::to_vec(&BTreeMap::from([(
        "hello.plan".to_owned(),
        Blob {
            sha256: digest32(&plan_v1),
            bytes: plan_v1.len() as u64,
        },
    )]))
    .unwrap();

    // Before any update is installed, headless background read returns bundled plan v1.
    let before = HostSession::read_active_bootstrap_asset_json(
        &bootstrap_json,
        store_dir.clone(),
        emb_dir.clone(),
        &embedded_assets_json,
        "hello.plan",
    )
    .unwrap();
    assert_eq!(
        before, plan_v1,
        "before OTA update, handler must receive bundled v1 plan"
    );

    // Stage and activate a signed update carrying Contract v2.
    let mut session = HostSession::launch_bootstrap_assets_json(
        &bootstrap_json,
        store_dir.clone(),
        emb_dir.clone(),
        &embedded_assets_json,
        PriorTermination::Unknown,
    )
    .unwrap();
    let v2_sha = digest32(&plan_v2);
    let manifest_obj = BundleManifest {
        target: "ios-arm64".into(),
        runtime_abi: 1,
        plan_format: 1,
        grants: BTreeSet::new(),
        linked_capabilities: BTreeSet::new(),
        schema: Schema {
            min_read: 1,
            max_read: 2,
            writes: 1,
        },
        assets: BTreeMap::from([(
            "hello.plan".into(),
            Blob {
                sha256: v2_sha,
                bytes: plan_v2.len() as u64,
            },
        )]),
        plan_requirements: None,
    };
    let manifest_json = serde_json::to_string(&manifest_obj).unwrap();
    let manifest_sha = encode_hex(digest32(manifest_json.as_bytes()));
    let targets = sign(
        &format!(
            "exact-trust-v1:targets\ndomain {domain}\nchannel {channel}\nsequence 2\n\
             issued_at {now}\nexpires_at {}\ntarget ios-arm64\ncommit {:040x}\n\
             manifest_sha256 {manifest_sha}\nmanifest_bytes {}",
            now + 3_600,
            2,
            manifest_json.len(),
        ),
        &k_targets,
    );
    let ts_targets_sha = encode_hex(digest32(targets.as_bytes()));
    let timestamp = sign(
        &format!(
            "exact-trust-v1:timestamp\ndomain {domain}\nchannel {channel}\ntimestamp_seq 2\n\
             issued_at {now}\nexpires_at {}\ntargets_sequence 2\ntargets_sha256 {ts_targets_sha}",
            now + 3_600,
        ),
        &k_ts,
    );
    let update = SignedUpdateBundle {
        root_chain: Vec::new(),
        timestamp: Some(timestamp),
        targets,
        manifest: manifest_json,
        blobs: BTreeMap::from([(encode_hex(v2_sha), plan_v2.clone())]),
    };
    let update_json = serde_json::to_vec(&update).unwrap();
    let id = session
        .stage_and_activate_json(&update_json, now + 10, || Some(now + 10))
        .unwrap();
    assert_eq!(id.sequence, 2);
    session.mark_clean_exit().unwrap();
    drop(session);

    // Now a headless background wake handled by compiled app code reads v2's plan, NOT v1!
    let after = HostSession::read_active_bootstrap_asset_json(
        &bootstrap_json,
        store_dir.clone(),
        emb_dir.clone(),
        &embedded_assets_json,
        "hello.plan",
    )
    .unwrap();
    assert_eq!(
        after, plan_v2,
        "after signed OTA update, handler must receive v2 plan"
    );
    let decoded_v2 = exact_plan::Plan::decode(&after).unwrap();
    let has_v2_text = (0..decoded_v2.strings.len() as u32)
        .any(|i| decoded_v2.str(exact_plan::StrId(i)) == "updated-contract-v2");
    assert!(has_v2_text, "delivered plan must carry updated Contract v2");

    // Repeated headless background wakes must NOT record UI boot attempts or demote v2!
    for _ in 0..5 {
        let again = HostSession::read_active_bootstrap_asset_json(
            &bootstrap_json,
            store_dir.clone(),
            emb_dir.clone(),
            &embedded_assets_json,
            "hello.plan",
        )
        .unwrap();
        assert_eq!(
            again, plan_v2,
            "headless wakes must never demote active update"
        );
    }

    // Run a live Swift probe of the emitted hook verifying BOTH:
    //  1) background task receives the active delivered plan (v2, not bundled v1)
    //  2) Live Activity press invokes `exact_library_background_call_http` (no allowHTTP block)
    #[cfg(target_os = "macos")]
    {
        let system = SCHEDULER
            .replace(
                "public final class AppDelegate: NSObject {}\n",
                "public class UIApplication: NSObject { public struct LaunchOptionsKey: Hashable {} }\n\
                 @MainActor public final class AppDelegate: NSObject {}\n",
            )
            .lines()
            .filter(|line| !line.starts_with("func exact_ibex_carrier_"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        let adapted = |source: &str| {
            [
                "BackgroundTasks",
                "ExactBackgroundAdapter",
                "ExactModules",
                "UIKit",
            ]
            .iter()
            .fold(source.to_owned(), |text, module| {
                text.replace(&format!("import {module}\n"), "")
            })
        };
        let host = adapted(
            &fs::read_to_string(root().join("apple/background/BackgroundHost.swift")).unwrap(),
        );
        let store = adapted(
            &fs::read_to_string(
                root().join("modules/packages/background/swift/ExactBackgroundStore.swift"),
            )
            .unwrap(),
        );
        let hook_src = adapted(&format!("import Foundation\n{hook}"));
        let probe = r#"
import Foundation

final class Recorder: @unchecked Sendable {
  var events: [String] = []
  var activePlanData: Data? = Data([0xAA, 0xBB])
}
let rec = Recorder()

enum DeliveryHost {
  static func activePlan(name: String = "hello.plan") -> Data? { rec.activePlanData }
}
func loadBundledPlan() throws -> Data { Data([0x11, 0x22]) }
func exact_app_libraries() -> UnsafeRawPointer? { UnsafeRawPointer(bitPattern: 4) }

func openLibraryHTTP(
  _: UnsafeMutableRawPointer?,
  _: (@convention(c) (UnsafeMutableRawPointer?, UInt64, Bool, UInt16, UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int) -> Void)?,
  _: (@convention(c) (UnsafeMutableRawPointer?) -> Void)?
) -> UnsafeMutableRawPointer? { nil }
func startLibraryHTTP(_: UnsafeMutableRawPointer?, _: UInt64, _: UnsafePointer<UInt8>?, _: Int, _: UnsafePointer<UInt8>?, _: Int, _: UInt8, _: UInt64) {}
func cancelLibraryHTTP(_: UnsafeMutableRawPointer?, _: UInt64) {}
func closeLibraryHTTP(_: UnsafeMutableRawPointer?) {}

func exact_library_background_call(
  _: UnsafePointer<UInt8>?, _: Int, _: UnsafeRawPointer?,
  _: UnsafePointer<UInt8>?, _: Int, _: UnsafePointer<UInt8>?, _: Int,
  _: UnsafeMutableRawPointer?,
  _: (@convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void)?
) -> Bool {
  rec.events.append("plain")
  return false
}

func exact_library_background_call_http(
  _ plan: UnsafePointer<UInt8>?, _ planLen: Int, _: UnsafeRawPointer?,
  _ name: UnsafePointer<UInt8>?, _ nameLen: Int,
  _: UnsafePointer<UInt8>?, _: Int,
  _: Any, _: Any, _: Any, _: Any,
  _ ctx: UnsafeMutableRawPointer?,
  _ write: (@convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void)?
) -> Bool {
  let p = Data(bytes: plan!, count: planLen).map { String(format: "%02x", $0) }.joined()
  let h = String(decoding: UnsafeBufferPointer(start: name!, count: nameLen), as: UTF8.self)
  rec.events.append("http:\(h):\(p)")
  let reply: [UInt8] = [1, 1]
  reply.withUnsafeBufferPointer { buf in write?(ctx, buf.baseAddress, buf.count) }
  return true
}

@main struct Probe {
  @MainActor static func main() {
    let app = AppDelegate()
    _ = app.application(UIApplication(), didFinishLaunchingWithOptions: nil)
    let task = exactBackgroundHost(for: app)!.handler(for: "vehicle")!
    let o1 = task.run(context: ExactBackgroundWakeContext(moduleTask: "vehicle"))
    let o2 = exactRunActivityPress("answer", ExactBackgroundWakeContext(moduleTask: "press"), Data([6, 0, 0, 0, 0]))
    rec.activePlanData = nil
    let o3 = task.run(context: ExactBackgroundWakeContext(moduleTask: "vehicle"))
    let want = ["http:refreshVehicle:aabb", "http:answer:aabb", "http:refreshVehicle:1122"]
    guard o1 == .done, o2 == .done, o3 == .done, rec.events == want else {
      fputs("FAIL: \(rec.events) vs \(want)\n", stderr)
      exit(1)
    }
  }
}
"#;
        let dir = tempfile::tempdir().unwrap();
        let mut compile = std::process::Command::new("swiftc");
        compile
            .args(["-swift-version", "5", "-o"])
            .arg(dir.path().join("probe"));
        for (name, text) in [
            ("System", &*system),
            ("Store", &*store),
            ("Host", &*host),
            ("Hook", &*hook_src),
            ("Probe", probe),
        ] {
            let path = dir.path().join(name).with_extension("swift");
            fs::write(&path, text).unwrap();
            compile.arg(path);
        }
        let built = compile.output().unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let out = std::process::Command::new(dir.path().join("probe"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
