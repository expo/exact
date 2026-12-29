use super::*;

#[test]
fn mac_store_installer_must_be_signed_by_the_app_team() {
    let bundle = Path::new("Notes.app");
    let identity = "3rd Party Mac Developer Installer: Example (ABC1234567)";
    let stage = |leaf: &str, team: &str| {
        stage_installer(bundle, identity, |cmd, _| {
            let mut out = Output {
                status: Default::default(),
                stdout: vec![],
                stderr: vec![],
            };
            let args: Vec<_> = cmd.get_args().collect();
            if cmd.get_program() == "/usr/bin/productbuild" {
                assert_eq!(
                    args,
                    [
                        "--component",
                        "Notes.app",
                        "/Applications",
                        "--sign",
                        identity,
                        "Notes.pkg"
                    ]
                );
            } else if cmd.get_program() == "/usr/sbin/pkgutil" {
                assert_eq!(args, ["--check-signature", "Notes.pkg"]);
                out.stdout =
                    format!("Certificate Chain:\n    1. {leaf}\n    2. {identity}\n").into_bytes();
            } else {
                assert_eq!(cmd.get_program(), "/usr/bin/codesign");
                assert_eq!(args.last().unwrap(), &bundle.as_os_str());
                out.stderr = format!("TeamIdentifier={team}\n").into_bytes();
            }
            Ok(out)
        })
    };
    let team = "ABC1234567";
    assert_eq!(stage(identity, team).unwrap(), Path::new("Notes.pkg"));
    stage("3rd Party Mac Developer Installer: ABC1234567", team).unwrap();
    assert!(stage(identity, "XYZ1234567").is_err());
    for leaf in [
        "3rd Party Mac Developer Installer: Example (XYZ1234567)",
        "Developer ID Installer: Example (ABC1234567)",
    ] {
        assert!(stage(leaf, team).is_err(), "{leaf}");
    }
}

#[test]
fn only_an_accepted_submission_with_an_id_can_be_stapled() {
    accepted(br#"{"status":"Accepted","id":"ticket"}"#).unwrap();
    for reply in [
        r#"{"status":"Invalid","id":"ticket"}"#,
        r#"{"status":"In Progress","id":"ticket"}"#,
        r#"{"status":"Accepted","id":""}"#,
        r#"{"status":"Accepted"}"#,
        "invalid JSON",
    ] {
        assert!(accepted(reply.as_bytes()).is_err(), "{reply}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn stalled_image_process_is_reaped() {
    let dir = tempfile::tempdir().unwrap();
    let result = run_disk_image(
        Command::new("/bin/sleep").arg("60"),
        dir.path(),
        Duration::ZERO,
    );
    assert!(result.unwrap_err().contains("timed out"));
}

#[test]
fn seeded_mac_relay_and_declared_helper_are_signed_before_their_app() {
    let dir = tempfile::tempdir().unwrap();
    let helpers = dir.path().join("Contents/Helpers");
    fs::create_dir_all(&helpers).unwrap();
    fs::write(helpers.join("exact-mcp"), "").unwrap();
    let frameworks = dir.path().join("Contents/Frameworks");
    fs::create_dir(&frameworks).unwrap();
    let library = frameworks.join("libswiftCompatibilitySpan.dylib");
    fs::write(&library, "").unwrap();
    let mut signed = Vec::new();
    let speech = helpers.join("speech");
    sign_bundle(dir.path(), "test", Some(&speech), None, None, |cmd, _| {
        let args: Vec<_> = cmd.get_args().map(Path::new).collect();
        if args[0] == Path::new("--force") {
            signed.push(args.last().unwrap().to_path_buf());
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(
        signed,
        [
            library,
            helpers.join("exact-mcp"),
            speech,
            dir.path().into()
        ]
    );
}

#[test]
fn seeded_macos_helper_signing_checks_both_signatures_before_publication() {
    let bundle = Path::new("Client.app");
    let helper = bundle.join("Contents/Helpers/speech");
    let mut calls = Vec::new();
    let mut record = |cmd: &mut Command, _: &str| {
        assert_eq!(cmd.get_program(), "/usr/bin/codesign");
        calls.push(
            cmd.get_args()
                .map(|arg| arg.to_str().unwrap().to_owned())
                .collect::<Vec<_>>(),
        );
        Ok(())
    };
    sign_bundle(
        bundle,
        "org.example.client",
        Some(&helper),
        Some("Identity"),
        Some(Path::new("capture.plist")),
        &mut record,
    )
    .unwrap();
    sign_bundle(bundle, "org.example.client", None, None, None, record).unwrap();
    let child = helper.to_str().unwrap();
    let app = bundle.to_str().unwrap();
    for call in &calls[..2] {
        assert_eq!(
            call[..5],
            ["--force", "--sign", "Identity", "--options", "runtime"]
        );
        assert_eq!(call[5], "--timestamp");
    }
    assert_eq!(
        calls[0][6..],
        ["--identifier", "org.example.client.helper", child]
    );
    assert_eq!(calls[1][6..], ["--entitlements", "capture.plist", app]);
    assert_eq!(calls[2], ["--verify", "--deep", "--strict", child]);
    assert_eq!(calls[3], ["--verify", "--deep", "--strict", app]);
    assert_eq!(calls[4], ["--force", "--sign", "-", app]);
    assert_eq!(calls[5], calls[3]);
    assert_eq!(calls.len(), 6);

    for fail in 1..=4 {
        let mut count = 0;
        let result = sign_bundle(
            bundle,
            "org.example.client",
            Some(&helper),
            None,
            None,
            |_, _| {
                count += 1;
                if count == fail {
                    Err("refused".into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(result, Err("refused".into()));
        assert_eq!(count, fail);
    }
}

#[test]
fn a_build_reports_the_directory_it_compiled_in() {
    let product = MacosProduct {
        bundle: "export/Hi.app".into(),
        executable: "export/Hi.app/Contents/MacOS/Hi".into(),
        identifier: "dev.example.hi".into(),
        catalogue: String::new(),
        piece: String::new(),
        no_std: false,
        signed: false,
        hardened_runtime: false,
        entitlements_path: None,
        dsym_archive: None,
        compiler_work: "app/.exact/build/macos/work".into(),
        executable_bytes: 0,
        bundle_bytes: 0,
        plan_digest: String::new(),
    };
    let mut result = serde_json::json!({});
    ReleaseOptions::default().record(&mut result, &product, None, "release");
    assert_eq!(result["bundle"], "export/Hi.app");
    assert_eq!(result["compiler_work"], "app/.exact/build/macos/work");
}

#[test]
fn submission_passes_exactly_one_credential_to_notarytool() {
    let key = |issuer| Notary::Key {
        path: "test.p8".into(),
        id: "ID".into(),
        issuer,
    };
    for (credential, args) in [
        (Notary::Profile("Local".into()), "--keychain-profile Local"),
        (key(None), "--key test.p8 --key-id ID"),
        (
            key(Some("UUID".into())),
            "--key test.p8 --key-id ID --issuer UUID",
        ),
    ] {
        credential.submit(Path::new("app.zip"), |cmd, _| {
            assert_eq!(cmd.get_program(), "/usr/bin/xcrun");
            let expected = format!(
                "notarytool submit app.zip {args} --wait --timeout 30m --output-format json"
            );
            assert!(cmd.get_args().eq(expected.split_whitespace()));
        });
    }
}

#[cfg(target_os = "macos")]
#[test]
fn failed_key_submission_keeps_tool_arguments_private() {
    let dir = tempfile::tempdir().unwrap();
    let key = Notary::Key {
        path: dir.path().join("private-key.p8"),
        id: "private-id".into(),
        issuer: None,
    };
    let error = notarize(&dir.path().join("missing.zip"), &key).unwrap_err();
    assert!(
        error.contains("submit for notarization") && !error.contains("private-"),
        "{error}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn nested_updater_signatures() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("Client.app");
    let framework = app.join("Contents/Frameworks/Kit.framework");
    let version = framework.join("Versions/A");
    let updater = version.join("Updater.app");
    let service = version.join("XPCServices/Download.xpc");
    let tool = version.join("Install");
    for (path, kind) in [
        (&app, "APPL"),
        (&framework, "FMWK"),
        (&updater, "APPL"),
        (&service, "XPC!"),
    ] {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let base = if kind == "FMWK" {
            version.join("Resources")
        } else {
            path.join("Contents")
        };
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join("Info.plist"),
            format!(
                r#"<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.example.{name}</string>
<key>CFBundleExecutable</key><string>{name}</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundlePackageType</key><string>{kind}</string></dict></plist>"#
            ),
        )
        .unwrap();
        if kind != "FMWK" {
            fs::create_dir_all(base.join("MacOS")).unwrap();
            fs::copy("/usr/bin/true", base.join("MacOS").join(name)).unwrap();
        }
    }
    checked(
        Command::new("xcrun")
            .args(["clang", "-dynamiclib", "-x", "c", "/dev/null", "-o"])
            .arg(version.join("Kit")),
        "build Kit",
    )
    .unwrap();
    symlink("A", framework.join("Versions/Current")).unwrap();
    for name in ["Kit", "Resources", "Install", "Updater.app", "XPCServices"] {
        symlink(format!("Versions/Current/{name}"), framework.join(name)).unwrap();
    }
    fs::copy("/usr/bin/true", &tool).unwrap();
    let plist = temp.path().join("download.plist");
    let key = "com.apple.security.network.client";
    fs::write(
        &plist,
        format!(r#"<plist version="1.0"><dict><key>{key}</key><true/></dict></plist>"#),
    )
    .unwrap();
    let sign = |target: &Path, extra: &[&str]| {
        checked(
            Command::new("/usr/bin/codesign")
                .args(["-fs", "-"])
                .args(extra)
                .arg(target),
            "seed signature",
        )
        .unwrap();
    };
    sign(&service, &["--entitlements", plist.to_str().unwrap()]);
    sign(&updater, &[]);
    sign(&framework, &[]);
    sign(&app, &[]);
    sign(&tool, &["--identifier", "org.example.install"]);
    assert!(verify(&app).is_err());
    let app_key = "com.apple.security.device.camera";
    fs::write(
        &plist,
        format!(r#"<plist version="1.0"><dict><key>{app_key}</key><true/></dict></plist>"#),
    )
    .unwrap();
    let build = || sign_app(&app, "org.example.Client", None, Some("-"), Some(&plist));
    build().unwrap();
    for path in [&app, &framework, &service, &updater, &tool] {
        let display = |args: &[&str]| {
            checked(
                Command::new("/usr/bin/codesign").args(args).arg(path),
                "read signature",
            )
            .unwrap()
        };
        let info = display(&["-dvv"]);
        assert!(
            String::from_utf8_lossy(&info.stderr).contains("runtime"),
            "{}",
            path.display()
        );
        let rights = display(&["-d", "--entitlements", "-"]);
        let xml = String::from_utf8_lossy(&rights.stdout);
        assert_eq!(xml.contains(key), path == &service);
        assert_eq!(xml.contains(app_key), path == &app);
    }
    symlink(temp.path(), version.join("escape")).unwrap();
    assert!(build().unwrap_err().contains("escape"));
}
