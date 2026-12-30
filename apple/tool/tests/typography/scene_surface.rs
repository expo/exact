use super::{compile_swift_with, repo_root};
use exact_apple_tool::simulator::Simulator;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const SCENE: &str = r#"type Size = {
  width: number,
  height: number,
}
component App:
  resource window = exactViewport() as shape Size
  state title = "The next train to the city leaves in ten minutes"
  action edit(value: string):
    title = value
  view:
    column padding=10 gap=4:
      text title
      input value=title change=edit width="100%" aria-label="Title"
      text `${window.width}`
"#;

/// Build the session with the engine that an app links.
fn session_archive(target: &str) -> String {
    let output = Command::new("cargo")
        .current_dir(repo_root())
        .args(["rustc", "--locked", "-p", "exact-apple-session", "--lib"])
        .args(["--release", "--crate-type", "staticlib"])
        .args(["--target", target])
        .arg("--message-format=json")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let messages = String::from_utf8(output.stdout).unwrap();
    let files = messages.split('"');
    let mut archives = files.filter(|file| file.ends_with("libexact_apple_session.a"));
    archives.next().expect("the session archive").to_owned()
}

fn fixture(dir: &Path) -> (PathBuf, PathBuf) {
    let apple = repo_root().join("apple");
    let plan = dir.join("scene.plan");
    fs::write(&plan, contract::compile(SCENE).unwrap().encode()).unwrap();
    fs::write(dir.join("Scene.h"), exact_scene::C_HEADER).unwrap();
    fs::copy(apple.join("include/Session.h"), dir.join("Session.h")).unwrap();
    let bridge = dir.join("Bridge.h");
    fs::write(
        &bridge,
        "#include \"Session.h\"\nvoid *exact_links_create(void);\n",
    )
    .unwrap();
    let inputs = dir.join("Inputs.swift");
    let empty = dir.join("empty.plan");
    let blank = contract::compile("component App:\n  view:\n    column\n").unwrap();
    fs::write(&empty, blank.encode()).unwrap();
    let font = repo_root().join("fonts/exchequer-mono/ExchequerMono-Regular.ttf");
    fs::write(
        &inputs,
        format!("let scenePlan = {plan:?}\nlet emptyPlan = {empty:?}\nlet fontFile = {font:?}\n"),
    )
    .unwrap();
    (bridge, inputs)
}

fn probes(dir: &Path, compile: impl Fn(&Path, &str) -> PathBuf) -> (PathBuf, PathBuf) {
    let surface = repo_root().join("apple/embedding/SceneSurface.swift");
    let bin = compile(&surface, "SceneSurface");
    let source = fs::read_to_string(&surface).unwrap();
    let silent = source.replace("    revision &+= 1\n", "");
    assert_ne!(source, silent);
    let seed = dir.join("Seed.swift");
    fs::write(&seed, silent).unwrap();
    let seeded = compile(&seed, "Silent");
    (bin, seeded)
}

#[test]
#[ignore = "links the session archive and places a SwiftUI view in an AppKit window"]
fn mac_scene_surface_measures_before_placement() {
    let tmp = tempfile::tempdir().unwrap();
    let (bridge, inputs) = fixture(tmp.path());
    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    let archive = session_archive(&target);
    let (bin, seeded) = probes(tmp.path(), |surface, name| {
        let bin = tmp.path().join(name);
        let status = Command::new("xcrun")
            .current_dir(repo_root().join("apple"))
            .args(["swiftc", "-import-objc-header"])
            .arg(&bridge)
            .arg(&inputs)
            .arg(surface)
            .arg("tool/tests/typography/MacSceneProbe.swift")
            .arg(&archive)
            .arg("-o")
            .arg(&bin)
            .status()
            .unwrap();
        assert!(status.success());
        bin
    });
    assert!(Command::new(bin).status().unwrap().success());
    let output = Command::new(seeded).output().unwrap();
    assert!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("No placement after font change"),
        "{output:?}"
    );
}

#[test]
#[ignore = "builds the session archive and measures a scene in SwiftUI on an iOS simulator"]
fn scene_surface_measures_before_placement() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let apple = repo_root().join("apple");
    let (bridge, inputs) = fixture(dir);
    let archive = session_archive("aarch64-apple-ios-sim");
    let compile = |surface: &Path, name: &str| {
        let bin = dir.join(name);
        let probe = apple.join("tool/tests/typography/SceneSurfaceProbe.swift");
        let files = [&bridge, &inputs, surface, &probe, archive.as_ref()];
        compile_swift_with(&[], &files, &bin);
        bin
    };
    let (bin, seeded) = probes(dir, compile);
    let sim =
        Simulator::fresh_named(&format!("f3-embed-measure-scene-{}", std::process::id())).unwrap();
    let output = sim.run_probe(&bin).unwrap();
    println!("{}", String::from_utf8_lossy(&output.stdout));
    assert!(output.status.success(), "{output:?}");
    let output = sim.run_probe(&seeded).unwrap();
    assert!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stdout)
                .contains("Failed one change for new content"),
        "{output:?}"
    );
}
