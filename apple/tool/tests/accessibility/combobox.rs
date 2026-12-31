use super::*;
#[path = "../support/announcements.rs"]
mod status;

#[test]
#[ignore = "types and taps in the published recipe on a phone or tablet simulator"]
fn combobox_keeps_the_keyboard_and_announces_each_move_once() -> Result<()> {
    let out = tempfile::tempdir().map_err(|e| e.to_string())?;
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
  action remove:
    removed = true
  view:"#,
    ) + r#"
      button "Commands" command="show-modal" commandfor="palette"
      dialog id="palette" aria-label="Commands":
        column padding=24:
          input role="combobox" aria-label="Command" placeholder="Find command" aria-expanded=true aria-controls="commands" aria-activedescendant="save"
          column role="listbox" id="commands" aria-label="Commands":
            if !removed:
              button "Save" role="option" id="save" aria-selected=true tabindex=-1
            button "Close" role="option" id="cancel" aria-selected=false tabindex=-1 command="close" commandfor="palette"
          button "Remove" retainFocus=true press=remove
"#;
    let entry = out.path().join("app.contract");
    fs::write(&entry, source).map_err(|e| e.to_string())?;
    let product = build::build_app_core_from(
        Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "combobox-probe",
        &entry,
    )?;
    let mut owned = None;
    let id = match std::env::var("EXACT_TEST_BOOTED_SIMULATOR") {
        Ok(id) => id,
        Err(_) => {
            let device = Simulator::named_for_automation("combobox")?;
            let id = device.id.clone();
            owned = Some(device);
            id
        }
    };
    let token = format!("combo-{}", std::process::id());
    let test = include_str!("Combobox.swift")
        .replace("BUNDLE_ID", &product.identifier)
        .replace("LOG_TOKEN", &token);
    inline_observer::install(&id, &product.bundle)?;
    inline_observer::observe(&id, out.path(), &test, "Combo ")?;
    let announcements = status::announcements(&id, &token)?;
    if let Some(mut device) = owned {
        device.delete()?;
    }
    eprintln!("UIKit announcements {announcements:?}");
    assert_eq!(
        announcements,
        ["Apricot", "Apple", "Apricot", "Apple", "Plum", "Save", "Plum"]
    );
    Ok(())
}
