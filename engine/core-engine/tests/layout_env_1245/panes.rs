use super::*;

#[test]
fn native_panes_default_to_automatic_and_can_return_to_authored_layout() {
    for (options, native) in [
        ("", true),
        (r#"data-safe-area-adjustment="automatic""#, true),
        (r#"data-pane-layout="automatic""#, true),
        (r#"data-pane-layout="css""#, false),
        (r#"data-pane-layout="unsupported""#, false),
    ] {
        let source = r#"
routes nav:
  home "/"
component App:
  view:
    main navigationKey=`${top(nav).id}` viewport-fit="auto":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}`:
          column hatch="arranged-panes" OPTIONS testId="pair":
            scroll flex=1 min-height=0:
              text "First"
            scroll flex=1 min-height=0:
              text "Second"
"#;
        let plan = compile(&source.replace("OPTIONS", options));
        let mut e = CoreEngine::new(&plan, 1, host(sample_at(951., 669.).viewport())).unwrap();
        e.open("/").unwrap();
        let mut s = Snapshot::default();
        sync_snapshot(&mut e, &mut s);
        let binding = s.row::<exact_scene::NativeViewData>(node_id(&mut e, "pair"));
        assert_eq!(binding.is_some(), native, "{options:?}");
    }
}
