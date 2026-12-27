//! The host of an app's own surfaces, between a stand-in view, page and threads.
use super::*;

const HOST: &str = "app/src/main/java/exact/android/world/ExactSurfaceHost.kt";

/// A fault of the host that the test must refuse: its name, and a text to replace once.
const SEEDS: [(&str, &str, &str); 59] = [
    ("page_key", "!focused || !page.isFocused", "!page.isFocused"),
    ("back_touch", "page.predictiveBackTakes(event)", "false"),
    ("page_hears_all", "page.handleTouch(event, hit.scrolling())", "page.handleTouch(event, null)"),
    ("page_keeps_scroll", "    fun cancel() {\n        unwatch()\n", "    fun cancel() {\n"),
    ("pinch_keeps_scroll", "            unwatch()\n            pinch", "            pinch"),
    ("contact_returns", "        ended = true\n    }\n}", "    }\n}"),
    ("pause_keeps_contact", "        mounted?.view?.input?.cancel()\n        resumed", "        resumed"),
    ("covered_key", "        cancel()\n        releaseKeys()\n    }\n\n", "        cancel()\n    }\n\n"),
    ("press_keeps_key", "                releaseKeys()\n                return false", "                return false"),
    ("field_keeps_key", "if (!gained) surface?.input?.releaseKeys()", "Unit"),
    ("window_keeps_key", "            cancel()\n            releaseKeys()\n", "            cancel()\n"),
    ("released_twice", "        held.clear()\n", ""),
    ("index_as_id", "event.findPointerIndex(finger.id)", "0"),
    ("window_point", "x / page.density, y / page.density", "x, y"),
    ("scroll_keeps_contact", "if (page.draggingScroll)", "if (false)"),
    ("pinch_keeps_contact", "            pointers(MotionEvent.ACTION_CANCEL)\n", ""),
    ("repeated_text", "if (description == text) return", "Unit"),
    ("old_generation", "page.scene.nodes[row.node]?.let(::matches) == true", "page.scene.nodes[row.node] != null"),
    ("lost_reader", "surface.setReading(it)", "Unit"),
    ("no_scale", "canvas.scale(width / w, height / h)", "Unit"),
    ("failure_keeps_view", "                    unmount()\n", ""),
    ("cached_parent", "page.scene.markAncestors(row.node, ancestors)", "Unit"),
    ("old_parent", "ancestors.clear()", "Unit"),
    ("wrong_mount", " && node.generation == row.generation", ""),
    ("cached_frame", "        dirty()\n        super.", "        super."),
    ("no_size", "texture.layout(0, 0, w, h)", "Unit"),
    ("square", "if (corners != null) clipPath(corners)", "Unit"),
    ("no_clip", "if (!ready) canvas.clipRect(0f, 0f, 0f, 0f)", "Unit"),
    ("no_invalidation", "            invalidate()\n", ""),
    ("no_draw", "        texture.draw(canvas)", "        Unit"),
    ("stalled", "current.texture.draw(canvas)", "Unit"),
    ("no_limit", "w > limit || h > limit", "false"),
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
        "        if (report.waits) activity.owner.execute { hear(report) }\n",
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
        "never_ready",
        "if (mounted === next) next.view.ready = true",
        "Unit",
    ),
    (
        "old_picture",
        "if (mounted === next) next.view.ready = true",
        "page.surface?.ready = true",
    ),
    (
        "revive_after_failure",
        "                    ended = report\n",
        "",
    ),
    (
        "picture_after_unmount",
        "        page.surface = null\n        last",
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
            [
                "Access", "Android", "Clock", "Context", "Graphics", "Layout", "Log", "Surface",
                "View",
            ]
            .map(|n| doubles.join(format!("{n}.kt"))),
        );
    let sources = [
        hybrid.join(HOST),
        hybrid.join("app/src/main/java/exact/android/texture/TextureHolder.kt"),
        doubles.join("Host.kt"),
        doubles.join("SurfaceHostTest.kt"),
    ]
    .map(|path| {
        let source = fs::read_to_string(&path).unwrap();
        compile.arg(&path);
        (path, source)
    });
    for (name, from, to) in SEEDS {
        assert_eq!(
            sources[..2]
                .iter()
                .map(|(_, s)| s.matches(from).count())
                .sum::<usize>(),
            1,
            "{name}"
        );
        // Kotlin names the class of `main` after its file.
        let copies = stage.0.join(name);
        fs::create_dir(&copies).unwrap();
        for (index, (path, source)) in sources.iter().enumerate() {
            let package = format!("package exact.android.{name}\n");
            let mut seeded = source.replacen("package exact.android\n", &package, 1);
            if index < 2 {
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
