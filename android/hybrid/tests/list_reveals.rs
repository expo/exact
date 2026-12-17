use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, DEFAULT_VIEWPORT};

#[cfg(any(exact_list_reveals, exact_field_commands))]
mod wire;

const CHAPTERS: &str = r#"component App:
  state selected = "none"
  action jump:
    selected = "five"
    scrollIntoView("chapters", "five", behavior="smooth")
  action instant:
    scrollIntoView("chapters", "four", block="start", behavior="instant")
  action restore:
    scrollIntoView("chapters", "four", offset=-7)
  action missing:
    scrollIntoView("chapters", "absent")
  view:
    column width=320 height="100%":
      button "Jump" press=jump testId="jump"
      button "Instant" press=instant testId="instant"
      button "Restore" press=restore testId="restore"
      button "Missing" press=missing testId="missing"
      text selected testId="target"
      list id="chapters" virtualized=true estimated-item-height=250 listStyle="none" height=350 testId="chapters":
        for chapter in ["one", "two", "three", "four", "five", "six"] key=chapter:
          column height=250:
            text chapter testId=chapter
"#;

#[cfg(all(exact_native, exact_android_canvas))]
#[test]
fn only_a_keyed_seek_selects_the_android_list_presenter() {
    for (app, reveals, fields) in [
        (CHAPTERS, true, false),
        (SEARCH, false, true),
        (
            r#"component App:
  view:
    input id="query" aria-label="Search"
"#,
            false,
            false,
        ),
        (
            r#"component App:
  view:
    list virtualized=true estimated-item-height=250 height=350:
      for i in range(6) key=i:
        text i.toString()
"#,
            false,
            false,
        ),
        (
            "component App:\n  view:\n    text \"Hello\"\n",
            false,
            false,
        ),
    ] {
        let plan = contract::compile(app).unwrap();
        assert_eq!(exact_core_plan::list_seek_required(&plan), reveals);
        assert_eq!(exact_core_link::plan_uses_field_commands(&plan), fields);
        let source = exact_core_link::emit(&plan).unwrap();
        let mask: u32 = source
            .lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("property_mask: ")?
                    .strip_suffix(',')?
                    .parse()
                    .ok()
            })
            .unwrap();
        assert_eq!(
            mask & exact_core_plan::HOST_COMMANDS != 0,
            reveals || fields
        );
    }
}

fn boot() -> Result<Session, String> {
    boot_app(CHAPTERS)
}

fn boot_app(source: &str) -> Result<Session, String> {
    let plan = contract::compile(source).unwrap();
    Session::boot(
        &plan.encode(),
        1,
        DEFAULT_VIEWPORT,
        SafeAreaInsets::default(),
        FixedMeasure,
    )
}

#[test]
fn the_list_presenter_does_not_admit_element_reveals() {
    let mixed = CHAPTERS.replace(r#"selected = "five""#, "scrollIntoView(\"chapters\")");
    let elements = CHAPTERS
        .lines()
        .map(|line| {
            if line.contains(r#"scrollIntoView("chapters","#) {
                r#"    scrollIntoView("chapters")"#
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    for app in [&mixed, &elements] {
        let message = boot_app(app).err().expect("unsupported element reveal");
        assert!(message.contains("only keyed scrollIntoView"), "{message}");
        #[cfg(all(exact_native, exact_android_canvas))]
        {
            let plan = contract::compile(app).unwrap();
            let message = exact_core_link::emit(&plan)
                .err()
                .expect("unsupported product reveal");
            assert!(message.contains("only keyed scrollIntoView"), "{message}");
        }
    }
}

#[cfg(not(exact_list_reveals))]
#[test]
fn an_unlinked_host_refuses_a_seek_before_it_can_paint_a_spacer() {
    let message = boot().err().expect("unlinked list reveal");
    assert!(message.contains("exact_list_reveals"), "{message}");
}

#[cfg(any(exact_list_reveals, exact_field_commands))]
fn press(session: &mut Session, scene: &wire::Mirror, name: &str) {
    let id = scene.by_test_id(name).unwrap();
    assert!(session.press(scene.revision, id, scene.nodes[&id].generation, 1));
}

#[cfg(exact_list_reveals)]
#[test]
fn each_reveal_names_a_row_in_its_own_frame_even_without_a_scene_change() {
    let mut session = boot().unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(scene.reveals.is_empty());
    let list = scene.by_test_id("chapters").unwrap();
    for (action, key, top, mode) in [
        ("jump", "five", 1000., [1, 0, 3, 1, 0]),
        ("instant", "four", 750., [1, 0, 3, 0, 0]),
        ("restore", "four", 750., [2, (-7f32).to_bits(), 0, 0, 0]),
    ] {
        press(&mut session, &scene, action);
        let frame = scene.apply(
            session
                .take_delta()
                .expect("a reveal must reach the canvas"),
        );
        assert!(session.take_delta().is_none());
        let [[row, rest @ ..]] = scene.reveals.as_slice() else {
            panic!("expected one reveal, got {:?}", scene.reveals);
        };
        assert_eq!(*rest, mode);
        assert!(scene.texts_under(*row).iter().any(|text| text == key));
        assert_eq!(scene.absolute(*row)[1] - scene.absolute(list)[1], top);
        if action == "restore" {
            assert_eq!(frame.encoded, 0, "a mounted row needs only the command");
        }
        assert!(session.acknowledge_in_flight());
        assert!(session.take_delta().is_none());
    }
    press(&mut session, &scene, "missing");
    assert!(session.take_delta().is_none());
    assert!(session.set_dark(true));
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(
        scene.reveals.is_empty(),
        "a theme refresh cannot replay a seek"
    );
}

#[cfg(exact_list_reveals)]
#[test]
fn a_refused_mounted_row_command_is_not_replayed_on_recovery() {
    let mut session = boot().unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    press(&mut session, &scene, "instant");
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    press(&mut session, &scene, "restore");
    scene.apply(session.take_delta().unwrap());
    let exact_android::flight::FlightState::InFlight {
        flight_seq,
        revision,
        generation,
        ..
    } = session.flight_state()
    else {
        panic!("missing flight")
    };
    assert!(!session.refuse_delta(flight_seq + 1, revision, generation));
    assert!(session.refuse_delta(flight_seq, revision, generation));
    let frame = scene.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(frame.whole && scene.reveals.is_empty());
}

const SEARCH: &str = r#"component App:
  state query = ""
  state presses = 0
  action edit(value: string):
    query = value
  action search:
    presses = presses + 1
    focus("query")
  action reset:
    blur()
    focus("query")
  view:
    column:
      button "Search" press=search testId="search"
      button "Reset" press=reset testId="reset"
      input id="query" testId="field" value=query input=edit aria-label="Search" height=48
      text presses.toString() testId="count"
"#;

#[test]
fn unsupported_field_commands_cannot_target_a_different_editor() {
    for command in [r#"blur("query")"#, "focus()", r#"focus("query", true)"#] {
        let source = SEARCH.replace("blur()", command);
        let error = boot_app(&source).err().expect("unsupported field command");
        assert!(error.contains("blur()"), "{command}: {error}");
        #[cfg(all(exact_native, exact_android_canvas))]
        {
            let plan = contract::compile(&source).unwrap();
            let error = exact_core_link::emit(&plan).unwrap_err();
            assert!(error.contains("blur()"), "{command}: {error}");
        }
    }
}

#[cfg(not(exact_field_commands))]
#[test]
fn an_unlinked_host_refuses_field_commands() {
    let error = boot_app(SEARCH).err().expect("no field presenter");
    assert!(error.contains("exact_field_commands"), "{error}");
}

#[cfg(exact_field_commands)]
#[test]
fn focus_reaches_the_projected_editor_once_with_or_without_a_scene_change() {
    let mut session = boot_app(SEARCH).unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let editor = scene.by_test_id("field").unwrap();
    let focus = [editor, 3, 0, 0, 0, 0];
    press(&mut session, &scene, "search");
    scene.apply(session.take_delta().unwrap());
    assert_eq!(scene.nodes[&scene.by_test_id("count").unwrap()].text, "1");
    assert_eq!(scene.reveals, [focus]);
    assert!(session.take_delta().is_none());
    assert!(session.acknowledge_in_flight());
    assert!(session.take_delta().is_none());

    press(&mut session, &scene, "reset");
    let frame = scene.apply(session.take_delta().unwrap());
    assert_eq!(frame.encoded, 0);
    assert_eq!(scene.reveals, [[0, 4, 0, 0, 0, 0], focus]);
    let exact_android::flight::FlightState::InFlight {
        flight_seq,
        revision,
        generation,
        ..
    } = session.flight_state()
    else {
        panic!("missing editor command")
    };
    assert!(!session.acknowledge_delta(flight_seq + 1, revision, generation));
    assert!(session.refuse_delta(flight_seq, revision, generation));
    let frame = scene.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(frame.whole && scene.reveals.is_empty());
}

#[cfg(all(exact_list_reveals, exact_field_commands))]
#[test]
fn the_new_editor_and_keyed_reveal_share_one_ordered_frame() {
    let mut session = boot_app(
        r#"component App:
  state editing = false
  action jump:
    editing = true
    blur()
    scrollIntoView("chapters", "five", behavior="smooth")
    focus("query")
  view:
    column width=320 height="100%":
      button "Jump" press=jump testId="jump"
      if editing:
        input id="query" aria-label="Search" testId="field" height=48
      list id="chapters" virtualized=true estimated-item-height=250 listStyle="none" height=350:
        for chapter in ["one", "two", "three", "four", "five", "six"] key=chapter:
          column height=250:
            text chapter testId=chapter
"#,
    )
    .unwrap();
    let mut scene = wire::Mirror::default();
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    assert!(scene.by_test_id("field").is_none());
    press(&mut session, &scene, "jump");
    scene.apply(&session.take_and_acknowledge_delta().unwrap());
    let editor = scene.by_test_id("field").unwrap();
    let [blur, reveal, focus] = scene.reveals.as_slice() else {
        panic!("lost command order: {:?}", scene.reveals)
    };
    assert_eq!(*blur, [0, 4, 0, 0, 0, 0]);
    assert_eq!(reveal[1..], [1, 0, 3, 1, 0]);
    assert!(scene
        .texts_under(reveal[0])
        .iter()
        .any(|text| text == "five"));
    assert_eq!(*focus, [editor, 3, 0, 0, 0, 0]);
    assert!(session.take_delta().is_none());
}
