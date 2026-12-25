//! A Swift writer saves a package from an Exact window (LLP 1115.002).
use super::*;
use std::os::unix::fs::MetadataExt;

/// Run one set of steps from `modules/check` and return the text and the identity of the audio.
fn run(executable: &Path, home: &Path, steps: &str, open: Option<&Path>) -> (String, u64) {
    let mut cmd = Command::new(executable);
    cmd.env("CFFIXED_USER_HOME", home)
        .env("LESSON_CHECK", steps);
    if let Some(path) = open {
        cmd.env("LESSON", path);
    }
    let status = run_probe_command(executable, &mut cmd);
    assert!(status.success(), "{steps}: {status}");
    let lesson = home.join("One.lesson");
    (
        fs::read_to_string(lesson.join("text.txt")).unwrap(),
        fs::metadata(lesson.join("media/audio.m4a")).unwrap().ino(),
    )
}

#[test]
#[ignore = "opens AppKit windows, types in them and saves packages"]
fn seeded_swift_document_keeps_every_edit() {
    let source = workspace_root().join("host/macos/tests/document");
    for worker in [false, true] {
        let name = if worker { "worker" } else { "main" };
        let out = workspace_root().join("target/macos-document").join(name);
        let temp = tempfile::tempdir().unwrap();
        let app = temp.path().join("app");
        copy_dir(&source, &app);
        if worker {
            let file = app.join("app.contract");
            let text = fs::read_to_string(&file).unwrap()
                + "      list virtualized=true width=\"20rem\" height=\"10rem\":\n        for i in range(80) key=i:\n          row height=40:\n            text `Row ${i}`\n";
            fs::write(file, text).unwrap();
        }
        let executable = build_app(&app, &release_in(out)).unwrap().executable;
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        let (text, audio) = run(&executable, &home, "save", None);
        assert_eq!(text, "ABC", "{name}");
        let lesson = home.join("One.lesson");
        let mut before = text;
        // Close and Quit follow a keystroke that Swift has not seen yet.
        for (steps, key) in [("close", "D"), ("quit", "E")] {
            let (text, same) = run(&executable, &home, steps, Some(&lesson));
            assert!(
                text.len() == before.len() + 1 && text.contains(key),
                "{name} {steps}: {text}"
            );
            assert_eq!(same, audio, "{name} {steps} rewrote the audio");
            before = text;
        }
        assert_eq!(run(&executable, &home, "untitled", None).0, before);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &to);
        } else {
            fs::copy(&path, to).unwrap();
        }
    }
}
