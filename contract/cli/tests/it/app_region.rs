//! A box whose empty space moves the window (LLP 1252).

const PLAYER: &str = r#"component App:
  state locked = false
  action lock:
    locked = true
  view:
    main:
      column app-region=(locked ? "no-drag" : "drag"):
        row app-region="no-drag":
          text "Wave"
"#;

#[test]
fn hosts_that_move_a_window_by_its_title_bar_alone_refuse_the_property() {
    super::speak_as::check_hosts(PLAYER, 7, "Remove `app-region`");
}

#[test]
fn app_region_takes_the_words_of_css_on_a_box() {
    for (from, to, says) in [
        (
            r#""no-drag":"#,
            r#""move":"#,
            r#"`app-region` takes "drag" or "no-drag""#,
        ),
        (
            r#"text "Wave""#,
            r#"text "Wave" app-region="drag""#,
            "around `text`",
        ),
        (
            r#"text "Wave""#,
            r#"button "Play" app-region="no-drag""#,
            "around `button`",
        ),
        (
            r#"text "Wave""#,
            "dialog app-region=\"drag\":\n            text \"Wave\"",
            "around `dialog`",
        ),
        (
            "row app-region=\"no-drag\":",
            "label app-region=\"no-drag\":\n          input type=\"checkbox\"",
            "around `label`",
        ),
        (
            "row app-region",
            "row press=lock app-region",
            "around `row`",
        ),
        ("row app-region", "row -webkit-app-region", "`app-region`"),
    ] {
        let source = PLAYER.replacen(from, to, 1);
        assert_ne!(source, PLAYER, "{from}");
        let error = contract::compile(&source).unwrap_err().to_string();
        assert!(error.contains(says), "{to}: {error}");
    }
}

#[test]
fn only_macos_buttons_can_decline_the_activation_click() {
    let source = r#"component App:
  state count = 0
  action grade:
    count = count + 1
  view:
    button "Good" press=grade -exact-accepts-first-click=false
"#;
    super::speak_as::check_hosts_of(
        (&["macos"], "macOS entry"),
        source,
        6,
        "Remove `-exact-accepts-first-click`",
    );
    let text = source.replace("button \"Good\" press=grade", "text \"Good\"");
    let error = contract::compile(&text).unwrap_err().to_string();
    assert!(error.contains("on a `button`"), "{error}");
}
