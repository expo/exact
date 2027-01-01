use super::run;

/// A style can make a button of a header a box, which a navigation bar cannot hold. The check
/// names that button once, also when it is not the one that opens the menu.
#[test]
fn a_header_menu_refusal_names_the_button_whose_style_draws_a_box() {
    let check = |done: &str, more: &str, header: &str| {
        let app = format!(
            r##"routes nav:
  home "/"
component App:
  state x = ""
  action set(v: string):
    x = v
  view:
    main navigationKey=`${{top(nav).id}}` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${{e.id}}`:
          header{header}:
            h1 "Letter"
            button "Done" press=set("d"){done}
            button popovertarget="m" aria-label="More":
              image "symbol:more"{more}
          column id="m" popover="auto" role="menu":
            button "A" press=set("a") popovertarget="m" popovertargetaction="hide"
          button x press=set("b") background-color="#336699"
"##
        );
        let (out, _) = run("exact check ios", &[("app.contract", app.as_bytes())]);
        let errors =
            (out.findings.into_iter()).filter(|f| f.severity == exact_diag::Severity::Error);
        errors
            .map(|f| (f.range.unwrap().line, f.message, f.related.len()))
            .collect::<Vec<_>>()
    };
    for (done, more, line, related, named) in [
        (
            " background-color=\"#fff\"",
            "",
            13,
            0,
            "its `background-color`",
        ),
        (" appearance=\"none\"", "", 13, 0, "its `appearance`"),
        ("", " width=22 height=22", 14, 0, "not `width`"),
        ("", " color=\"red\"", 14, 0, "not `color`"),
        (
            " background-color=\"#fff\"",
            " width=22",
            13,
            1,
            "its `background-color`",
        ),
    ] {
        let found = check(done, more, "");
        assert!(
            matches!(&found[..], [(at, message, also)]
                if *at == line && *also == related && message.contains(named)),
            "{done}{more}: {found:?}"
        );
        let own = check(done, more, " appearance=\"none\"");
        assert!(
            own.is_empty(),
            "{done}{more} in a header of its own: {own:?}"
        );
    }
    assert!(check("", "", "").is_empty());
}
