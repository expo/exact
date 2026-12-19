use super::*;
use crate::build::swift_hooks::row_raster::IBEX_CARRIER_C_HEADER;
use crate::build::swift_hooks::SwiftHooks;

fn sample_plan() -> exact_plan::Plan {
    contract::compile(
        r#"type Done = { ok: bool }
component App:
  resource r1 = refreshVehicle() as shape bool else empty()
  resource r2 = refreshWeather() as shape string else empty()
  resource r3 = drainOutbox() as shape bool else empty()
  resource r4 = withParam(1) as shape bool else empty()
  resource r5 = returnsRecord() as shape Done else empty()
  view:
    column:
      text (r1 ? "a" : "b")
      text r2
      text (r3 ? "c" : "d")
      text (r4 ? "e" : "f")
      text (r5.ok ? "g" : "h")
"#,
    )
    .unwrap()
}

fn sample_ibc(js: &str) -> Vec<u8> {
    exact_js_ibex_compile::compile_module("app.bundle.mjs", js)
        .expect("compile sample .ibc")
        .bytes
}

fn valid_sample_ibc() -> Vec<u8> {
    sample_ibc(
        "export function refreshVehicle() { return true; }\n\
         export function refreshWeather() { return 'done'; }\n\
         export function drainOutbox() { return true; }\n",
    )
}

#[test]
fn plain_apps_emit_no_background_delegate_hooks() {
    let mut out = String::new();
    SwiftHooks::default().emit(&mut out);
    assert!(!out.contains("import BackgroundTasks"));
    assert!(!out.contains("import ExactBackgroundAdapter"));
    assert!(!out.contains("didFinishLaunchingWithOptions"));
    assert!(!out.contains("exactDeclaredBackgroundTasks"));
    assert!(!out.contains("exactStartBackgroundHost"));
}

#[test]
fn declared_tasks_deduplicate_physical_slots_and_emit_pre_scene_hook() {
    let plan = sample_plan();
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "background_tasks": [
            { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
            { "id": "weather", "kind": "refresh", "handler": "refreshWeather" },
            {
                "id": "net",
                "kind": "processing",
                "handler": "drainOutbox",
                "constraints": { "network": "connected" }
            },
            {
                "id": "power",
                "kind": "processing",
                "handler": "drainOutbox",
                "constraints": { "network": "any", "ios": { "requiresExternalPower": true } }
            },
            {
                "id": "outbox",
                "kind": "processing",
                "handler": "drainOutbox",
                "constraints": { "network": "connected", "ios": { "requiresExternalPower": true } }
            }
        ]
    });
    let ibc = valid_sample_ibc();
    let tasks = prepare("com.example.dash", &manifest, &plan, Some(&ibc), false).unwrap();
    let tasks_other = prepare("com.example.other", &manifest, &plan, Some(&ibc), false).unwrap();
    let mut out = String::new();
    SwiftHooks {
        ibex_carrier: true,
        background_tasks: tasks,
        ..SwiftHooks::default()
    }
    .emit(&mut out);
    let mut out_other = String::new();
    SwiftHooks {
        ibex_carrier: true,
        background_tasks: tasks_other,
        ..SwiftHooks::default()
    }
    .emit(&mut out_other);
    assert_eq!(
        out, out_other,
        "emitted hooks must not depend on build-time bundle id"
    );
    assert!(out.contains("import BackgroundTasks"));
    assert!(out.contains("import ExactBackgroundAdapter"));
    assert!(out.contains("exactStartBackgroundHost("));
    assert!(out.contains("exact_ibex_carrier_call("));
    assert!(out.contains("exact_ibex_carrier_error("));
    assert!(out.contains("invokeHandler: { name, _ in exactInvokeBundledBackgroundHandler(name) }"));
    assert!(out.contains("extension AppDelegate {"));
    assert!(out.contains("didFinishLaunchingWithOptions"));
    assert!(out.contains("(id: \"vehicle\", handler: \"refreshVehicle\", slotSuffix: \"refresh\", processing: false, requiresNetwork: true, requiresExternalPower: false)"));
    assert!(out.contains("(id: \"weather\", handler: \"refreshWeather\", slotSuffix: \"refresh\", processing: false, requiresNetwork: true, requiresExternalPower: false)"));
    assert!(out.contains("(id: \"net\", handler: \"drainOutbox\", slotSuffix: \"processing.network\", processing: true, requiresNetwork: true, requiresExternalPower: false)"));
    assert!(out.contains("(id: \"power\", handler: \"drainOutbox\", slotSuffix: \"processing.power\", processing: true, requiresNetwork: false, requiresExternalPower: true)"));
    assert!(out.contains("(id: \"outbox\", handler: \"drainOutbox\", slotSuffix: \"processing.network-power\", processing: true, requiresNetwork: true, requiresExternalPower: true)"));
    assert!(!out.contains("com.example.dash"));
}

#[cfg(target_os = "macos")]
#[test]
fn emitted_background_hook_typechecks_against_ios_simulator_sdk_embedded_and_separate() {
    let sdk_out = std::process::Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
        .expect("invoke xcrun --show-sdk-path");
    assert!(sdk_out.status.success());
    let sdk = String::from_utf8_lossy(&sdk_out.stdout).trim().to_string();
    let plan = sample_plan();
    let mut manifest = contract::Manifest::default();
    manifest.json = serde_json::json!({
        "background_tasks": [
            { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
            { "id": "outbox", "kind": "processing", "handler": "drainOutbox" }
        ]
    });
    let ibc = valid_sample_ibc();
    let tasks = prepare("com.example.dash", &manifest, &plan, Some(&ibc), false).unwrap();

    std::thread::scope(|scope| {
        let handles: Vec<_> = [false, true]
            .into_iter()
            .map(|separate| {
                let sdk = &sdk;
                let tasks = &tasks;
                scope.spawn(move || {
                    let dir = std::env::temp_dir().join(format!(
                        "exact-bg-hook-tc-{}-{}",
                        std::process::id(),
                        separate
                    ));
                    let _ = fs::remove_dir_all(&dir);
                    fs::create_dir_all(&dir).unwrap();

                    let mut args = Vec::new();
                    let mut link = Vec::new();
                    attach(
                        &dir,
                        sdk,
                        "arm64-apple-ios17.0-simulator",
                        &dir,
                        false,
                        &mut args,
                        separate.then_some(&mut link),
                    )
                    .expect("build ExactModules and ExactBackgroundAdapter");
                    if separate {
                        assert!(link.iter().any(|s| s == "-lExactBackgroundAdapter"));
                        assert!(dir
                            .join("HostSDK/ExactBackgroundAdapter/ExactBackgroundAdapter.swiftmodule")
                            .is_file());
                        assert!(dir.join("ExactModules.swiftinterface").is_file());
                        let _ = fs::remove_file(dir.join("ExactModules.swiftmodule"));
                    }

                    let bridge = dir.join("Bridge.h");
                    fs::write(
                        &bridge,
                        format!(
                            "#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n{IBEX_CARRIER_C_HEADER}"
                        ),
                    )
                    .unwrap();
                    let mut swift = String::from(
                        "import Foundation\nimport UIKit\n\
                         final class AppDelegate: UIResponder, UIApplicationDelegate {}\n\
                         func loadBundledPlan() throws -> Data { Data() }\n",
                    );
                    emit_hooks(&mut swift, tasks);
                    let file = dir.join("Links.swift");
                    fs::write(&file, &swift).unwrap();
                    let mut cmd = std::process::Command::new("xcrun");
                    cmd.args([
                        "--sdk",
                        "iphonesimulator",
                        "swiftc",
                        "-sdk",
                        sdk,
                        "-target",
                        "arm64-apple-ios17.0-simulator",
                        "-swift-version",
                        "5",
                        "-warnings-as-errors",
                        "-typecheck",
                        "-I",
                    ])
                    .arg(&dir);
                    if separate {
                        cmd.arg("-I")
                            .arg(dir.join("HostSDK/ExactBackgroundAdapter"));
                    }
                    let out = cmd
                        .arg("-import-objc-header")
                        .arg(&bridge)
                        .arg(root().join("apple/background/BackgroundHost.swift"))
                        .arg(&file)
                        .output()
                        .expect("invoke xcrun swiftc");
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let _ = fs::remove_dir_all(&dir);
                    assert!(
                        out.status.success() && !stderr.contains("warning:"),
                        "emitted background hook (separate={separate}) failed iOS Simulator Swift typecheck:\n{stderr}"
                    );
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    });
}

#[cfg(target_os = "macos")]
#[test]
fn background_host_decoder_and_host_idempotence_refuse_fail_open_seed() {
    let dir = std::env::temp_dir().join(format!("exact-bg-host-probe-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let mut full_manifest = contract::Manifest::default();
    full_manifest.json = serde_json::json!({
        "background_tasks": [
            { "id": "refresh.a", "kind": "refresh", "handler": "refreshVehicle" },
            { "id": "refresh.b", "kind": "refresh", "handler": "refreshWeather", "constraints": { "network": "any" } },
            { "id": "proc.plain", "kind": "processing", "handler": "drainOutbox", "constraints": { "network": "any" } },
            { "id": "proc.net", "kind": "processing", "handler": "drainOutbox", "constraints": { "network": "connected" } },
            { "id": "proc.unmetered", "kind": "processing", "handler": "drainOutbox", "constraints": { "network": "unmetered" } },
            { "id": "proc.power", "kind": "processing", "handler": "drainOutbox", "constraints": { "network": "any", "ios": { "requiresExternalPower": true } } },
            { "id": "proc.both", "kind": "processing", "handler": "drainOutbox", "constraints": { "network": "connected", "ios": { "requiresExternalPower": true } } }
        ]
    });
    let stamped_a = background_tasks_from_manifest("com.example.a", &full_manifest).unwrap();
    let stamped_b = background_tasks_from_manifest("com.example.b", &full_manifest).unwrap();
    let slots_a: Vec<String> = exact_apple_stamp::plist::ios_background_slots(&stamped_a)
        .into_iter()
        .map(|s| s.identifier)
        .collect();
    let slots_b: Vec<String> = exact_apple_stamp::plist::ios_background_slots(&stamped_b)
        .into_iter()
        .map(|s| s.identifier)
        .collect();
    let swift_tasks = format_task_entries(&stamped_a);
    let expected_a_pairs = stamped_a
        .iter()
        .map(|t| format!("({:?}, {:?})", t.id, t.slot_identifier))
        .collect::<Vec<_>>()
        .join(", ");
    let expected_slots_a = slots_a
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let expected_slots_b = slots_b
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let expected_suffixes = stamped_a
        .iter()
        .map(|t| {
            format!(
                "{:?}",
                physical_slot_suffix(t.processing, t.requires_network, t.requires_external_power)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let plist_items = slots_a
        .iter()
        .chain(std::iter::once(&"com.vendor.sdk.sync".to_string()))
        .map(|s| format!("    <string>{s}</string>"))
        .collect::<Vec<_>>()
        .join("\n");
    let info_plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
           <key>CFBundleIdentifier</key><string>com.example.b</string>\n\
           <key>BGTaskSchedulerPermittedIdentifiers</key><array>\n\
         {plist_items}\n\
           </array>\n\
         </dict></plist>\n"
    );
    let info_plist_path = dir.join("Info.plist");
    fs::write(&info_plist_path, &info_plist).unwrap();

    let host_src = fs::read_to_string(root().join("apple/background/BackgroundHost.swift"))
        .expect("read BackgroundHost.swift");
    let store_src = fs::read_to_string(
        root().join("modules/packages/background/swift/ExactBackgroundStore.swift"),
    )
    .expect("read ExactBackgroundStore.swift")
    .replace("import BackgroundTasks\n", "")
    .replace("import ExactModules\n", "");
    let support = r#"
import Foundation
public final class BGTask: @unchecked Sendable { public var expirationHandler: (() -> Void)?; public func setTaskCompleted(success: Bool) {} }
public class BGTaskRequest: @unchecked Sendable { public let identifier: String; public var earliestBeginDate: Date?; public init(identifier: String) { self.identifier = identifier } }
public final class BGAppRefreshTaskRequest: BGTaskRequest, @unchecked Sendable {}
public final class BGProcessingTaskRequest: BGTaskRequest, @unchecked Sendable { public var requiresNetworkConnectivity = false; public var requiresExternalPower = false }
public final class BGTaskScheduler: @unchecked Sendable {
  public static let shared = BGTaskScheduler()
  public var registered: [String] = []
  public var refused: [String] = []
  public func submit(_ taskRequest: BGTaskRequest) throws {}
  public func cancel(taskRequestWithIdentifier identifier: String) {}
  public func register(forTaskWithIdentifier id: String, using _: DispatchQueue?, launchHandler _: @escaping (BGTask) -> Void) -> Bool {
    let permitted = Set((Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String]) ?? [])
    guard permitted.contains(id) else { refused.append(id); return false }
    registered.append(id); return true
  }
}
public enum ModuleCallError: Error { case invalidArgument(field: String, detail: String) }
public final class ExactBackgroundWakeAuthority: Sendable {
  public let taskId = "refresh.a", accountId = "acct", accountPartitionEpoch: UInt64 = 1, registrationToken = "tok"
  private let ok: Bool
  public init(ok: Bool) { self.ok = ok }
  public func isCurrent() -> Bool { ok }
  public func claim<T>(_ work: () throws -> T) rethrows -> T? { ok ? try work() : nil }
}
public final class ExactBackgroundCoordinator: @unchecked Sendable {
  public let bundleId: String
  public let declarations: [ExactBackgroundTaskDeclaration]
  let catalog: ExactBackgroundSlotCatalog
  public init(store: ExactBackgroundFileRegistrationStore, scheduler: BGTaskScheduler, bundleId: String, declarations: [ExactBackgroundTaskDeclaration], strictDeclarations: Bool? = nil) {
    self.bundleId = bundleId; self.declarations = declarations
    self.catalog = ExactBackgroundSlotCatalog(bundleId: bundleId, declarations: declarations, strictDeclarations: strictDeclarations)
  }
  public func registerDeclaredSlots(using register: (String, @escaping @Sendable (BGTask) -> Void) -> Bool, reconcile _: Bool = true, handler _: @escaping @Sendable (String) -> (any ExactBackgroundTaskHandler)?) -> Bool {
    catalog.allDeclaredSlots().allSatisfy { register($0, { _ in }) }
  }
  public func reconcilePendingSlots(onlySlots _: Set<String>? = nil) {}
}
public final class AppDelegate: NSObject {}
"#;
    let probe = format!(
        r#"
import Foundation
@main struct Probe {{
  @MainActor static func main() {{
    func check(_ cond: Bool, _ msg: String) {{ if !cond {{ fputs("FAIL: \(msg)\n", stderr); exit(1) }} }}
    let cases: [([UInt8], ExactBackgroundHandlerOutcome, String)] = [
      ([3], .done, "unit"), ([1, 1], .done, "bool true"), ([1, 0], .retry, "bool false"),
      ([2, 4, 0, 0, 0] + Array("done".utf8), .done, "string done"),
      ([2, 5, 0, 0, 0] + Array("retry".utf8), .retry, "string retry"),
      ([2, 2, 0, 0, 0] + Array("ok".utf8), .retry, "unknown string"),
      ([], .retry, "empty"), ([3, 0], .retry, "unit trailing"), ([1, 1, 0], .retry, "bool trailing"),
      ([1, 2], .retry, "non-boolean"), ([1], .retry, "truncated bool"),
      ([2, 4, 0, 0, 0, 100], .retry, "truncated string"),
      ([2, 4, 0, 0, 0] + Array("done".utf8) + [0], .retry, "string trailing"),
      ([0, 0, 0, 0, 0, 0, 0, 0, 0], .retry, "number must be retry"),
      ([4], .retry, "none"), ([5, 1, 0], .retry, "some(false)"),
      ([6, 1, 0, 0, 0, 1, 0], .retry, "list"), ([7, 0, 0, 0, 0], .retry, "record"),
      ([9], .retry, "tag 9"), ([255], .retry, "tag 255"),
    ]
    for (bytes, want, msg) in cases {{ check(exactDecodeBackgroundReply(Data(bytes)) == want, msg) }}

    let suffixes = [{expected_suffixes}]
    let slotsA = [{expected_slots_a}]
    let slotsB = [{expected_slots_b}]
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA), liveBundleId: "com.example.a") == "com.example.a", "matching live prefix")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsB), liveBundleId: "com.example.b") == "com.example.b", "resigned both keys")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA), liveBundleId: "com.example.b") == "com.example.a", "bundle-id-only resign")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA + ["com.vendor.sdk.sync"]), liveBundleId: "com.example.a") == "com.example.a", "extra third-party sdk slot with live prefix")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA + ["com.vendor.sdk.sync"]), liveBundleId: "com.example.b") == "com.example.a", "resigned app with third-party sdk slot")
    check(exactResolveBackgroundSlotPrefix(suffixes: ["refresh", "processing"], permitted: Set(["com.example.b.refresh", "com.example.c.processing"]), liveBundleId: "com.example.b") == "com.example.b", "inconsistent list keeps live prefix")
    check(exactResolveBackgroundSlotPrefix(suffixes: ["refresh"], permitted: Set(["com.example.a.refresh", "com.example.c.refresh"]), liveBundleId: "com.example.b") == "com.example.b", "ambiguous alternate prefix refused")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA), liveBundleId: nil) == "com.example.a", "nil bundle id with unambiguous permitted list")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: Set(slotsA), liveBundleId: "") == "com.example.a", "empty bundle id with unambiguous permitted list")
    check(exactResolveBackgroundSlotPrefix(suffixes: suffixes, permitted: nil, liveBundleId: nil) == "exact.app", "nil bundle id and nil permitted list")
    check(exactResolveBackgroundSlotPrefix(suffixes: ["refresh"], permitted: Set([".refresh"]), liveBundleId: "com.example.b") == "com.example.b", "empty candidate prefix refused")

    let app = AppDelegate()
    let tasks = [{swift_tasks}]
    let host1 = exactStartBackgroundHost(app, tasks: tasks, invokeHandler: {{ name, _ in name == "refreshVehicle" ? .done : .retry }})
    let host2 = exactStartBackgroundHost(app, tasks: tasks, invokeHandler: {{ _, _ in .retry }})
    check(Bundle.main.bundleIdentifier == "com.example.b", "embedded test plist must set live bundle id")
    check(host1 === host2, "host start was not idempotent")
    check(host1.coordinator.bundleId == "com.example.a", "host must resolve alternate prefix from embedded Info.plist")
    check(BGTaskScheduler.shared.refused.isEmpty && BGTaskScheduler.shared.registered == slotsA, "registered slots must match stamped A slots and exclude sdk entry")
    let expectedA: [(String, String)] = [{expected_a_pairs}]
    check(host1.coordinator.declarations.count == expectedA.count, "declaration count mismatch")
    for (decl, pair) in zip(host1.coordinator.declarations, expectedA) {{
      check(decl.id == pair.0, "declaration order mismatch")
      check(decl.slotIdentifier == pair.1, "explicit slot identifier mismatch for \(decl.id)")
      let derived = ExactBackgroundTaskDeclaration(id: decl.id, kind: decl.kind, handler: decl.handler, constraints: decl.constraints).physicalSlotIdentifier(bundleId: "com.example.a")
      check(derived == pair.1, "rust-swift suffix parity mismatch for \(decl.id): \(derived) != \(pair.1)")
    }}
    let h = host1.handler(for: "refresh.a")!
    check(h.run(context: ExactBackgroundWakeContext(authority: ExactBackgroundWakeAuthority(ok: false))) == .retry, "unauthorized context ran handler")
    check(h.run(context: ExactBackgroundWakeContext(authority: ExactBackgroundWakeAuthority(ok: true))) == .done, "authorized context did not return done")
    print("HOST_PROBE_OK")
  }}
}}
"#
    );
    let store_path = dir.join("ExactBackgroundStore.swift");
    fs::write(&store_path, &store_src).unwrap();
    let run_variant = |tag: &str, body: &str| -> std::result::Result<(), String> {
        let adapted = body
            .replace("import BackgroundTasks\n", "")
            .replace("import ExactBackgroundAdapter\n", "")
            .replace("import ExactModules\n", "")
            .replace("import UIKit\n", "");
        let host_path = dir.join(format!("Host_{tag}.swift"));
        let support_path = dir.join(format!("Support_{tag}.swift"));
        let probe_path = dir.join(format!("Probe_{tag}.swift"));
        let bin = dir.join(format!("bin_{tag}"));
        fs::write(&host_path, adapted).unwrap();
        fs::write(&support_path, support).unwrap();
        fs::write(&probe_path, &probe).unwrap();
        let comp = std::process::Command::new("swiftc")
            .args([
                "-swift-version",
                "5",
                "-warnings-as-errors",
                "-Xlinker",
                "-sectcreate",
                "-Xlinker",
                "__TEXT",
                "-Xlinker",
                "__info_plist",
                "-Xlinker",
            ])
            .arg(&info_plist_path)
            .arg("-o")
            .arg(&bin)
            .arg(&support_path)
            .arg(&store_path)
            .arg(&host_path)
            .arg(&probe_path)
            .output()
            .unwrap();
        if !comp.status.success() {
            return Err(format!(
                "compile {tag} failed:\n{}",
                String::from_utf8_lossy(&comp.stderr)
            ));
        }
        let run = std::process::Command::new(&bin).output().unwrap();
        if run.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&run.stderr).to_string())
        }
    };
    let seeded_fail_open = host_src.replacen(
        "default:\n    return .retry",
        "default:\n    return .done",
        1,
    );
    let seeded_plist_key = host_src.replacen(
        "\"BGTaskSchedulerPermittedIdentifiers\"",
        "\"BGTaskSchedulerPermittedId\"",
        1,
    );
    let seeded_ignore_resign = host_src.replacen(
        "if matches.count == 1, let matched = matches.first { return matched }",
        "if matches.count == 99, let matched = matches.first { return matched }",
        1,
    );
    assert_ne!(seeded_fail_open, host_src);
    assert_ne!(seeded_plist_key, host_src);
    assert_ne!(seeded_ignore_resign, host_src);
    let (baseline_res, fail_open_res, plist_key_res, resign_res) = std::thread::scope(|scope| {
        let base = scope.spawn(|| run_variant("baseline", &host_src));
        let seed1 = scope.spawn(|| run_variant("seed_fail_open", &seeded_fail_open));
        let seed2 = scope.spawn(|| run_variant("seed_plist_key", &seeded_plist_key));
        let seed3 = scope.spawn(|| run_variant("seed_ignore_resign", &seeded_ignore_resign));
        (
            base.join().unwrap(),
            seed1.join().unwrap(),
            seed2.join().unwrap(),
            seed3.join().unwrap(),
        )
    });
    baseline_res.expect("BackgroundHost baseline probe must pass");
    let fail_open_err = fail_open_res.expect_err("fail-open decoder seed must be refused");
    assert!(
        fail_open_err.contains("number must be retry"),
        "{fail_open_err}"
    );
    let plist_key_err = plist_key_res.expect_err("misspelled plist key seed must be refused");
    assert!(
        plist_key_err.contains("embedded Info.plist"),
        "{plist_key_err}"
    );
    let resign_err = resign_res.expect_err("ignored-resign seed must be refused");
    assert!(resign_err.contains("bundle-id-only resign"), "{resign_err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn background_tasks_select_on_per_app_standalone_products_and_refuse_shared_or_non_standalone() {
    use crate::build::core_product::{Own, Selected};
    use crate::build::BuildAction;

    let plain = contract::compile("component App:\n  view:\n    text \"Hi\"\n").unwrap();
    let manifest = serde_json::json!({
        "background_tasks": [{ "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" }]
    });
    for action in [
        BuildAction::Link,
        BuildAction::LinkOwn(Own::Core),
        BuildAction::LinkOwn(Own::Tier2),
    ] {
        let mut sel = Selected::of(&action);
        sel.select_app_providers(&plain, &manifest, true).unwrap();
        assert!(sel.background_tasks);
    }

    for (action, standalone) in [
        (BuildAction::LinkOwn(Own::Core), false),
        (BuildAction::LinkOwn(Own::DynamicCore), true),
        (BuildAction::LinkOwn(Own::Seed), true),
    ] {
        let mut sel = Selected::of(&action);
        let err = sel
            .select_app_providers(&plain, &manifest, standalone)
            .unwrap_err();
        assert!(err.contains("per-app standalone"), "{err}");
    }

    let mut plain_sel = Selected::of(&BuildAction::LinkOwn(Own::Core));
    plain_sel
        .select_app_providers(&plain, &serde_json::Value::Null, true)
        .unwrap();
    assert!(!plain_sel.background_tasks);
}

#[test]
fn invalid_duplicate_unsupported_or_unlinked_handlers_are_refused() {
    let plan = sample_plan();
    let valid_ibc = valid_sample_ibc();
    let make = |json: serde_json::Value| {
        let mut m = contract::Manifest::default();
        m.json = json;
        m
    };
    let check_err = |json: serde_json::Value, ibc: Option<&[u8]>, delivery: bool, needle: &str| {
        let err = prepare("com.example.dash", &make(json), &plan, ibc, delivery)
            .unwrap_err()
            .to_string();
        assert!(err.contains(needle), "expected {needle:?} in {err:?}");
    };

    check_err(
        serde_json::json!({ "background_tasks": [{ "id": "bad id", "kind": "refresh", "handler": "refreshVehicle" }] }),
        Some(&valid_ibc),
        false,
        "ASCII labels",
    );
    check_err(
        serde_json::json!({
            "background_tasks": [
                { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
                { "id": "vehicle", "kind": "refresh", "handler": "refreshWeather" }
            ]
        }),
        Some(&valid_ibc),
        false,
        "duplicate background task id",
    );
    check_err(
        serde_json::json!({
            "background_tasks": [{
                "id": "vehicle",
                "kind": "refresh",
                "handler": "refreshVehicle",
                "constraints": { "ios": { "requiresExternalPower": true } }
            }]
        }),
        Some(&valid_ibc),
        false,
        "requiresExternalPower",
    );

    let valid = serde_json::json!({
        "background_tasks": [{ "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" }]
    });
    check_err(valid.clone(), None, false, "bundled app bytecode");
    check_err(valid.clone(), Some(&[]), false, "export verification");
    check_err(
        valid.clone(),
        Some(b"not-valid-ibc"),
        false,
        "export verification",
    );
    let missing_export_ibc = sample_ibc("export function otherFn() { return true; }");
    check_err(
        valid.clone(),
        Some(&missing_export_ibc),
        false,
        "export verification",
    );
    check_err(valid, Some(&valid_ibc), true, "over-the-air delivery");
    check_err(
        serde_json::json!({ "background_tasks": [{ "id": "v", "kind": "refresh", "handler": "notDeclared" }] }),
        Some(&valid_ibc),
        false,
        "not a declared Contract app source",
    );
    check_err(
        serde_json::json!({ "background_tasks": [{ "id": "v", "kind": "refresh", "handler": "withParam" }] }),
        Some(&valid_ibc),
        false,
        "parameter",
    );
    check_err(
        serde_json::json!({ "background_tasks": [{ "id": "v", "kind": "refresh", "handler": "returnsRecord" }] }),
        Some(&valid_ibc),
        false,
        "Record",
    );
}
