use super::*;

/// The window a press asks for: none, an unnamed new one, or the named one to reuse.
fn opened(intents: &[WindowIntent]) -> Option<Option<(&str, bool)>> {
    match intents {
        [] => None,
        [WindowIntent::Open {
            target_id, reuse, ..
        }] => Some(target_id.as_deref().map(|id| (id, *reuse))),
        other => panic!("more than one intent: {other:?}"),
    }
}

#[test]
fn pressing_an_internal_link_uses_the_nearest_navigate_handler_or_the_router() {
    // A window name opens a window only under AppKit. Other hosts navigate in place.
    let editor = Some(Some(("exact:window:editor", true)));
    let named = |in_place| match cfg!(exact_host_appkit) {
        true => ("/", editor),
        false => (in_place, None),
    };
    for (binding, target, (expected, window)) in [
        ("", "", ("/item/1", None)),
        ("navigate=follow", r#"target="_self""#, ("/item/2", None)),
        ("navigate=follow", r#"target="_blank""#, ("/", Some(None))),
        ("", r#"target="_TOP""#, ("/item/1", None)),
        ("navigate=follow", r#"target="_parent""#, ("/item/2", None)),
        ("", r#"target="editor""#, named("/item/1")),
        ("navigate=follow", r#"target="editor""#, named("/item/2")),
    ] {
        let plan = contract::compile(&format!(
            r#"routes nav:
  home "/"
  item "/item/:id"
component App:
  action follow(url: string):
    nav = push(nav, "/item/2")
  view:
    main navigationKey=`${{top(nav).id}}` {binding}:
      link "Item" href="/item/1" testId="item" {target}
"#
        ))
        .unwrap();
        let (mut h, _) = host(&plan);
        let node = h.node("item");
        let case = format!("{binding} {target}");
        assert_eq!(h.engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(h.engine.run(), Verdict::Accepted, "{case}");
        assert_eq!(h.engine.url(), expected, "{case}");
        assert_eq!(opened(&h.engine.take_window_intents()), window, "{case}");
    }
}
