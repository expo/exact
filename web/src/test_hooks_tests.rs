use crate::{build, build_with_test_hooks, Build};

const HOOKS: [&str; 2] = ["__exactTest", "__exactSourceCall"];

/// Every byte of a publication, so a hook in any asset is found.
fn published(out: &std::path::Path) -> String {
    let mut text = String::new();
    let mut dirs = vec![out.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                text.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()));
            }
        }
    }
    text
}

/// The hooks reach only a development build that asks for them: a release
/// build and a plain development build of the same app carry none.
#[test]
fn test_hooks_reach_only_the_development_build_that_asks() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/web-fixture/data");
    for name in ["app.contract", "app.ts"] {
        std::fs::copy(fixture.join(name), app.join(name)).unwrap();
    }
    std::fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"org.exact.fixture.hooks","name":"Hooks"},"modules":["app-sources"]}"#,
    )
    .unwrap();
    let options = |out: &str, development| Build {
        app: app.clone(),
        out: temp.path().join(out),
        development,
        fragment: None,
    };
    let release = build(&options("release", false));
    assert_eq!(release.exit_code, 0, "{:?}", release.findings);
    let dev = build(&options("dev", true));
    assert_eq!(dev.exit_code, 0, "{:?}", dev.findings);
    let hooked = build_with_test_hooks(&options("hooked", true));
    assert_eq!(hooked.exit_code, 0, "{:?}", hooked.findings);
    for out in ["release", "dev"] {
        let text = published(&temp.path().join(out));
        for hook in HOOKS {
            assert!(!text.contains(hook), "{out} carries {hook}");
        }
    }
    let text = published(&temp.path().join("hooked"));
    for hook in HOOKS {
        assert!(text.contains(hook), "the hooked build lacks {hook}");
    }
    assert!(
        text.contains("\"answer\":[()=>resources[0]?.value"),
        "the reader lists the resource"
    );
    let refused = build_with_test_hooks(&options("refused", false));
    assert_eq!(refused.exit_code, 2, "a release build refuses the hooks");
    assert!(!temp.path().join("refused").exists());
}
