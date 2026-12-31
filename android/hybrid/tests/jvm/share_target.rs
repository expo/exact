//! What a share from another app opens, with stand-ins for the Android classes.
use super::*;

#[test]
#[ignore = "compiles the Android share target with kotlinc and runs ShareTargetTest on the JVM"]
fn a_share_opens_its_route_above_the_launcher_and_refuses_each_seed() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let root = repo_root().join("android/hybrid");
    let source = root.join("app/src/main/java/exact/android/share/ShareTarget.kt");
    let source = fs::read_to_string(source).unwrap();
    let stage =
        TempDir(std::env::temp_dir().join(format!("exact-share-target-{}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    for (seed, from, to) in [
        ("", "", ""),
        (
            "link",
            "LINK.matches(shared) -> shared\n",
            "false -> shared\n",
        ),
        ("recents", "arrayOf(launch, ", "arrayOf("),
        ("window", " or Intent.FLAG_ACTIVITY_CLEAR_TOP", ""),
    ] {
        let seeded = source.replacen(from, to, 1);
        assert!(seed.is_empty() || seeded != source, "{seed}");
        let file = stage.0.join("ShareTarget.kt");
        fs::write(&file, seeded).unwrap();
        let classes = stage.0.join(format!("classes-{seed}"));
        run_checked(
            kotlinc()
                .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
                .args([&stdlib, &file, &root.join("tests/jvm/share_target")])
                .arg("-d")
                .arg(&classes),
            "compile the share target",
        );
        let out = jdk
            .command("java")
            .arg("-cp")
            .arg(std::env::join_paths([&classes, &stdlib]).unwrap())
            .arg("exact.modules.exact_share.ShareTargetTestKt")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.success(), seed.is_empty(), "{seed}: {said}");
    }
}
