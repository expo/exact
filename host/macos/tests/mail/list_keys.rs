use super::exercise_list_fixture;

pub(super) fn exercise_keys(worker: bool) {
    exercise_list_fixture(
        worker,
        "Keys",
        include_str!("keys.contract"),
        include_str!("KeysWindow.swift"),
    );
    exercise_list_fixture(
        worker,
        "Tab",
        include_str!("tab.contract"),
        include_str!("TabWindow.swift"),
    );
    exercise_list_fixture(
        worker,
        "Release",
        include_str!("release.contract"),
        include_str!("ReleaseWindow.swift"),
    );
    exercise_list_fixture(
        worker,
        "Option",
        include_str!("option.contract"),
        include_str!("OptionWindow.swift"),
    );
    // A key handler can remove the focused editor without requesting focus or blur.
    exercise_list_fixture(
        worker,
        "Dismiss",
        r#"component App:
  state rows = range(80)
  state open = true
  state query = ""
  state keys = ""
  state log = ""
  state palette = false
  action edit(k: string):
    keys = keys + k
    if k == "Escape":
      open = false
  action listKey(k: string):
    if k == "p":
      palette = true
    else:
      log = log + k
  action paletteKey(k: string):
    log = log + "P" + k
    palette = false
  view:
    column:
      if open:
        input(bind=query, keydown=edit, testId="field", aria-label="Find", width=180, height=30)
      if palette:
        row keydown=paletteKey:
          text "Choose"
      column keydown=listKey:
        text(log, testId="log")
        text(query, testId="query")
        text(keys, testId="keys")
        list virtualized=true width=320 height=180:
          for i in rows key=i:
            row height=40:
              text `Row ${i}`
"#,
        include_str!("DismissWindow.swift"),
    );
}
