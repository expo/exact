use super::*;

const SOURCE: &str = r##"keyframes turn:
  from rotate="0deg" scale=1 translate="0 0"
  to rotate="360deg" scale="1.5 0.5" translate="10px 50%"

keyframes breathe:
  0%, 100% opacity=1 background-color="#ff0000"
  50% opacity=0.4 background-color="#0000ff"

component App:
  state open = false
  state seen = "a"
  action toggle:
    open = !open
  view:
    column:
      button "Toggle" press=toggle
      box width=80 height=40 opacity=(open ? 1 : 0.25) translate=(open ? "60px 0" : "0 0") background-color=(open ? "#00ff00" : "#ff0000") rotate=(open ? "90deg" : "0deg") scale=(open ? "2 1" : "1 1") transition="opacity 200ms linear, translate 200ms steps(4), scale 0s -exact-spring(180, 12, 1), rotate 200ms ease, background-color 200ms linear(0, 0.5 20%, 1)":
        text "Inside"
      box width=20 height=20 background-color="#0000ff" animation=(open ? "turn 1s linear infinite" : "none")
      box width=20 height=20 background-color="#0000ff" animation="breathe 1s steps(5) infinite"
"##;

fn admit(source: &str) -> Result<exact_linux_api::App, String> {
    let plan = contract::compile(source).map_err(|e| format!("{e:?}"))?;
    let root = tempfile::tempdir().unwrap();
    describe(root.path(), &plan, false)
}

#[test]
fn seeded_window_plays_five_properties_and_two_keyframe_lists() {
    let app = admit(SOURCE).unwrap();
    let plan = contract::compile(SOURCE).unwrap();
    assert_eq!(app.provider(&plan), Provider::Motion);
    let package = encode(&app, &plan).unwrap();
    assert!(decode(&package).is_ok());
    // A window without the player cannot open it.
    assert!(exact_linux_api::decode_desktop::<false, true>(&package).is_err());
    // An app that only declares keyframes needs no player.
    let still = SOURCE.split("component App").next().unwrap().to_owned()
        + "component App:\n  view:\n    text \"Still\"\n";
    let plan = contract::compile(&still).unwrap();
    assert_eq!(admit(&still).unwrap().provider(&plan), Provider::Plain);
}

#[test]
fn seeded_unplayed_motion_is_refused_by_its_own_name() {
    for (from, to, name) in [
        (
            "opacity 200ms linear,",
            "color 200ms linear,",
            "transition of color",
        ),
        (
            "opacity 200ms linear,",
            "height 200ms linear,",
            "transition of height",
        ),
        ("opacity=0.4 ", "color=\"#112233\" ", "keyframes of color"),
        (
            "box width=80",
            "box position=\"sticky\" top=0 width=80",
            "sticky",
        ),
        ("box width=80", "box popover=\"auto\" width=80", "popover"),
        (
            "box width=80",
            "box gesture=\"swipe(left, knee=56, commit=110)\" swipeleft=toggle width=80",
            "gesture",
        ),
        (
            "        text \"Inside\"",
            "        svg(viewBox=\"0 0 9 9\", width=9, height=9, transition=\"opacity 1s\"):\n          circle(cx=5, cy=5, r=4)",
            "An svg",
        ),
        (
            "        text \"Inside\"",
            "        text:\n          text \"In\"\n          text \"side\" transition=\"opacity 1s\"",
            "paragraph",
        ),
        (
            "box width=80",
            "box -exact-exit-animation=\"breathe 1s\" width=80",
            "-exact-exit-animation",
        ),
        (
            "box width=80",
            "box -exact-layout-transition=\"1s ease\" width=80",
            "style.layout_transition",
        ),
        (
            "infinite\"\n",
            "both\" animation-timeline=\"scroll()\"\n",
            "animation_timeline",
        ),
        (
            "rotate=(open ? \"90deg\"",
            "rotate=(open ? \"x 90deg\"",
            "rotate",
        ),
        (
            "animation=(open ? \"turn 1s linear infinite\" : \"none\")",
            "animation=`turn 1s linear ${seen}`",
            "animation",
        ),
    ] {
        let source = SOURCE.replace(from, to);
        assert_ne!(source, SOURCE);
        let why = admit(&source).unwrap_err();
        assert!(why.contains(name), "{to}: {why}");
    }
    // The last entry that matches a property decides, so this color changes at once.
    admit(&SOURCE.replace("opacity 200ms linear,", "color 1s, color 0s,")).unwrap();
    admit(&SOURCE.replace("opacity 200ms linear,", "all 1s,")).unwrap();
    let color = SOURCE.replace("opacity 200ms linear,", "all 1s,").replace(
        "box width=80",
        "box color=(open ? \"#000000\" : \"#ffffff\") width=80",
    );
    assert!(admit(&color).unwrap_err().contains("transition of color"));
}
