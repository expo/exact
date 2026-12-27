//! The host of an app's own surfaces, between a stand-in view, page and threads.
use super::*;

const HOST: &str = "app/src/main/java/exact/android/world/ExactSurfaceHost.kt";

/// A fault of the host that the test must refuse: its name, and a text to replace once.
const SEEDS: [(&str, &str, &str); 31] = [
    ("wrong_mount", "node.generation != current.row.generation", "false"),
    ("no_scroll", "view.y = page.y + top", "view.y = page.y"),
    ("no_clip", "y(box.top)", "top"),
    ("wrong_density", "val density = page.density", "val density = 1f"),
    (
        "changed_args",
        "            current.surface.setArgs(row.args)\n",
        "            Unit\n",
    ),
    (
        "first_args",
        "        next.surface.setArgs(row.args)\n",
        "",
    ),
    (
        "mounts_again",
        "if (current != null && row != null) {",
        "if (current != null && row != null && row.args.contentEquals(current.row.args)) {",
    ),
    ("generation", " && generation == other.generation", ""),
    (
        "args_after_posts",
        "activity.postOwnerResult { show(shown) }",
        "activity.postOwnerResult { activity.postOwnerResult { show(shown) } }",
    ),
    ("lost_text", "held = text\n", "held = null\n"),
    (
        "failure_first",
        "held ?: take()",
        "held ?: if (failure != null && !failed) null else take()",
    ),
    (
        "failure_again",
        "            failed = failed || why != null\n",
        "",
    ),
    (
        "no_retry",
        "        if (current.report.waits) activity.owner.execute { hear(current.report) }\n",
        "",
    ),
    (
        "no_retry_of_a_refusal",
        "        if (waiting.any { it.waits }) activity.owner.execute { waiting.forEach(::hear) }\n",
        "",
    ),
    (
        "endless_retry",
        "            activity.owner.execute { waiting = emptyList() }\n",
        "",
    ),
    ("no_drain", "        if (gave) activity.drainOwner()\n", ""),
    ("lives_on", "        last.surface.onDestroy()\n", ""),
    ("view_stays", "        root.removeView(last.view)\n", ""),
    (
        "second_is_silent",
        "            root.postDelayed(refuse, REFUSE_AFTER_MS)\n",
        "",
    ),
    (
        "refused_again",
        "waiting.find { it.row.isSame(row) } ?: SurfaceReport(row)",
        "SurfaceReport(row)",
    ),
    (
        "any_name",
        "mounted?.takeIf { it.row.name == name }",
        "mounted",
    ),
    ("silent_drop", "\"its earlier messages wait\"", "return"),
    ("after_the_end", "        if (destroyed) return\n", ""),
    (
        "no_start",
        "        if (started) next.surface.onStart()\n",
        "",
    ),
    (
        "no_stop",
        "        started = false\n        mounted?.surface?.onStop()\n",
        "        started = false\n",
    ),
    (
        "no_first_turn",
        "        activity.owner.execute { activity.sessionHandle.takeIf { it != 0L }?.let(::turned) }\n",
        "",
    ),
    (
        "early_turn",
        "        if (!::activity.isInitialized) return\n",
        "",
    ),
    (
        "ground_over_a_picture",
        "if (mounted === next) page.isOverSurface = true",
        "Unit",
    ),
    (
        "old_picture",
        "if (mounted === next) page.isOverSurface = true",
        "page.isOverSurface = true",
    ),
    (
        "no_ground_after_a_failure",
        "                page.isOverSurface = false\n",
        "",
    ),
    (
        "no_ground_after_an_unmount",
        "        page.isOverSurface = false\n        last",
        "        last",
    ),
];

/// Each seeded copy has a package of its own, so one compile holds them all.
#[test]
#[ignore = "compiles the host of an app's own surfaces with kotlinc and runs SurfaceHostTest on the JVM"]
fn an_app_surface_and_its_page_hear_each_other_in_order() {
    let jdk = tools::Jdk::resolve(&["java"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let sdk = tools::android_jar(36, true);
    let hybrid = repo_root().join("android/hybrid");
    let stage = TempDir(std::env::temp_dir().join(format!("exact-surface-{}", std::process::id())));
    fs::create_dir(&stage.0).unwrap();
    let doubles = hybrid.join("tests/jvm/surface");
    let mut compile = kotlinc();
    compile
        .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
        .arg(std::env::join_paths([&sdk, &stdlib]).unwrap())
        .args(
            ["Android", "Layout", "Log", "Surface", "View"]
                .map(|n| doubles.join(format!("{n}.kt"))),
        );
    let sources = [
        hybrid.join(HOST),
        doubles.join("Host.kt"),
        doubles.join("SurfaceHostTest.kt"),
    ]
    .map(|path| {
        let source = fs::read_to_string(&path).unwrap();
        compile.arg(&path);
        (path, source)
    });
    for (name, from, to) in SEEDS {
        assert_eq!(sources[0].1.matches(from).count(), 1, "{name}");
        // Kotlin names the class of `main` after its file.
        let copies = stage.0.join(name);
        fs::create_dir(&copies).unwrap();
        for (index, (path, source)) in sources.iter().enumerate() {
            let package = format!("package exact.android.{name}\n");
            let mut seeded = source.replacen("package exact.android\n", &package, 1);
            if index == 0 {
                seeded = seeded.replacen(from, to, 1);
            }
            let staged = copies.join(path.file_name().unwrap());
            fs::write(&staged, seeded).unwrap();
            compile.arg(staged);
        }
    }
    let jar = stage.0.join("surface.jar");
    run_checked(compile.arg("-d").arg(&jar), "kotlinc SurfaceHostTest");
    let run = |package: &str| {
        let mut java = jdk.command("java");
        java.arg("-cp")
            .arg(std::env::join_paths([&jar, &stdlib, &sdk]).unwrap())
            .arg(format!("{package}.SurfaceHostTestKt"));
        java
    };
    let output = run_checked(&mut run("exact.android"), "java SurfaceHostTest");
    assert!(output.contains("SurfaceHostTest passed"), "{output}");
    for (name, ..) in SEEDS {
        let output = run(&format!("exact.android.{name}")).output().unwrap();
        let why = tools::diagnostic(&output.stderr);
        // The stack of a refusal goes through the test's `main`.
        let refused = !output.status.success() && why.contains("SurfaceHostTestKt.main");
        assert!(refused, "{name} was not refused\n{why}");
    }
}
