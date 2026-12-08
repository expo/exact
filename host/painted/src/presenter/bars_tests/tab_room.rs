use super::*;

fn cover_of(p: &Presenter<Nothing>, name: &str) -> Option<HostCover> {
    let view = id(p, name);
    let arena = p.host().kernel().arena();
    arena.slot_of(view).and_then(|slot| arena.cover(slot))
}

#[test]
fn a_tab_accessory_and_rows_above_the_tablist_rest_on_the_navigation_bar() {
    let source = r#"routes nav
  tab library "/"
  tab search "/search"

component App
  state playing = true
  state paused = false
  state banner = false
  action pick(name: string)
    nav = select(nav, name)
  action togglePlay
    paused = !paused
  action togglePlaying
    playing = !playing
  action toggleBanner
    banner = !banner
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" display="flex" flex-direction="column" width="100%" height="100%"
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${t.name}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${e.id}` position="absolute" inset=0 display="flex" flex-direction="column" testId=`route-${t.name}`
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
                scroll flex=1 min-height=0 testId=`scroll-${t.name}`
                  button press=togglePlaying testId=`toggle-playing-${t.name}`
                    text "Toggle mini"
                  button press=toggleBanner testId=`toggle-banner-${t.name}`
                    text "Toggle banner"
      if banner
        row height=40 testId="extra-banner"
          text "Offline"
      if playing
        row id="now-playing" display="flex" align-items="center" height=56 testId="mini-player"
          text "Song title" flex=1
          button press=togglePlay testId="toggle-play"
            text (paused ? "Play" : "Pause")
      row role="tablist" navigationTabAccessory=(playing ? "now-playing" : "") testId="tabs"
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${t.name}` aria-selected=(nav.tab == t.name) press=pick(t.name) testId=`tab-${t.name}`
            text (t.name == "library" ? "Library" : "Search")
"#;
    let (mut p, _) = barred(source);
    let bar = p.bars().1.expect("navigation bar shows").frame;
    let bar_top = bar[1];

    let mini = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini.1 + mini.3, bar_top),
        "mini-player should rest on the navigation bar (bar_top={bar_top}), got {mini:?}"
    );
    assert!(
        near(mini.3, 56.0),
        "mini-player keeps authored height 56, got {mini:?}"
    );

    let scroller = p.rect_of(id(&p, "scroll-library")).expect("scroller box");
    assert!(
        near(scroller.1 + scroller.3, mini.1),
        "scroller should end cleanly at mini-player top ({}), got {scroller:?}",
        mini.1
    );

    p.frame();
    let play_btn = p.rect_of(id(&p, "toggle-play")).expect("play button box");
    let (px, py) = (play_btn.0 + play_btn.2 / 2.0, play_btn.1 + play_btn.3 / 2.0);
    let t = p.host().now();
    p.pointer_down(px, py, t).unwrap();
    p.pointer_up(px, py, t + 20.).unwrap();
    p.run_commands(|| Nothing);
    assert_eq!(text(&p, "toggle-play"), "Play");

    touch(&mut p, BOTTOM, Some("tab-search"));
    p.tick(p.host().now() + 1000.0);
    let mini_on_search = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini_on_search.1 + mini_on_search.3, bar_top),
        "mini-player stays flush on bar after tab switch (bar_top={bar_top}), got {mini_on_search:?}"
    );
    let search_scroller = p.rect_of(id(&p, "scroll-search")).expect("search scroller");
    assert!(
        near(search_scroller.1 + search_scroller.3, mini_on_search.1),
        "search scroller ends at mini-player top ({}), got {search_scroller:?}",
        mini_on_search.1
    );

    let mut kb_window = WINDOW;
    kb_window.keyboard = [0.0, 0.0, 320.0, 0.0];
    assert_eq!(p.set_window(kb_window), None);
    let mini_on_kb = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini_on_kb.1 + mini_on_kb.3, 596.0),
        "with keyboard up, mini-player rests at keyboard top (596), got {mini_on_kb:?}"
    );
    assert_eq!(p.set_window(WINDOW), None);
    let mini_restored = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini_restored.1 + mini_restored.3, bar_top),
        "after keyboard closes, mini-player returns to bar_top ({bar_top}), got {mini_restored:?}"
    );
    touch(&mut p, BOTTOM, Some("tab-library"));
    p.tick(p.host().now() + 2000.0);

    tap(&mut p, "toggle-playing-library").unwrap();
    tap(&mut p, "toggle-banner-library").unwrap();
    let banner = p.rect_of(id(&p, "extra-banner")).expect("banner box");
    assert!(
        near(banner.1 + banner.3, bar_top),
        "plain row above tablist should rest on the navigation bar (bar_top={bar_top}), got {banner:?}"
    );

    tap(&mut p, "toggle-banner-library").unwrap();
    assert_eq!(
        cover_of(&p, "tabs"),
        Some(HostCover::Whole),
        "tablist reverts to Whole cover once no visible rows sit above it"
    );
    let route_id = id(&p, "route-library");
    let block = p
        .host()
        .kernel()
        .host_block_size(route_id)
        .expect("route owner block");
    assert!(
        near(block.1, WINDOW.size.1),
        "route owner block restores full viewport height ({}), got {block:?}",
        WINDOW.size.1
    );
    let scroller_after = p.rect_of(id(&p, "scroll-library")).expect("scroller box");
    assert!(
        near(scroller_after.1 + scroller_after.3, bar_top),
        "without accessory/rows, scroller ends cleanly at bar_top ({bar_top}), got {scroller_after:?}"
    );
}

#[test]
fn short_and_auto_height_roots_do_not_steal_navigation_bar_room() {
    for (root_style, expected_bottom) in [(r#"width="100%" height=640"#, 640.0), ("", 56.0)] {
        let source = format!(
            r#"routes nav
  tab library "/"
  tab search "/search"

component App
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" display="flex" flex-direction="column" {root_style}
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${{t.name}}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${{e.id}}` position="absolute" inset=0
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
      row id="now-playing" display="flex" align-items="center" height=56 testId="mini-player"
        text "Song title" flex=1
      row role="tablist" navigationTabAccessory="now-playing" testId="tabs"
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${{t.name}}` aria-selected=(nav.tab == t.name) press=pick(t.name)
            text (t.name == "library" ? "Library" : "Search")
"#
        );
        let (mut p, _) = barred(&source);
        let mini = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
        assert!(
            near(mini.1 + mini.3, expected_bottom),
            "root_style={root_style:?} expected bottom {expected_bottom}, got {mini:?}"
        );
        assert_eq!(cover_of(&p, "tabs"), Some(HostCover::Whole));
    }
}

#[test]
fn empty_hidden_metadata_and_safe_area_bar_siblings_keep_full_bleed_routes() {
    let cases = [
        (r#"column testId="slot" flex-shrink=0"#, WINDOW.size.1),
        (
            r#"row visibility="hidden" height=0 testId="slot""#,
            WINDOW.size.1,
        ),
        (r#"head title="Library""#, WINDOW.size.1),
        (
            r#"box -exact-safe-area-bar="bottom" height=48 testId="slot""#,
            WINDOW.size.1 - 48.0,
        ),
    ];
    for (sibling, expected_height) in cases {
        let source = format!(
            r#"routes nav
  tab library "/"
  tab search "/search"

component App
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" display="flex" flex-direction="column" width="100%" height="100%"
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${{t.name}}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${{e.id}}` position="absolute" inset=0 testId=`route-${{t.name}}`
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
      {sibling}
      row role="tablist" testId="tabs"
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${{t.name}}` aria-selected=(nav.tab == t.name) press=pick(t.name)
            text (t.name == "library" ? "Library" : "Search")
"#
        );
        let (p, _) = barred(&source);
        assert_eq!(
            cover_of(&p, "tabs"),
            Some(HostCover::Whole),
            "sibling {sibling:?} must not reserve tab-bar room"
        );
        let block = p
            .host()
            .kernel()
            .host_block_size(id(&p, "route-library"))
            .expect("route owner block");
        assert!(
            near(block.1, expected_height),
            "sibling {sibling:?} must keep route height {expected_height}, got {block:?}",
        );
    }
}

#[test]
fn existing_bottom_spacing_converges_flush_on_the_navigation_bar() {
    let cases = [
        (r#"gap=12"#, ""),
        ("", r#"margin-top=12"#),
        (r#"box-sizing="border-box" padding-bottom=24"#, ""),
    ];
    for (main_extra, tablist_extra) in cases {
        let source = format!(
            r#"routes nav
  tab library "/"
  tab search "/search"

component App
  action pick(name: string)
    nav = select(nav, name)
  view
    main navigationKey=`${{top(nav).id}}` navigationBack="back" display="flex" flex-direction="column" width="100%" height="100%" {main_extra}
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${{t.name}}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${{e.id}}` position="absolute" inset=0
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
      row id="now-playing" display="flex" align-items="center" height=56 testId="mini-player"
        text "Song title" flex=1
      row role="tablist" navigationTabAccessory="now-playing" testId="tabs" {tablist_extra}
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${{t.name}}` aria-selected=(nav.tab == t.name) press=pick(t.name)
            text (t.name == "library" ? "Library" : "Search")
"#
        );
        let (mut p, _) = barred(&source);
        let bar_top = p.bars().1.expect("navigation bar shows").frame[1];
        let mini = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
        assert!(
            near(mini.1 + mini.3, bar_top),
            "main={main_extra:?} tablist={tablist_extra:?} expected bottom {bar_top}, got {mini:?}"
        );
    }
}

#[test]
fn dynamically_mounting_an_accessory_resets_observed_max_band() {
    let source = r#"routes nav
  tab library "/"
  tab search "/search"

component App
  state playing = false
  action pick(name: string)
    nav = select(nav, name)
  action start
    playing = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" display="flex" flex-direction="column" width="100%" height="100%"
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${t.name}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${e.id}` position="absolute" inset=0 display="flex" flex-direction="column"
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
                column flex=1 min-height=0
                  button press=start testId=`start-${t.name}`
                    text "Start"
                box height=40 -exact-safe-area-track="observed-max" padding-bottom="var(--exact-safe-area-inset-bottom)" testId=`tracked-${t.name}`
      if playing
        row id="now-playing" display="flex" align-items="center" height=56 testId="mini-player"
          text "Song title" flex=1
      row role="tablist" navigationTabAccessory=(playing ? "now-playing" : "") testId="tabs"
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${t.name}` aria-selected=(nav.tab == t.name) press=pick(t.name)
            text (t.name == "library" ? "Library" : "Search")
"#;
    let (mut p, _) = barred(source);
    let bar_top = p.bars().1.expect("navigation bar shows").frame[1];
    let before = p.rect_of(id(&p, "tracked-library")).expect("tracked box");
    assert!(
        near(before.3, 40.0),
        "tracked height before mount: {before:?}"
    );

    tap(&mut p, "start-library").unwrap();
    let mini = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini.1 + mini.3, bar_top),
        "mini rests on bar: {mini:?}"
    );
    let after = p.rect_of(id(&p, "tracked-library")).expect("tracked box");
    assert!(
        near(after.3, 40.0) && near(after.1 + after.3, mini.1),
        "observed-max resets on accessory mount with no phantom bottom gap: {after:?} vs mini {mini:?}"
    );
}

#[test]
fn zero_safe_area_window_still_places_accessory_above_navigation_bar() {
    let source = r#"routes nav
  tab library "/"
  tab search "/search"

component App
  state playing = false
  action pick(name: string)
    nav = select(nav, name)
  action start
    playing = true
  view
    main navigationKey=`${top(nav).id}` navigationBack="back" display="flex" flex-direction="column" width="100%" height="100%"
      column flex=1 min-height=0 position="relative"
        for t in nav.tabs key=t.name
          column role="tabpanel" id=`panel-${t.name}` position="absolute" inset=0
            for e in t.stack key=e.id
              column navigationKey=`${e.id}` position="absolute" inset=0 display="flex" flex-direction="column"
                header
                  text (t.name == "library" ? "Library" : "Search") role="heading" aria-level=1
                button press=start testId=`start-${t.name}`
                  text "Start"
      if playing
        row id="now-playing" display="flex" align-items="center" height=56 testId="mini-player"
          text "Song title" flex=1
      row role="tablist" navigationTabAccessory=(playing ? "now-playing" : "") testId="tabs"
        for t in nav.tabs key=t.name
          button role="tab" aria-controls=`panel-${t.name}` aria-selected=(nav.tab == t.name) press=pick(t.name)
            text (t.name == "library" ? "Library" : "Search")
"#;
    let (mut p, _) = barred(source);
    let zero_safe = Window {
        bars: [0.0; 4],
        ..WINDOW
    };
    assert_eq!(p.set_window(zero_safe), None);
    let bar_top = p.bars().1.expect("navigation bar shows").frame[1];
    tap(&mut p, "start-library").unwrap();
    let mini = p.rect_of(id(&p, "mini-player")).expect("mini-player box");
    assert!(
        near(mini.1 + mini.3, bar_top),
        "zero-safe window converges mini-player flush on bar_top ({bar_top}), got {mini:?}"
    );
}
