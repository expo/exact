//! Styles that the web draws and the other hosts refuse by name.
use super::run;

/// `exact check <host>` over one app.
fn check(host: &str, app: &str) -> super::super::Envelope {
    let manifest = br#"{"app":{"id":"org.example.page","name":"Page"}}"#;
    run(
        &format!("exact check {host}"),
        &[("app.contract", app.as_bytes()), ("app.json", manifest)],
    )
    .0
}

#[test]
fn fixed_position_names_the_hosts_that_draw_it_and_stays_outside_virtual_rows() {
    let page = "component App:\n  view:\n    box position=\"fixed\" bottom=16 right=16 width=48 height=48\n";
    for host in ["web", "linux"] {
        let out = check(host, page);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
    for host in ["ios", "android", "macos", "windows"] {
        let out = check(host, page);
        assert_ne!(out.exit_code, 0, "{host}");
        assert!(
            out.findings.iter().any(|f| f
                .message
                .contains(r#"`position="fixed"` is drawn on the web and in Linux windows only"#)
                && f.message.contains("absolute")
                && f.range.is_some()),
            "{host}: {:?}",
            out.findings
        );
    }
    let choice = r#"component App:
  state pinned = false
  view:
    box position=(pinned ? "fixed" : "absolute") right=16
"#;
    let inactive = check("ios", choice);
    assert!(inactive.findings.iter().any(|f| f
        .message
        .contains("drawn on the web and in Linux windows only")));
    let list = r#"component App:
  view:
    list virtualized=true height=240:
      for i in range(100) key=i:
        column height=40:
          box position="fixed" top=0
"#;
    let guarded = r#"component App:
  state query = ""
  state pinned = "fixed"
  action search(s: string):
    query = s
  view:
    column:
      input aria-label="Search" value=query input=search
      list listStyle="none" virtualized=true height=240:
        for i in range(100) key=i:
          column height=40:
            box position=(query.isEmpty() ? pinned : "absolute") top=0
"#;
    let shared = r#"component App:
  view:
    list listStyle="none" virtualized=true height=240:
      for i in range(100) key=i:
        column height=40:
          Badge(label="First")
          Badge(label="Second")
          Badge(label="Third")
          Badge(label="Fourth")
          Badge(label="Fifth")
component Badge:
  props:
    label: string
  view:
    column:
      text label position="fixed" top=0
"#;
    assert_eq!(contract::compile(shared).unwrap().component_defs.len(), 1);
    let drawn = ["web", "linux"].map(|host| [list, guarded, shared].map(|source| (host, source)));
    for (host, source) in drawn.into_iter().flatten() {
        let out = check(host, source);
        assert_ne!(out.exit_code, 0, "{host}");
        assert!(
            out.findings
                .iter()
                .any(|f| f.message.contains("Put the fixed box outside the `list`")),
            "{:?}",
            out.findings
        );
    }
    let native = check("ios", guarded);
    assert!(
        native.findings.iter().any(|f| f
            .message
            .contains("drawn on the web and in Linux windows only")),
        "{:?}",
        native.findings
    );
    let open = r#"component App:
  state place: string = "absolute"
  action set(s: string):
    place = s
  view:
    column:
      box position=place
      input aria-label="Position" value=place input=set
"#;
    let out = check("ios", open);
    assert!(
        out.findings
            .iter()
            .any(|f| f.message.contains("style-binding.computed")),
        "{:?}",
        out.findings
    );
    assert!(out
        .findings
        .iter()
        .all(|f| !f.message.contains("layout.position.fixed")));
}

#[test]
fn a_standalone_ios_build_locates_fixed_positions_and_keeps_other_refusals() {
    use super::super::finding;
    use exact_apple_tool::{build, envelope};

    let page = r#"component App:
  state name = ""
  view:
    column height="100%":
      box position="absolute" inset=0
      box position="fixed" inset=0
      box position=(name.includes("x") ? "fixed" : "absolute")
      list virtualized=true height=240 padding=10:
        for i in range(100) key=i:
          column height=40:
            text `${i}`
"#;
    let manifest = br#"{"app":{"id":"org.example.page","name":"Page"}}"#;
    let (checked, app) = run(
        "exact check ios",
        &[("app.contract", page.as_bytes()), ("app.json", manifest)],
    );
    let options = build::Options {
        simulator: true,
        development: true,
        reference: false,
    };
    let start = std::time::Instant::now();
    let error = build::build_path(options, "page", &app.0.join("app.contract"), true).unwrap_err();
    let built = envelope("build", start, Err(error));
    let key = "layout.position.fixed";
    let advice = finding(&checked, key).unwrap().expected.as_deref().unwrap();
    assert!(advice.contains(r#"position="absolute""#));
    for (out, id) in [(&built, "apple.check-failed"), (&checked, "check.finding")] {
        assert_eq!(out.exit_code, 1);
        assert_eq!(out.findings.len(), 3, "{:?}", out.findings);
        let fixed = finding(out, key).unwrap();
        assert_eq!(fixed.id, id);
        assert_eq!(fixed.expected.as_deref(), Some(advice));
        assert!(fixed.message.contains(advice));
        let at = |r: &exact_diag::Range| (r.line, &page[r.start..r.end]);
        assert_eq!(at(fixed.range.as_ref().unwrap()), (6, "position"));
        assert_eq!(fixed.related.len(), 1);
        assert_eq!(at(&fixed.related[0].range), (7, "position"));
        for (other, line) in [("style-binding.computed", 7), ("list.window-insets", 8)] {
            let issue =
                finding(out, other).unwrap_or_else(|| panic!("{other}: {:?}", out.findings));
            assert_eq!(issue.range.as_ref().unwrap().line, line);
            assert_ne!(issue.expected.as_deref().unwrap(), advice);
        }
        let text = exact_cli::render::envelope(out);
        assert_eq!(text.matches(advice).count(), 1, "{text}");
    }
}

#[test]
fn the_advice_for_an_unbounded_page_scroller_works_on_every_host() {
    let page =
        |words: &str| format!("component App:\n  view:\n    scroll {words}:\n      text \"Row\"\n");
    let advice = "height=\"100dvh\"";
    for host in ["web", "ios", "android", "macos", "linux", "windows"] {
        for (words, is_page) in [
            ("document", true),
            ("document=true", true),
            ("document=false", false),
        ] {
            let out = check(host, &page(words));
            let names = |text: &str| out.findings.iter().any(|f| f.message.contains(text));
            assert_ne!(out.exit_code, 0, "{host} {words}");
            assert_eq!(names(advice), is_page, "{host} {words}: {:?}", out.findings);
            assert_eq!(names("max-height=400"), !is_page, "{host} {words}");
        }
        let out = check(host, &page(&format!("document {advice}")));
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
}

#[test]
fn apple_transform_lists_use_one_layer_track_and_its_own_pivot() {
    let source = |view: &str| {
        format!(
            r#"keyframes swing:
  from transform="skewX(-3deg)"
  to transform="skewX(2deg)"
keyframes grow:
  to scale=2
keyframes mixed:
  to transform="skewX(2deg)" rotate="10deg"
component App:
  view:
    {view}
"#
        )
    };
    for host in ["ios", "macos"] {
        for view in [
            r#"box transform="skewX(8deg)" transition="transform 300ms, opacity 1s""#,
            r#"box transform="skewX(8deg)" transition="transform -exact-spring()""#,
            r#"box rotate="10deg" transform-origin="50% 0" animation="swing 1s""#,
            r#"box translate="10px" transform-origin="50% 0" animation="swing 1s""#,
            "box animation=\"grow 1s\":\n      box animation=\"swing 1s\"",
        ] {
            let out = check(host, &source(view));
            assert_eq!(out.exit_code, 0, "{host} {view}: {:?}", out.findings);
        }
        for (view, reason) in [
            (r#"box animation="mixed 1s""#, "`scale`"),
            (
                r#"box transform="skewX(8deg)" transition="transform 1s, scale 1s""#,
                "`scale`",
            ),
            (
                r#"box transform="skewX(8deg)" transition="transform 1s" animation="swing 1s""#,
                "transition or keyframes",
            ),
            (r#"box animation="swing 1s, grow 1s""#, "`scale`"),
        ] {
            let out = check(host, &source(view));
            assert!(
                out.findings
                    .iter()
                    .any(|f| f.message.contains("`transform`") && f.message.contains(reason)),
                "{host} {view}: {:?}",
                out.findings
            );
        }
    }
}

#[test]
fn mac_lists_keep_native_controls_inside_the_transformed_box() {
    for view in [
        r#"input aria-label="Name" transform="skewX(45deg)""#,
        "scroll height=200 transform=\"skewX(10deg) scaleY(0)\":\n      text \"Scroll\"",
        r#"text "Label" animation="swing 1s""#,
    ] {
        let app = format!("keyframes swing:\n  to transform=\"skewX(5deg)\"\ncomponent App:\n  view:\n    {view}\n");
        let out = check("macos", &app);
        assert!(
            out.findings
                .iter()
                .any(|f| f.message.contains("`transform`") && f.message.contains("`box`")),
            "{view}: {:?}",
            out.findings
        );
        assert_eq!(check("ios", &app).exit_code, 0);
    }
}

#[test]
fn android_list_pivot_leaves_individual_tracks_available() {
    for motion in ["transition=\"translate 200ms\"", "animation=\"turn 200ms\""] {
        let app = format!(
            r#"keyframes turn:
  to rotate="20deg" translate="12px"
component App:
  view:
    box transform="skewX(10deg)" transform-origin="50% 0" {motion}
"#
        );
        let out = check("android", &app);
        assert_eq!(out.exit_code, 0, "{motion}: {:?}", out.findings);
    }
}

#[test]
fn android_keeps_native_fields_outside_a_moving_list() {
    let app = r#"keyframes sway:
  to transform="skewX(5deg)"
component App:
  view:
    column animation="sway 1s":
      input aria-label="Name"
"#;
    let out = check("android", app);
    assert!(
        out.findings
            .iter()
            .any(|f| f.message.contains("`input`") && f.message.contains("`transform`")),
        "{:?}",
        out.findings
    );
    let transition = app.replace(
        "animation=\"sway 1s\"",
        "transform=\"none\" transition=\"transform 1s\"",
    );
    let out = check("android", &transition);
    assert!(
        out.findings
            .iter()
            .any(|f| f.message.contains("`input`") && f.message.contains("`transform`")),
        "{:?}",
        out.findings
    );
    let exit = app.replace("animation=", "-exact-exit-animation=");
    let out = check("android", &exit);
    assert!(
        out.findings
            .iter()
            .any(|f| f.message.contains("`-exact-exit-animation`")
                && f.message.contains("`transform`")),
        "{:?}",
        out.findings
    );
}

#[test]
fn android_plays_the_animated_list_and_leaves_svg_to_its_own_checks() {
    let out = check(
        "android",
        r#"keyframes motion:
  to transform="rotate(15deg)"
component App:
  view:
    box transform="skewX(10deg)" animation="motion 200ms"
"#,
    );
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    let svg = check(
        "android",
        r#"component App:
  view:
    svg width=100 height=100 transform="skewX(10)" transition="all 200ms":
      rect width=10 height=10
"#,
    );
    assert!(
        !svg.findings
            .iter()
            .any(|f| f.message.contains("cannot transition `transform`")),
        "{:?}",
        svg.findings
    );
}

#[test]
fn transform_transitions_with_different_functions_need_matrix_interpolation() {
    let source = r#"component App:
  state on = true
  view:
    box transform=(on ? "skewX(45deg)" : "scaleY(2)") transition="transform 1s linear"
"#;
    for host in ["android", "linux", "web"] {
        let out = check(host, source);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
    for host in ["ios", "macos"] {
        let out = check(host, source);
        assert!(
            out.findings
                .iter()
                .any(|f| f.message.contains("same functions")),
            "{host}: {:?}",
            out.findings
        );
    }
}

#[test]
fn android_checks_the_last_transition_that_matches_the_box_list() {
    for (timing, refused) in [
        ("transform 0s", false),
        ("transform 200ms -200ms", false),
        ("transform 1s, transform 0s", false),
        ("transform 0s 1s", false),
        ("transform 1s steps(3)", true),
        ("all 200ms", true),
        ("all 200ms, transform 0s", false),
    ] {
        let app = format!(
            r#"component App:
  view:
    box transform="skewX(10deg)" transition="{timing}"
"#
        );
        let out = check("android", &app);
        assert_eq!(
            out.findings
                .iter()
                .any(|f| f.message.contains("cannot transition `transform`")),
            refused,
            "{timing}: {:?}",
            out.findings
        );
        if !refused && !timing.contains("all") {
            assert_eq!(out.exit_code, 0, "{timing}: {:?}", out.findings);
        }
    }
}

#[test]
fn transform_lists_of_css_name_the_hosts_that_draw_them() {
    let sway = |rule: &str| {
        format!("fn lean(on: bool) -> string:\n  on ? \"skewX(5deg)\" : \"none\"\nkeyframes k:\n{rule}component App:\n  view:\n    box animation=\"k 1s\"\n")
    };
    for list in [
        "component App:\n  view:\n    box transform=\"scaleY(2) skewX(5deg)\"\n".into(),
        "component App:\n  view:\n    box transform=\"scale(2) translate(10px)\"\n".into(),
        "component App:\n  view:\n    box transform=\"none\" transition=\"transform 1s\"\n".into(),
        sway("  from transform=\"skewX(5deg)\"\n  to transform=\"none\"\n"),
        sway("  from transform=\"none\"\n  to transform=\"skewX(5deg)\"\n"),
        sway("  from transform=lean(true)\n").replace("animation=\"k 1s\"", "opacity=1"),
        r#"keyframes awning:
  0% transform="skewX(-3deg) scaleY(1.06)"
  35% transform="skewX(2deg) scaleY(1)"
  65% transform="skewX(-1deg) scaleY(1)"
  100% transform="skewX(0deg) scaleY(1)"
component App:
  view:
    box width=200 height=80 transform-origin="50% 0" animation="awning 1500ms ease-out"
"#
        .into(),
        sway("  to transform=\"none\"\n"),
    ] {
        for host in ["web", "linux", "ios", "macos", "android", "windows"] {
            let out = check(host, &list);
            assert_eq!(out.exit_code, 0, "{host}: {list} {:?}", out.findings);
        }
    }
    // This one plays as the individual properties.
    let rows = sway(
        "  from transform=\"translateY(8px) rotate(5deg) scale(2)\"\n  to transform=\"none\"\n",
    );
    for host in ["web", "ios", "android", "macos", "linux", "windows"] {
        let out = check(host, &rows);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
}
