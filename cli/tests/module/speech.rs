//! The optional arguments of `local/speech-synthesis`.

use super::*;

#[test]
fn an_optional_enum_argument_takes_mixed_choices() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"example.cards","name":"Cards"}}"#,
    )
    .unwrap();
    let run = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(|s| s.to_string()).collect();
        exact_cli::run(&args, app)
    };
    let out = run(&["module", "install", "speech-synthesis"]);
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
    let entry = app.join("app.contract");
    let page = |value: &str| {
        format!(
            r#"use speak, SpeechUtteranceInfo from "local/speech-synthesis"
enum Mode = Auto | Manual
component Cards:
  state mode = Mode.Auto
  state enabled = true
  state policy: enum<"ambient", "voicePrompt">? = none
  mutation reading as shape SpeechUtteranceInfo
  action listen:
    send reading = speak(text="tea", lang="en-US", audioSession=({value}))
  view:
    button "Listen" press=listen
"#
        )
    };
    for (value, sent) in [
        (r#"enabled ? "ambient" : none"#, r#""ambient""#),
        (r#"enabled ? policy : "ambient""#, "none"),
        (
            r#"match mode { case Auto => "ambient", case Manual => none }"#,
            r#""ambient""#,
        ),
        (
            r#"match mode { case Auto => "ambient", case Manual => "voicePrompt" }"#,
            r#""ambient""#,
        ),
        (r#"policy ?? "ambient""#, r#""ambient""#),
    ] {
        fs::write(&entry, page(value)).unwrap();
        fs::write(
            app.join("app.test.contract"),
            format!(
                r#"test "policy":
  answer call "speak" with {{"id": "a"}}
  tap "Listen"
  clock settle
  expect sent speak.0.audioSession == {sent}
"#
            ),
        )
        .unwrap();
        for args in [&["check", "ios"][..], &["test"]] {
            let out = run(args);
            assert_eq!(
                out.verdict,
                Verdict::Pass,
                "{value}: {:?} {}",
                out.findings,
                out.result
            );
        }
    }
    for value in [
        r#"enabled ? "loud" : none"#,
        r#"enabled ? policy : "loud""#,
        r#"match mode { case Auto => "loud", case Manual => none }"#,
        r#"policy ?? "loud""#,
    ] {
        let source = page(value);
        let (before, _) = source.split_once(r#""loud""#).unwrap();
        let column = before.lines().last().unwrap().len() + 1;
        fs::write(&entry, &source).unwrap();
        let error = contract::compile_path(&entry).unwrap_err();
        assert_eq!(error.id, "type-argument", "{value}: {error}");
        assert!(
            error.message.contains(r#""loud" is not a declared member"#),
            "{value}: {error}"
        );
        assert_eq!(
            (error.span.line, error.span.col),
            (9, column as u32),
            "{value}: {error}"
        );
    }
}
