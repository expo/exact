//! The iOS prompt and the app worker share one unlock (LLP 1172.009.000 D4).
use super::*;
use crate::build::{app_bytecode, swift_hooks::SwiftHooks, SessionArchive};
use crate::simulator::Simulator;
use exact_apple_stamp::plist::{render_info_plist, PlistOptions};

#[test]
#[ignore = "links the Apple session and runs an installed iOS simulator app"]
fn protected_secret_handoff() -> crate::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let path = |p: &Path| p.display().to_string();
    let opts = PlistOptions::minimal("dev.exact.secretprobe", "Unlock");
    let bundle = dir.join("Unlock.app");
    fs::create_dir(&bundle)?;
    fs::write(bundle.join("Info.plist"), render_info_plist(&opts))?;
    fs::write(
        dir.join("app.contract"),
        "component App:\n  resource result = probe() as shape string else empty()\n  view:\n    text result\n",
    )?;
    fs::write(
        dir.join("app.ts"),
        r#"import { read } from "exact:secrets"
export const grants = `secret.keep vault.key user-presence
secret.keep vault.held user-presence apple.accessible=whenUnlockedThisDeviceOnly hold=5m`
export async function probe() { return await read("vault.key") === null ? "empty" : "kept" }"#,
    )?;
    let (plan, map) = contract::compile_path_mapped(&dir.join("app.contract")).unwrap();
    let bytes = app_bytecode::resolve(dir, &plan, &map, false, false)?.unwrap();
    fs::write(bundle.join("hello.plan"), plan.encode())?;
    fs::write(bundle.join("app.ibc"), &bytes)?;

    let (packages, mut args) = local_auth("ios", dir)?;
    let (scene, _) = crate::build::scene_headers(false, false, true, true, false, false);
    fs::write(dir.join("Scene.h"), scene)?;
    let mut header = String::from("#include \"Session.h\"\n");
    let mut sources = Vec::new();
    SwiftHooks {
        ibex_carrier: true,
        secret_unlocks: crate::build::app_secrets(Some(&bytes)) && packages.local_auth(),
        ..Default::default()
    }
    .attach_optional_bridges(dir, true, &plan, false, &mut header, &mut sources);
    fs::write(dir.join("Bridge.h"), header)?;
    let archive = SessionArchive {
        ibex_carrier: true,
        app_secrets: true,
        ..Default::default()
    }
    .build("aarch64-apple-ios-sim", "rust-native", "session")?;
    let executable = bundle.join(&opts.executable_name);
    args.extend(strings(&[
        "-parse-as-library",
        "-module-name",
        &opts.module_name,
    ]));
    args.extend([
        "-I".into(),
        path(dir),
        "-I".into(),
        path(&root().join("apple/include")),
    ]);
    args.extend(["-import-objc-header".into(), path(&dir.join("Bridge.h"))]);
    sources.extend([
        root().join("apple/tool/tests/SecretUnlocksTest.swift"),
        archive,
    ]);
    args.extend(sources.iter().map(|s| path(s)));
    args.extend(strings(&[
        "-Xlinker",
        "-dead_strip",
        "-o",
        &path(&executable),
    ]));
    crate::run_swift(&args, dir)?;
    let app = crate::build::Product {
        bundle,
        executable,
        identifier: opts.bundle_id,
        executable_bytes: 0,
        bundle_bytes: 0,
        ledger: Default::default(),
    };
    let mut device = Simulator::named("secret-unlock")?;
    device.install(&app)?;
    let failures = device.launch_once(&app, "unlock.json", &[])?;
    assert_eq!(failures, serde_json::json!([]));
    Ok(())
}

fn local_auth(host: &str, dir: &Path) -> crate::Result<(Packages, Vec<String>)> {
    let package = root().join("modules/packages/local-auth");
    let packages = packages_for(&package.join("tests/unlock"), host);
    let mut args = build(host, &packages, dir);
    // Give the installed provider a controlled LAContext evaluation in this build only.
    let provider = fs::read_to_string(package.join("swift/LocalAuthProvider.swift"))?;
    fs::write(
        dir.join("Provider.swift"),
        provider.replace("private let session =", "var session ="),
    )?;
    for source in [
        dir.join("ExactLocalAuthBindings.swift"),
        package.join("swift/ExactLocalAuth.swift"),
        dir.join("Provider.swift"),
    ] {
        args.push(source.display().to_string());
    }
    Ok((packages, args))
}

#[test]
fn macos_refuses_secret_holds_before_evaluation() -> crate::Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let (_, mut args) = local_auth("macos", dir)?;
    fs::write(
        dir.join("Test.swift"),
        r#"import ExactAppModules
import ExactModules

@main struct Test {
  @MainActor static func main() async throws {
    let module = ExactLocalAuthModule(context: ExactModuleContext())
    module.session = ExactLocalAuthSession { _, _, _ in
      fatalError("a refused hold prompted")
    }
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .userGesture,
      userActivation: true, foreground: true)
    for secret in [nil, "vault.held"] {
      let args = ExactLocalAuth_AuthenticateArgs(
        reason: "Read", secret: secret, hold: .foreground)
      do {
        _ = try await module.authenticate(context: call, args: args)
        fatalError("accepted a hold")
      } catch ModuleCallError.invalidArgument(let field, _) where field == "hold" {}
    }
  }
}
"#,
    )?;
    args.extend(strings(&[
        "-parse-as-library",
        "-I",
        ".",
        "Test.swift",
        "-o",
        "test",
    ]));
    crate::run_swift_in(dir, &args, dir)?;
    crate::run(dir.join("test").to_str().unwrap(), &[])?;
    Ok(())
}
