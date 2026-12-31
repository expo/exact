use super::*;
#[path = "../support/announcements.rs"]
mod status;

#[test]
#[ignore = "types and taps in the published recipe on a phone or tablet simulator"]
fn combobox_keeps_the_keyboard_and_announces_each_move_once() -> Result<()> {
    let source = include_str!("../../../../contract/reference/docs/recipes/combobox.md")
        .split_once("```contract\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    let source = source.replace(
        "  view:",
        r#"  state removed = false
  state expanded = true
  action paletteKey(key: string, e: KeyboardEvent):
    if key == "Escape" && expanded && !e.isComposing:
      preventDefault()
      expanded = false
  action remove:
    removed = true
  view:"#,
    ) + r#"
      button "Commands" command="show-modal" commandfor="palette"
      dialog id="palette" aria-label="Commands":
        column padding=24:
          input role="combobox" aria-label="Command" placeholder="Find command" keydown=paletteKey aria-expanded=expanded aria-controls="commands" aria-activedescendant="save"
          if expanded:
            column role="listbox" id="commands" aria-label="Commands":
              if !removed:
                button "Save" role="option" id="save" aria-selected=true tabindex=-1
              button "Close" role="option" id="cancel" aria-selected=false tabindex=-1 command="close" commandfor="palette"
          button "Remove" retainFocus=true press=remove
"#;
    let source = source.replace(
        r#"aria-controls="options""#,
        r#"aria-controls="commands options""#,
    );
    // Leave all field delegate features off in the second product.
    let tap = r#"component App:
  state query = ""
  action edit(value: string):
    query = value
  view:
    column padding=24 gap=16:
      input value=query input=edit role="combobox" aria-label="Fruit" aria-expanded=true aria-controls="fruits" aria-activedescendant="pear"
      column id="fruits" role="listbox" aria-label="Fruits":
        button "Pear" role="option" id="pear" aria-selected=true tabindex=-1
      input value=query input=edit aria-label="Other"
"#;
    let out = tempfile::tempdir().map_err(|e| e.to_string())?;
    let build = |name: &str, app: &str| -> Result<build::Product> {
        let entry = out.path().join("app.contract");
        fs::write(&entry, app).map_err(|e| e.to_string())?;
        build::build_app_core_from(
            Options {
                simulator: true,
                development: false,
                reference: false,
            },
            name,
            &entry,
        )
    };
    let palette = build("combobox-palette", &source)?;
    let tap = build("combobox-probe", tap)?;
    let mut owned = None;
    let id = match std::env::var("EXACT_TEST_BOOTED_SIMULATOR") {
        Ok(id) => id,
        Err(_) => {
            let device = Simulator::named_for_automation("combobox-probe")?;
            let id = device.id.clone();
            owned = Some(device);
            id
        }
    };
    let token = format!("combobox-{}", std::process::id());
    let test = include_str!("Combobox.swift")
        .replace("PALETTE_ID", &palette.identifier)
        .replace("TAP_ID", &tap.identifier)
        .replace("LOG_TOKEN", &token);
    inline_observer::install(&id, &palette.bundle)?;
    inline_observer::install(&id, &tap.bundle)?;
    inline_observer::observe(&id, out.path(), &test, "Combo ")?;
    let announcements = status::announcements(&id, &token)?;
    if let Some(mut device) = owned {
        device.delete()?;
    }
    eprintln!("UIKit announcements {announcements:?}");
    assert_eq!(
        announcements,
        ["Pear", "Pear", "Apricot", "Apple", "Apricot", "Apple", "Plum", "Save", "Plum"]
    );
    Ok(())
}
