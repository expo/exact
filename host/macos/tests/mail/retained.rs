#[test]
#[ignore = "runs the offscreen AppKit split view on the worker"]
fn retained_position_on_split() {
    exercise_split(true);
}

#[test]
#[ignore = "runs the offscreen AppKit split view on the main thread"]
fn retained_split_on_main() {
    exercise_split(false);
}

fn exercise_split(worker: bool) {
    super::exercise_list_fixture(
        worker,
        "Retained",
        r#"routes nav:
  home "/" split width=280 minWidth=800:
    detail "/detail"
component App:
  state loaded = false
  state query = ""
  state title = ""
  action open:
    nav = push(nav, "/detail")
    loaded = true
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` position="absolute" inset=0:
          if e.name == "home":
            input bind=query aria-label="Filter" testId="filter"
            button "Open" press=open testId="open"
            if loaded:
              list testId="rows" listStyle="none" virtualized=true initial-item-count=4 estimated-item-height=90 width=240 height=360 flex-shrink=0 scrollTop=4500:
                for i in range(100) key=i:
                  row height=90:
                    text `Row ${i}` testId=`row-${i}`
          else:
            input bind=title aria-label="Title" testId="title"
"#,
        include_str!("RetainedWindow.swift"),
    );
}
