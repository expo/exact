//! Send requests through the activity to the HTTP backend: with the account provider's answer, and
//! after the settings of the same action.
use super::*;

#[test]
#[ignore = "compiles the Android account and HTTP host with kotlinc"]
fn only_the_confirmed_bearer_reaches_its_origin() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let sdk = tools::android_jar(36, true);
    let root = repo_root().join("android");
    let host = root.join("hybrid/app/src/main/java/exact/android");
    let account = fs::read_to_string(root.join("tool/src/native_views/Account.kt")).unwrap();
    let replies = fs::read_to_string(host.join("OwnerReplies.kt")).unwrap();
    let settings = fs::read_to_string(host.join("settings/Settings.kt")).unwrap();
    let settled = &settings[settings.find("fun ExactActivity.settingsSaved").unwrap()
        ..settings.find("internal class SettingsNative").unwrap()];
    // Stand in for the browser, network and elapsed clock. Keep the exchange,
    // subject check, ticket settlement and dispatch in the same JVM.
    let login = &account[account.find("internal class Login").unwrap()
        ..account.find("private fun base64").unwrap()];
    let exchange = &account
        [account.find("private fun exchange").unwrap()..account.find("private fun read(").unwrap()];
    let dispatch = &replies[replies.find("fun ExactActivity.dispatchHttp").unwrap()..];
    let source = format!(
        "{}\n{login}private fun signIn(context: ExactModuleContext): Login? = exchange(\"code\")\n{exchange}}}\nprivate {settled}private {dispatch}",
        include_str!("AccountTest.kt")
    )
    .replace("internal class Account(", "private class Account(val provider: ExactModuleContext,")
    .replace("android.os.SystemClock.elapsedRealtime()", "provider.now");
    let seeds = [
        ("real", "", ""),
        (
            "settings first",
            " && priority == HTTP_PRIORITY_HIGH",
            " && false",
        ),
        ("substitution", "key to bearer", "key to value"),
        (
            "rewritten origin",
            "authorization(value.substring(1), url)",
            "authorization(value.substring(1), r.url)",
        ),
        (
            "unconfirmed token",
            "val subject = identity(",
            "login = Login(\"reader\", bearer, expires)\n            val subject = identity(",
        ),
        ("stale seal", "'\\u0001' in it.second", "false"),
        ("preload lookup", "picture || needsBearer", "picture"),
        ("literal placeholder", r#""{secret:" in it.second"#, "false"),
        ("wrong name", "if (name != secret) return null", ""),
        (
            "subject mismatch",
            "require(!record.has(key) || record.get(key) == sub)",
            "Unit",
        ),
        ("expired token", "now >= expires", "now > expires"),
        (
            "signed out",
            "ticket, Login(), \"signed_out\"",
            "ticket, null, \"signed_out\"",
        ),
    ];
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    let stage =
        TempDir(std::env::temp_dir().join(format!("exact-account-{}-{nanos}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    let jar = stage.0.join("account.jar");
    let mut compile = kotlinc();
    compile
        .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
        .arg(std::env::join_paths([&stdlib, &sdk]).unwrap())
        .arg(host.join("HttpTransport.kt"))
        .arg(host.join("PlatformHttpEngineBackend.kt"))
        .arg(host.join("ExactPreloadCache.kt"))
        .arg(host.join("ExlsReader.kt"));
    for (index, (case, from, to)) in seeds.iter().enumerate() {
        if index != 0 {
            assert_eq!(source.matches(from).count(), 1, "{case}");
        }
        let copy = source.replacen(from, to, 1).replace(
            "package exact.android.account",
            &format!("package exact.android.case{index}"),
        );
        let file = stage.0.join(format!("Case{index}.kt"));
        fs::write(&file, copy).unwrap();
        compile.arg(file);
    }
    run_checked(compile.arg("-d").arg(&jar), "kotlinc Account");
    for (index, (case, ..)) in seeds.iter().enumerate() {
        let out = jdk
            .command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&jar, &stdlib, &sdk]).unwrap())
            .arg(format!("exact.android.case{index}.Case{index}Kt"))
            .output()
            .unwrap();
        let error = tools::diagnostic(&out.stderr);
        assert_eq!(out.status.success(), index == 0, "{case}: {error}");
        if index != 0 {
            assert!(
                error.contains(&format!("IllegalStateException: {case}")),
                "{error}"
            );
        }
    }
}
