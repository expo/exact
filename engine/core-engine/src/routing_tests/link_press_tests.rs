use super::*;

#[test]
fn pressing_an_internal_link_uses_the_nearest_navigate_handler_or_the_router() {
    for (binding, target, expected, windows) in [
        ("", "", "/item/1", 0),
        ("navigate=follow", r#"target="_self""#, "/item/2", 0),
        ("navigate=follow", r#"target="_blank""#, "/", 1),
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
        assert_eq!(h.engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(h.engine.run(), Verdict::Accepted);
        assert_eq!(h.engine.url(), expected);
        assert_eq!(h.engine.take_window_intents().len(), windows);
    }
}
