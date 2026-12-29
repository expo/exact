//! `exact press android` over an `adb` that answers as a device does.
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// A secondary task beside the app in front.
const FRONT: &str = "  mResumedActivity: ActivityRecord{1c7f0 u0 com.example.other/.Main t7}
  topResumedActivity=ActivityRecord{9a6e51f u0 org.example.my_app/exact.android.ExactActivity t12}
  ResumedActivity: ActivityRecord{9a6e51f u0 org.example.my_app/exact.android.ExactActivity t12}
";

fn exact(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_exact"));
    command.current_dir(root);
    command
}

fn press(mut command: Command, words: &[&str]) -> Value {
    let command = command.args(["press", "android"]).args(words).arg("--json");
    serde_json::from_slice(&command.output().unwrap().stdout).unwrap()
}

fn assert_refused(reply: &Value, id: &str, why: &str) {
    let finding = &reply["findings"][0];
    assert_eq!(finding["id"], id, "{reply}");
    let message = finding["message"].as_str().unwrap();
    assert!(message.contains(why), "{reply}");
}

#[test]
fn press_android_runs_an_action_in_the_app_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"org.example.my-app","name":"Quantity"}}"#,
    );
    write(
        "app.contract",
        "component App:\n  view:\n    text \"Quantity\"\n",
    );
    std::fs::create_dir(root.join("platform-tools")).unwrap();
    // The device's shell splits the line that `adb shell` sends.
    let adb = "#!/bin/sh\nd=$(dirname \"$0\")/..\n[ \"$1\" = shell ] || exit 9\n[ ! -f \"$d/offline\" ] || { echo 'adb: no devices/emulators found' >&2; exit 1; }\nif [ \"$2\" = 'dumpsys activity activities' ]; then cat \"$d/front\"; exit; fi\n: > \"$d/asked\"\ndumpsys() {\n  [ \"$2\" = \"$(cat \"$d/id\")\" ] || { echo \"No activities match: $2\"; return; }\n  printf '%s\\n' dumpsys \"$@\" >> \"$d/asked\"\n  cat \"$d/answer\"\n}\neval \"$2\"\n";
    write("platform-tools/adb", adb);
    let executable = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(root.join("platform-tools/adb"), executable).unwrap();

    write("front", FRONT);
    write("id", "9a6e51f");
    let answer = |text: &str| {
        write(
            "answer",
            &format!("ACTIVITY x\n    ExactSession: scrollWakes=0 revision=7\n{text}"),
        )
    };
    answer("  press done\n");
    let press = |words: &[&str]| {
        let mut command = exact(root);
        command.env("ANDROID_HOME", root);
        press(command, words)
    };
    let done = press(&["qty", "--action", r#"It's $HOME "one""#]);
    assert_eq!(done["verdict"], "pass", "{done}");
    assert_eq!(
        done["result"],
        json!({"package": "org.example.my_app", "through": "platform"})
    );
    let asked = || std::fs::read_to_string(root.join("asked")).unwrap();
    assert_eq!(
        asked(),
        "dumpsys\nactivity\n9a6e51f\npress\nqty\nIt's $HOME \"one\"\n"
    );
    assert_eq!(press(&["qty"])["verdict"], "pass");
    assert_eq!(asked(), "dumpsys\nactivity\n9a6e51f\npress\nqty\n");
    // Android 17 writes the id in decimal. An older one can have an id without a letter.
    for (written, id) in [("161932575", "9a6e51f"), ("1932575", "1932575")] {
        write("front", &FRONT.replace("9a6e51f", written));
        write("id", id);
        assert_eq!(press(&["qty"])["verdict"], "pass", "{written}");
        assert_eq!(asked(), format!("dumpsys\nactivity\n{id}\npress\nqty\n"));
    }
    write("front", FRONT);
    write("id", "9a6e51f");

    let refused = |words: &[&str], id, why| assert_refused(&press(words), id, why);
    let zero = ["qty", "--action", "Zero"];
    for (line, id, why) in [
        (
            "  press unoffered\n  press-detail Reset quantity\n  press-detail Break\n",
            "session.refused",
            r#""qty" offers no action "Zero". It offers "Reset quantity", "Break""#,
        ),
        (
            "  press unoffered\n",
            "session.refused",
            "It offers none now",
        ),
        (
            "  press disabled\n",
            "session.refused",
            r#""qty" does not offer "Zero" now, because the button of that action is disabled"#,
        ),
        (
            "  press refused\n  press-detail NonFiniteValue\n",
            "session.refused",
            r#""qty" action "Zero" was refused: NonFiniteValue"#,
        ),
        (
            "  press background\n",
            "session.not-running",
            "no longer in front",
        ),
        ("  press missing\n", "session.no-target", "`qty`"),
        (
            "  press hidden\n",
            "session.refused",
            "no screen reader reaches",
        ),
        (
            "  element [0,0][9,9] testId=\"qty\" text=\"3\"\n",
            "session.refused",
            "Install a development build",
        ),
        (
            "    Failure while dumping the activity: java.io.IOException: Timeout\n",
            "session.refused",
            "did not answer the press of \"qty\" in time",
        ),
    ] {
        answer(line);
        refused(&zero, id, why);
    }
    write(
        "answer",
        "  press done\n    ExactSession: scrollWakes=0 revision=7\n  press disabled\n",
    );
    refused(&zero, "session.refused", "disabled");
    for missing in ["", "DUMP TIMEOUT: activity", "  press done\n"] {
        write("answer", missing);
        let reply = press(&zero);
        assert_refused(&reply, "session.refused", "before you press again");
        assert_eq!(reply["findings"][0]["lost"], "The press may still run.");
    }

    answer("  press done\n");
    let ours = "ActivityRecord{9a6e51f u0 org.example.my_app/.Main t12}";
    write("front", &format!("  mResumedActivity: {ours}"));
    assert_eq!(press(&zero)["verdict"], "pass");
    let other = "topResumedActivity=ActivityRecord{e7 u0 com.example.other/.Main t7}";
    for label in [
        "mLastResumedActivity",
        "mResumedActivity",
        "ResumedActivity",
    ] {
        write("front", &format!("  {label}: {ours}\n  {other}"));
        refused(&zero, "session.not-running", "is not in front");
    }
    write("front", &format!("{FRONT}  {other}"));
    refused(&zero, "session.not-running", "is not in front");
    write("front", FRONT.lines().next().unwrap());
    refused(
        &zero,
        "session.not-running",
        "org.example.my_app is not in front",
    );
    write("offline", "");
    refused(&zero, "session.refused", "no devices/emulators found");
}

#[test]
#[ignore = "builds a development APK and runs actions on the Android device that adb selects"]
fn seeded_android_element_actions_use_the_names_talkback_offers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"org.exact.elementactions","name":"Element actions"}}"#,
    )
    .unwrap();
    std::fs::write(
        root.join("app.contract"),
        include_str!("../fixtures/element-actions.contract"),
    )
    .unwrap();
    let ran = |command: &mut Command| {
        let output = command.output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let why = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{command:?}\n{text}\n{why}");
        text
    };
    let adb = |line: &[&str]| ran(Command::new("adb").args(line));
    ran(exact(root).args(["build", "android"]));
    let apk = root.join(".exact/build/android/app.apk");
    adb(&["install", "-r", apk.to_str().unwrap()]);
    let component = "org.exact.elementactions/exact.android.ExactActivity";
    adb(&["shell", "am", "start", "-W", "-S", "-n", component]);

    let screen = || adb(&["shell", "dumpsys", "activity", "org.exact.elementactions"]);
    let shows = |text: &str| {
        let limit = Instant::now() + Duration::from_secs(60);
        loop {
            let screen = screen();
            if screen.contains(text) {
                return;
            }
            assert!(Instant::now() < limit, "no {text} in {screen}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let action = |id: &str, name: &str| press(exact(root), &[id, "--action", name]);
    let refused = |id: &str, name: &str, why: &str| {
        assert_refused(&action(id, name), "session.refused", why);
    };
    let runs = |id: &str, name: &str, status: &str| {
        let reply = action(id, name);
        assert_eq!(reply["verdict"], "pass", "{reply}");
        shows(&format!(r#"testId="status" text="{status}""#));
    };
    let presses = |id: &str| {
        let reply = press(exact(root), &[id]);
        assert_eq!(reply["verdict"], "pass", "{reply}");
    };
    shows(r#"text="3::idle""#);
    presses("field");
    shows(r#"text="3::editing""#);
    // The seed is the caption of the button in place of its spoken name.
    refused(
        "qty",
        "Zero",
        r#""qty" offers no action "Zero". It offers "Reset quantity", "Break""#,
    );
    refused("qty", "Break", "NonFiniteValue");
    let missing = action("missing", "Reset quantity");
    assert_refused(&missing, "session.no-target", "missing");
    refused("hidden", "Reset quantity", "no screen reader reaches");
    runs("qty", "Reset quantity", "1:R:editing");
    refused(
        "qty",
        "Reset quantity",
        "because the button of that action is disabled",
    );
    runs("total", "Add", "1:RB:editing");
    runs("card", "Delete", "1:RBD:editing");

    presses("open");
    shows(r#"testId="title" text="Sheet""#);
    // The page behind the dialog takes nothing.
    refused("total", "Add", "no screen reader reaches");
    let field = press(exact(root), &["field"]);
    assert_refused(&field, "session.refused", "no screen reader reaches");
    refused("title", "More", r#"It offers "It's \"more\"""#);
    let more = action("title", r#"It's "more""#);
    assert_eq!(more["verdict"], "pass", "{more}");
    presses("close");
    shows(r#"testId="status" text="1:RBDB:"#);
    // The popover and the page both expose `total`. Only the front one offers Extra.
    presses("menu-open");
    shows(r#"testId="total" text="Subtotal""#);
    let extra = action("total", "Extra");
    assert_eq!(extra["verdict"], "pass", "{extra}");
    shows(r#"testId="status" text="1:RBDBB:"#);
    // The page beside a popover still takes one.
    let delete = action("card", "Delete");
    assert_eq!(delete["verdict"], "pass", "{delete}");
    shows(r#"testId="status" text="1:RBDBBD:"#);
    adb(&["uninstall", "org.exact.elementactions"]);
}
