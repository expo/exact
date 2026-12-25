use super::*;
use crate::Host;

const CONTEXT: &str = r#"component App:
  state target = "none"
  state saved = 0
  state calm = false
  action aim(id: string):
    if calm:
      preventDefault()
    target = id
  action save:
    saved = saved + 1
  action hush:
    calm = !calm
  view:
    column contextmenu=aim("page") testId="page" width=300 height=300:
      for id in ["A", "B"] key=id:
        row contextmenu=aim(id) contextPopover="actions" aria-label=target:
          button id testId=`in-${id}`
      row contextPopover="actions":
        button "Menu only" testId="bare"
      button "Locked" disabled=true testId="locked"
      button "Hush" press=hush testId="hush"
      text target testId="target"
      text `${saved}` testId="saved"
      column id="actions" popover="auto" role="menu" position="absolute":
        button "Save" role="menuitem" press=save popovertarget="actions" popovertargetaction="hide" testId="save"
"#;

fn menu_host() -> Host {
    let plan = contract::compile(CONTEXT).unwrap();
    let mut host = Host::boot_product(plan, "/", (), (), (360, 400), api::desktop_links()).unwrap();
    host.frame().unwrap();
    host
}

#[test]
fn seeded_a_context_menu_opens_for_the_closest_element_that_names_one() {
    let mut host = menu_host();
    let save = host.find("save").unwrap();
    for (hit, target, opens) in [
        ("in-A", "A", true),
        ("in-B", "B", true),
        ("bare", "page", true),
        ("hush", "page", false),
        ("locked", "page", false),
    ] {
        host.ask_context(host.find(hit).unwrap(), [40, 50, 0, 0])
            .unwrap();
        let stage = host.stage();
        let shown = stage.controls.iter().find(|c| c.node == save);
        assert_eq!(shown.is_some(), opens, "{hit}");
        assert!(shown.is_none_or(|c| (c.rect.x, c.rect.y) == (40, 50)));
        host.present(stage).unwrap();
        assert_eq!(host.text("target").as_deref(), Some(target), "{hit}");
        if opens {
            host.press(save).unwrap();
            host.frame().unwrap();
            assert!(!host.stage().controls.iter().any(|c| c.node == save));
        }
    }
    assert_eq!(host.text("saved").as_deref(), Some("3"));
}

#[test]
fn seeded_a_context_menu_turns_back_at_the_edge_and_honours_prevent_default() {
    let mut host = menu_host();
    let (row, save) = (host.find("in-A").unwrap(), host.find("save").unwrap());
    host.ask_context(row, [350, 390, 0, 0]).unwrap();
    let rect = |host: &mut Host| {
        let stage = host.stage();
        let rect = stage.controls.iter().find(|c| c.node == save);
        let rect = rect.map(|c| c.rect);
        host.present(stage).unwrap();
        rect
    };
    let edge = rect(&mut host).unwrap();
    assert!(edge.x + edge.w <= 360 && edge.y + edge.h <= 390, "{edge:?}");
    // Unrelated state leaves it open. Escape closes it.
    host.press(host.find("hush").unwrap()).unwrap();
    assert_eq!(rect(&mut host), Some(edge));
    host.key(crate::Key::Named("Escape")).unwrap();
    assert_eq!(rect(&mut host), None);
    host.ask_context(row, [40, 50, 0, 0]).unwrap();
    assert_eq!(rect(&mut host), None);
    assert_eq!(host.text("target").as_deref(), Some("A"));
}
