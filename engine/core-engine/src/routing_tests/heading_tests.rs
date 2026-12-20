use super::{host, Op};
use exact_engine_api::Engine;

#[test]
fn plain_dialog_header_stays_in_the_sheet_beside_a_projected_route_header() {
    use crate::failure_tests::{test_host, Host};
    use exact_scene::{Chrome, Covered, TextStyle};

    let plan = contract::compile(
        r#"routes nav:
  home "/"
component App:
  view:
    main navigationBack="back" width="100%" height="100%":
      column navigationKey="1" navigationBar="auto":
        header testId="bar":
          text "Home" role="heading"
        button "Open" command="show-modal" commandfor="sheet"
        dialog id="sheet" width="100%":
          header testId="header":
            text "Details" role="heading" testId="title"
"#,
    )
    .unwrap();
    let mut inputs = test_host(exact_engine_api::Viewport {
        width: 320.,
        height: 640.,
        font: 16.,
    });
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let mut links = exact_core_link::dynamic(inputs.column);
    links.native = Some(&exact_core_plan::native_tables::NativeTables::UIKIT_TEST);
    let mut h = Host {
        engine: crate::CoreEngine::selected(&plan, 1, inputs, links).unwrap(),
        scene: Default::default(),
        last: None,
    };
    h.engine.open("/").unwrap();
    h.apply(&Op::Present);
    let (bar, header, title) = (h.node("bar"), h.node("header"), h.node("title"));
    let (chrome, name) = h
        .scene
        .all_reading_order()
        .into_iter()
        .find_map(|id| h.scene.row::<Chrome>(id))
        .unwrap();
    assert_eq!(name, "Home");
    assert_eq!(chrome.header, bar);
    assert!(h.scene.row::<Covered>(header).is_none());
    assert_eq!(h.scene.row::<TextStyle>(title).unwrap().0.alignment, 2);
}

#[test]
fn projected_header_keeps_the_authored_weight_and_first_subtitle() {
    let source = r#"routes nav:
  home "/"

component App:
  state phase = 0
  action advance:
    phase = phase + 1
  view:
    main navigationBack="back" width="100%" height="100%":
      column navigationKey="1" navigationBar="auto":
        header font-weight=800:
          button press=advance:
            text "Before"
          if phase < 2:
            text "Build" role="heading" aria-level=2 font-weight=(phase == 0 ? 500 : 700)
          else:
            text "Build" role="heading" aria-level=2
          button press=advance:
            text "Menu"
          text "State" role="status"
          text "Hidden" display="none"
          if phase < 2:
            column:
              text (phase == 0 ? "Running" : "Ready")
              text "Extra"
        button "Advance" testId="next" press=advance
"#;
    let plan = contract::compile(source).unwrap();
    let (mut h, _) = host(&plan);
    for (step, weight, subtitle) in [
        (0, 500, Some("Running")),
        (1, 700, Some("Ready")),
        (2, 0, None),
    ] {
        if step != 0 {
            h.apply(&Op::Press("next"));
            assert!(h.apply(&Op::Take).starts_with("taken"));
            assert!(h.apply(&Op::Present).contains("Accepted"));
        }
        let (chrome, title) = h
            .scene
            .all_reading_order()
            .into_iter()
            .find_map(|id| h.scene.row::<exact_scene::Chrome>(id))
            .expect("header");
        assert_eq!(title, "Build");
        assert_eq!(chrome.title_weight, weight);
        assert_eq!(chrome.subtitle == 0, subtitle.is_none());
        assert_eq!(
            h.scene
                .row::<exact_scene::Text>(chrome.subtitle)
                .map(|(_, value)| value.as_str()),
            subtitle
        );
    }
}

#[cfg(exact_scene_admission)]
#[test]
fn metadata_preserves_the_native_header_and_primary_scroll() {
    let source = r#"routes nav:
  home "/"
component App:
  view:
    main navigationBack="back" width="100%" height="100%":
      column navigationKey="1" navigationScroll="rows":
        head title="History"
        head description="Section list"
        header:
          text "Sections" role="heading" aria-level=1
        scroll id="rows" flex=1 min-height=0:
          text "Places"
"#;
    for (before, projects) in [("", true), ("view height=10", false)] {
        let plan = contract::compile(&source.replace(
            "        header:",
            &format!("        {before}\n        header:"),
        ))
        .unwrap();
        let (h, _) = host(&plan);
        let (chrome, title) = h
            .scene
            .all_reading_order()
            .into_iter()
            .find_map(|id| h.scene.row::<exact_scene::Chrome>(id))
            .expect("route");
        assert_ne!(chrome.scroll, 0);
        assert_eq!(chrome.header != 0, projects, "{before}");
        if projects {
            assert_eq!(title, "Sections");
            assert_eq!(chrome.large, 1);
            assert!(h.scene.row::<exact_scene::Covered>(chrome.header).is_some());
        }
    }
}

/// A host that draws no native bar keeps a route's header and the root tablist where they
/// are authored, and a host with a bar has both covered. Built without canvas images, as an
/// app that shows none is. Seed: the tab bar covering the tablist whenever an app shows no
/// images leaves the tablist covered for a host that draws it.
#[test]
fn a_host_that_draws_its_bars_keeps_the_header_and_tablist_uncovered() {
    let source = r#"routes nav:
  tab chats "/"
  tab settings "/settings"
component App:
  action pick(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=`${top(nav).id}` navigationBack="back" width="100%" height="100%":
      column flex=1 navigationKey=`${top(nav).id}` navigationBar="auto":
        header testId="header":
          text "Chats" role="heading" aria-level=1
        text "body"
      row role="tablist" testId="tabs" height=56:
        button role="tab" aria-selected=(nav.tab == "chats") press=pick("chats") flex=1:
          image "symbol:home" width=22 height=22
          text "Chats"
        button role="tab" aria-selected=(nav.tab == "settings") press=pick("settings") flex=1:
          image "symbol:gear" width=22 height=22
          text "Settings"
"#;
    let plan = contract::compile(source).unwrap();
    for drawn in [false, true] {
        let mut h = crate::failure_tests::Host::new(&plan);
        h.engine.set_drawn_bars(drawn);
        h.engine.open("/").unwrap();
        h.apply(&Op::Present);
        for name in ["header", "tabs"] {
            let node = h.node(name);
            let covered = h.scene.row::<exact_scene::Covered>(node).is_some();
            assert_eq!(covered, !drawn, "{name} with drawn bars {drawn}");
        }
    }
}

#[test]
fn a_tab_publishes_a_remote_image_as_its_icon() {
    use exact_engine_api::{Event, Verdict};
    use exact_scene::{Covered, NativeEvent, Paint, TabBarItem, Target};
    let app = r#"routes nav
  tab chats "/"
  tab profile "/profile"
component App
  state avatar = "https://example.org/a"
  state events = 0
  action loaded
    events = events + 1
  action failed(message: string)
    events = events - 1
  action change(url: string)
    avatar = url
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" width="100%" height="100%"
      column flex=1 navigationKey=`${top(nav).id}` navigationBar="auto"
        text "Source" input=change testId="url"
        text `Count ${events}` testId="count"
      row role="tablist" height=56 testId="bar" display=(events == 1 ? "none" : "flex")
        button role="tab" press=pick("chats")
          image "symbol:home" width=22 height=22
          text "Chats"
        button role="tab" aria-label="Your profile" disabled=true press=pick("profile") testId="profile"
          image avatar testId="avatar" width=22 height=22 border-radius=(events == 0 ? 11 : 0) load=loaded error=failed
          text "Me"
"#;
    let open = |plan: &exact_plan::Plan, drawn| {
        let mut inputs = crate::failure_tests::test_host(crate::DEFAULT_VIEWPORT);
        inputs.column = exact_core_plan::StyleColumn::Ios;
        let mut h = crate::failure_tests::Host {
            engine: crate::CoreEngine::new(plan, 7, inputs).unwrap(),
            scene: Default::default(),
            last: None,
        };
        h.engine.set_drawn_bars(drawn);
        h.engine.open("/").unwrap();
        h.apply(&Op::Present);
        h
    };
    let plan = contract::compile(app).unwrap();
    let mut h = open(&plan, false);
    let (tab, image, count) = (h.node("profile"), h.node("avatar"), h.node("count"));
    assert!(exact_core_link::native_tabs(&plan, true).remote_icons);
    assert_eq!(h.scene.name(tab).as_deref(), Some("Your profile"));
    if cfg!(exact_tab_images) {
        let row = h.scene.row::<TabBarItem>(tab).unwrap();
        assert_eq!(row.1, "2:Me21:https://example.org/a0:");
        for (kind, text) in [
            (NativeEvent::Load, "Count 1"),
            (NativeEvent::ImageError, "Count 0"),
        ] {
            let paint = h.scene.row::<Paint>(image);
            let radius = if kind == NativeEvent::Load { 11. } else { 0. };
            assert_eq!(paint.map_or(0., |(p, _)| p.top_left_x), radius);
            let revision = h.scene.header.revision;
            let generation = h.scene.item(image).unwrap().node.generation;
            let target = Target::new(revision, image, generation);
            assert!(h.engine.navigable(target, NativeEvent::Activate).is_none());
            let input = Box::new(Event::Native {
                target,
                kind,
                request: 0,
                value: String::new(),
            });
            let shown = Event::Shown {
                revision,
                generation,
                input,
            };
            let input = h.engine.admit_shown_input(shown, true).unwrap();
            assert_eq!(h.engine.post(input), Verdict::Queued);
            assert_eq!(h.engine.run(), Verdict::Accepted);
            h.apply(&Op::Present);
            assert_eq!(h.scene.row::<exact_scene::Text>(count).unwrap().1, text);
        }
        #[cfg(exact_engine_development)]
        {
            h.engine.replace_design_plan(&plan.encode()).unwrap();
            h.apply(&Op::Present);
            assert!(h.scene.row::<Covered>(image).is_some());
            assert!(h.scene.row::<TabBarItem>(tab).is_some());
        }
    } else {
        assert!(h.scene.row::<TabBarItem>(tab).is_none());
        assert!(h.scene.row::<Covered>(image).is_none());
    }
    for (src, native) in [
        ("symbol:person", true),
        ("symbol:sf/https://example.org/a", true),
        ("assets/https.png", true),
        ("https://-é.example/avatar.png", false),
        ("https://a..é/avatar.png", false),
        ("https://é.example/a.png", false),
        ("https://xn--9ca.example/a.png", true),
        ("https://example.org/é", false),
        ("https://example.org/%C3%A9", true),
        ("https://example.org/a%2Eb?%41", true),
        ("https://a-b.example:443/~a_b-9?q", true),
        ("https://example.org/a#b", false),
        ("https://example.org/%", false),
        ("https://example.org/%0x", false),
        ("https://example.org/a[b]", false),
        ("https://example.org:65536/", false),
        ("https://example.org:/", false),
        ("https://user@host:443/a", false),
        ("https://[::1]/a", false),
        ("https://host./a", false),
        ("https://a..b/a", false),
        ("https://-a/a", false),
        ("https://a-/a", false),
        ("https://", false),
        ("https:///x", false),
        ("https://:443/a", false),
        ("HTTPS://host", false),
        ("http://host", false),
        ("//host/x", false),
        ("data:,x", false),
        ("", false),
        (" https://host", false),
        ("https://host/x ", false),
        ("https://bad host", false),
        ("https://host:bad", false),
        ("https://%zz", false),
        ("https://{bad}/a.png", false),
        ("https://[broken@host/a.png", false),
        ("https://example.org/b", true),
    ] {
        let literal = app.replace("image avatar", &format!("image {src:?}"));
        let plan = contract::compile(&literal).unwrap();
        let tabs = exact_core_link::native_tabs(&plan, true);
        assert_eq!(tabs.bar, native, "{src:?}");
        let remote = native && src.starts_with("https:");
        assert_eq!(tabs.remote_icons, remote);
        let native = native && (!remote || cfg!(exact_tab_images));
        let literal = open(&plan, false);
        h.apply(&Op::Type("url", src.into()));
        h.apply(&Op::Present);
        for scene in [&literal.scene, &h.scene] {
            assert_eq!(scene.row::<TabBarItem>(tab).is_some(), native, "{src:?}");
            assert_eq!(
                scene.row::<Covered>(image).is_some(),
                remote && native,
                "{src:?}"
            );
        }
        if remote {
            let canvas = open(&plan, true);
            assert!(canvas.scene.row::<TabBarItem>(tab).is_none());
            assert!(canvas.scene.row::<Covered>(image).is_none());
        }
    }
    if cfg!(exact_tab_images) {
        let row = h.scene.row::<TabBarItem>(tab).unwrap();
        assert_eq!(row.1, "2:Me21:https://example.org/b0:");
    }
}
