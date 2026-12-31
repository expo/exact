#[cfg(unix)]
#[test]
fn an_apk_is_signed_with_the_key_of_the_app_unless_it_is_a_development_build() {
    let checks = include_str!("../../kotlin.sh");
    let start = checks.find("require_signing_key() {").unwrap();
    let (check, _) = checks[start..].split_once("require_ndk()").unwrap();
    let package = include_str!("../../package-apk.sh");
    let start = package.find("share_key() {").unwrap();
    let (sign, _) = package[start..].split_once("echo \"[6/6]").unwrap();
    let probe = format!(
        r#"set -eu
{check}
development=$1 play_input=$2 stage=$3 storage=$3 build_tools=$3
PATH="$3:$PATH"
exec 3> /dev/null
require_signing_key
echo compiling
{sign}"#
    );
    let dir = tempfile::tempdir().unwrap();
    for (tool, body) in [
        (
            "java",
            r#"test "$EXACT_STORE_PASSWORD" != wrong && test "$EXACT_KEY_PASSWORD" != wrong"#,
        ),
        (
            "apksigner",
            r#"echo "apksigner $* ${EXACT_KEY_PASSWORD:-}""#,
        ),
    ] {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.path().join(tool);
        std::fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
    }
    std::fs::write(dir.path().join("debug.keystore"), "").unwrap();
    let run = |development: &str, play: &str, settings: &[(&str, &str)]| {
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &probe, "sh", development, play])
            .arg(dir.path())
            .env("XDG_CACHE_HOME", dir.path().join("cache"))
            .env_remove("EXACT_STORE_KEYSTORE")
            .env_remove("EXACT_STORE_ALIAS")
            .env_remove("EXACT_STORE_PASSWORD")
            .env_remove("EXACT_KEY_PASSWORD")
            .envs(settings.iter().copied())
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap());
        (output.status.code(), text.concat())
    };
    let key = [
        ("EXACT_STORE_KEYSTORE", "/keys/my app.p12"),
        ("EXACT_STORE_ALIAS", "release"),
        ("EXACT_STORE_PASSWORD", "open sesame"),
    ];
    let own = "--ks /keys/my app.p12 --ks-pass env:EXACT_STORE_PASSWORD --ks-key-alias release --key-pass env:EXACT_KEY_PASSWORD";
    let (code, text) = run("0", "", &key);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains(own) && text.ends_with(" open sesame\n"),
        "{text}"
    );
    let separate = [&key[..], &[("EXACT_KEY_PASSWORD", "own")]].concat();
    let (_, text) = run("0", "", &separate);
    assert!(text.contains(own) && text.ends_with(" own\n"), "{text}");

    let test = "debug.keystore --ks-pass pass:android --ks-key-alias exact --key-pass pass:android";
    for (development, play, settings) in [
        ("0", "", &[][..]),
        ("1", "", &key),
        ("1", "", &key[..1]),
        ("0", "play", &key[..1]),
    ] {
        let (code, text) = run(development, play, settings);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains(test), "{text}");
    }
    // A part of the settings or a wrong password stops the build before it compiles.
    let mut wrong = key;
    wrong[2].1 = "wrong";
    let wrong_key = [&key[..], &[("EXACT_KEY_PASSWORD", "wrong")]].concat();
    for (settings, reason) in [
        (
            &[("EXACT_KEY_PASSWORD", "own")][..],
            "or none of them for a test key",
        ),
        (&key[..1], "or none of them for a test key"),
        (&key[1..], "or none of them for a test key"),
        (
            &wrong_key[..],
            "Cannot use the key release in /keys/my app.p12",
        ),
        (&wrong, "Cannot use the key release in /keys/my app.p12"),
    ] {
        let (code, text) = run("0", "", settings);
        assert_eq!(code, Some(2), "{text}");
        assert!(
            text.contains(reason) && !text.contains("compiling"),
            "{text}"
        );
    }
}

/// Android refuses an update that another key signed, and a clone or worktree is only a folder.
#[cfg(unix)]
#[test]
fn a_new_checkout_signs_with_the_test_key_of_the_first_one() {
    use std::os::unix::fs::PermissionsExt;
    let package = include_str!("../../package-apk.sh");
    let start = package.find("share_key() {").unwrap();
    let (sign, _) = package[start..].split_once("echo \"[5/6]").unwrap();
    let probe = format!("set -eu\nown_key=0 stage=$1/stage storage=$1\nPATH=\"$2:$PATH\"\n{sign}");
    let dir = tempfile::tempdir().unwrap();
    let keytool = dir.path().join("keytool");
    // Each key that it makes is another one.
    let made = r#"#!/bin/sh
while [ "$1" != -keystore ]; do shift; done
echo made >> "$(dirname "$0")/count"
cat "$(dirname "$0")/count" > "$2"
"#;
    std::fs::write(&keytool, made).unwrap();
    std::fs::set_permissions(&keytool, PermissionsExt::from_mode(0o755)).unwrap();
    let key = |home: &str, checkout: &str| {
        let checkout = dir.path().join(checkout);
        std::fs::create_dir_all(checkout.join("stage")).unwrap();
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", &probe, "sh"])
            .args([&checkout, dir.path()])
            .env("XDG_CACHE_HOME", dir.path().join(home))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        std::fs::read_to_string(checkout.join("debug.keystore")).unwrap()
    };
    assert_eq!(key("home", "first"), "made\n");
    assert_eq!(key("home", "second"), "made\n");
    // A checkout from before the shared key keeps its own, which becomes the shared one.
    let old = dir.path().join("old");
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("debug.keystore"), "old").unwrap();
    assert_eq!(key("home", "old"), "old");
    assert_eq!(key("home", "third"), "made\n");
    assert_eq!(key("other", "old"), "old");
    assert_eq!(key("other", "fourth"), "old");
}
