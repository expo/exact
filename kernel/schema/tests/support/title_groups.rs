pub fn cases(mut check: impl FnMut(&str, bool)) {
    let group = r#"role="group""#;
    for (role, heading, action, extra, selected) in [
        (group, "h2", "press=next", "", true),
        ("", "h2", "press=next", "", false),
        (group, "h1", "press=next", "", false),
        (group, "h3", "press=next", "", false),
        (group, r#"text date role="heading""#, "press=next", "", true),
        (
            group,
            r#"text date role=(date == "Today" ? "heading" : "status")"#,
            "press=next",
            "",
            true,
        ),
        (
            group,
            r#"text date role="heading" aria-level=(date == "Today" ? 2 : 1)"#,
            "press=next",
            "",
            true,
        ),
        (group, "h2", r#"popovertarget="more""#, "", false),
        (
            group,
            "h2",
            r#"press=next contextPopover="more""#,
            "",
            false,
        ),
        (group, "h2", r#"press=next disabled=false"#, "", true),
        (group, "h2", r#"press=next id="back""#, "", false),
        (
            group,
            "h2",
            r#"press=next aria-pressed=false aria-controls="q" toolbarPlacement="search""#,
            r#"input type="search" id="q" aria-label="Find""#,
            false,
        ),
        (
            group,
            "h2",
            "press=next",
            r#"text "Hidden" display="none""#,
            true,
        ),
        (
            group,
            "h2",
            "press=next",
            r#"column id="info" popover="auto":
                text "Details"
                button "Done" popovertarget="info" popovertargetaction="hide""#,
            true,
        ),
        (
            group,
            "h2",
            "press=next",
            r#"dialog id="details" role="alertdialog" aria-label="Details":
                text "Details"
                button "Done" commandfor="details" command="close""#,
            true,
        ),
        (
            group,
            "h2",
            "press=next",
            "if date != \"Today\":\n                text \"More\"",
            true,
        ),
        (group, "h2", r#"press=next popovertarget="""#, "", true),
        (group, "h2", r#"press=next href="/""#, "", false),
        (
            group,
            "h2",
            "press=next",
            r#"column id="info" popover="auto" role="menu":
                button "Later" press=next popovertarget="info" popovertargetaction="hide""#,
            true,
        ),
        (r#"role="group" href="/""#, "h2", "press=next", "", false),
    ] {
        let back = if action.contains("back") {
            r#" navigationBack="back""#
        } else {
            ""
        };
        let heading = if heading.starts_with('h') {
            format!("{heading} date")
        } else {
            heading.into()
        };
        let page = if extra.starts_with("column") && !extra.contains("menu") {
            // A plain popover needs one stable target outside any loop.
            "column navigationKey=`${top(nav).id}`:"
        } else {
            "for e in stack(nav) key=e.id:\n        column navigationKey=`${e.id}`:"
        };
        let menu = if extra.starts_with("column") {
            r#"          button "Open" popovertarget="info""#
        } else if extra.starts_with("dialog") {
            r#"          button "Open" commandfor="details" command="show-modal""#
        } else if action.contains("more") {
            r#"          column id="more" popover="auto" role="menu":
            button "Later" press=next popovertarget="more" popovertargetaction="hide"
"#
        } else {
            ""
        };
        check(
            &format!(
                r#"routes nav:
  home "/"
component App:
  state date = "Today"
  action next:
    date = "Tomorrow"
  view:
    main navigationKey=`${{top(nav).id}}`{back}:
      {page}
          header:
            row {role}:
              {heading}
              button "Next" testId="next" {action}
              {extra}
{menu}"#
            ),
            selected,
        );
    }
}
