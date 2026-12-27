//! exact3's menu rule's build note: a row of a menu whose `popovertarget` names a popover
//! that is no menu is noted, saying where it opens (`commandfor` too); a submenu, a hide (any
//! case), a confirmation, a role the source doesn't settle and a button outside a menu are
//! not.

const APP: &str = r#"component App
  view
    column
      button popovertarget="message-menu" testId="opener"
        text "Message"
      column id="message-menu" popover="auto" role="menu"
        button popovertarget="picker"
          text "Add Reaction"
        button popovertarget="more"
          text "More"
        button popovertarget="message-menu" popovertargetaction="hide"
          text "Close"
        button commandfor="picker" command="show-popover"
          text "Pick (command)"
        button popovertarget="picker" popovertargetaction="HIDE"
          text "Hide the picker"
        button popovertarget="confirm"
          text "Delete…"
        button popovertarget="unsure"
          text "Unsure"
        button commandfor="" popovertarget="picker"
          text "Pick (no command target)"
      column id="more" popover="auto" role="menu"
        button
          text "Deep"
      column id="confirm" popover="auto" role="alertdialog" aria-label="Delete?"
        text "Delete?"
        button popovertarget="confirm" popovertargetaction="hide"
          text "Cancel"
      column id="unsure" popover="auto" role=(1 > 0 ? "menu" : "list")
        button
          text "x"
      column id="picker" popover="auto"
        button popovertarget="picker" popovertargetaction="hide"
          text "Done"
      button popovertarget="picker"
        text "Pick"
"#;

#[test]
fn a_menu_rows_popover_that_is_no_menu_is_noted_where_it_opens() {
    let (result, warnings) = contract::compile_warned(APP);
    result.unwrap_or_else(|e| panic!("{e}"));
    let notes: Vec<(String, u32)> = warnings
        .iter()
        .map(|w| (w.id.clone(), w.span.line))
        .collect();
    assert_eq!(
        notes,
        vec![
            ("lower-menu-row-popover".to_string(), 7),
            ("lower-menu-row-popover".to_string(), 13),
            ("lower-menu-row-popover".to_string(), 21)
        ],
        "the picker's three rows, by popovertarget, by commandfor, and by popovertarget past an empty commandfor: {warnings:?}"
    );
    let message = &warnings[0].message;
    assert!(
        message.starts_with("note: ") && message.contains("menu's own invoker"),
        "{message}"
    );
}

/// A target two arms declare differently (a menu in one, no menu in the
/// other) is unsettled: no note.
#[test]
fn a_target_two_arms_declare_differently_earns_no_note() {
    let (result, warnings) = contract::compile_warned(
        "component App\n  state a = true\n  view\n    column\n      column id=\"menu\" popover=\"auto\" role=\"menu\"\n        button popovertarget=\"next\"\n          text \"Next\"\n      if a\n        column id=\"next\" popover=\"auto\" role=\"menu\"\n          button\n            text \"x\"\n      else\n        column id=\"next\" popover=\"auto\"\n          text \"y\"\n",
    );
    result.unwrap_or_else(|e| panic!("{e}"));
    assert!(
        warnings.iter().all(|w| w.id != "lower-menu-row-popover"),
        "{warnings:?}"
    );
}

#[test]
fn menu_indicator_follows_the_same_button() {
    use crate::exact_runner::{Kernel, Runner};
    use exact_kernel_style::PropId;
    let source = r#"type Viewport = {
  width: number,
}
component App:
  resource viewport = exactViewport() as shape Viewport
  derive compact = viewport.width < 500
  state checked = false
  action flip:
    checked = !checked
  view:
    row:
      button testId="group" appearance="auto" aria-label="Group by" popovertarget="choices" -exact-menu-indicator=(compact ? "hidden" : "visible"):
        if compact:
          image "symbol:sf/square.stack"
        else:
          text "Frequency"
      button "Sort" testId="sort" popovertarget="choices" -exact-menu-indicator=(compact ? "visible" : "automatic")
      button "More" testId="more" popovertarget="choices" -exact-menu-indicator="visible"
      button "Default" testId="default" popovertarget="choices"
      column id="choices" popover="auto" role="menu":
        button "Toggle" role="menuitemcheckbox" aria-checked=checked press=flip popovertarget="choices" popovertargetaction="hide"
"#;
    let dir = std::env::temp_dir().join(format!("exact-menu-indicator-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.contract");
    let compile = |host, input: &str| {
        std::fs::write(&path, input).unwrap();
        match contract::compile_path_ported_for_target(&path, host) {
            Ok(contract::PortCompiled::Ordinary(plan, _)) => Ok(plan),
            Ok(_) => panic!("expected an ordinary plan"),
            Err(e) => Err(e[0].message.clone()),
        }
    };
    for host in ["ios", "macos"] {
        let plan = compile(host, source).unwrap();
        let mut r =
            Runner::boot(plan, (), Kernel::with_monospace(), Default::default(), "/").unwrap();
        let group = r.core_node(r.kernel().find_by_test_id("group")[0]);
        let arrow = "symbol:sf/chevron.down";
        for width in [800.0, 320.0, 800.0] {
            r.set_viewport(width, 600.0).unwrap();
            let k = r.kernel();
            let images = |name| {
                let ids = k.find_by_test_id(name);
                assert_eq!(ids.len(), 1, "{host} {width} {name}");
                if name == "group" {
                    assert_eq!(r.core_node(ids[0]), group);
                }
                k.node(ids[0])
                    .unwrap()
                    .children()
                    .into_iter()
                    .filter_map(|id| k.node(id).unwrap().props.str(PropId::ImageSource))
                    .collect::<Vec<_>>()
            };
            assert_eq!(images("more"), [arrow]);
            assert!(images("default").is_empty());
            if width < 500.0 {
                assert_eq!(images("group"), ["symbol:sf/square.stack"]);
                assert_eq!(images("sort"), [arrow]);
            } else {
                assert_eq!(images("group"), [arrow]);
                assert!(images("sort").is_empty());
            }
        }
    }
    for (host, input) in [
        ("android", source.to_owned()),
        ("web", source.to_owned()),
        ("ios", source.replace("hidden", "visible")),
        ("ios", source.replace("visible", "always")),
        ("macos", source.replace("role=\"menu\"", "")),
    ] {
        let e = compile(host, &input).err().unwrap();
        assert!(e.contains("-exact-menu-indicator"), "{e}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
