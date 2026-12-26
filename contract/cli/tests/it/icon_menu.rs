//! LLP 1133.023 D1: a button or a link in the menu of the app's icon.

use exact_core_plan::{native_tables::literal_string, BindingKey};
use exact_kernel_style::PropId;

fn placement(tag: &str, value: &str) -> Result<String, String> {
    let link = if tag == "link" { "href=\"/\"" } else { "" };
    let source =
        format!("component App:\n  view:\n    {tag} \"Review\" {link} -exact-menu=\"{value}\"\n");
    let plan = contract::compile(&source).map_err(|errors| format!("{errors:?}"))?;
    let bound = plan
        .bindings
        .iter()
        .find(|b| b.is_prop(PropId::MenuPlacement))
        .unwrap();
    Ok(literal_string(&plan, bound.expr).unwrap().to_owned())
}

#[test]
fn icon_and_dock_name_one_menu_which_also_takes_links() {
    for (value, carried) in [
        ("icon", "dock"),
        ("dock", "dock"),
        (" file  icon ", "file dock"),
        (
            "icon separator menu(My icon  menu)",
            "dock separator menu(My icon  menu)",
        ),
    ] {
        assert_eq!(
            placement("button", value).as_deref(),
            Ok(carried),
            "{value}"
        );
    }
    for value in ["icon", "dock"] {
        assert_eq!(placement("link", value).as_deref(), Ok("dock"));
    }
    for (tag, value) in [
        ("button", "icon dock"),
        ("button", "icon icon"),
        ("button", "icon search"),
        ("link", "file"),
        ("link", "file icon"),
        ("link", "status"),
        ("link", "selection"),
        ("text", "icon"),
    ] {
        let refused = placement(tag, value).unwrap_err();
        assert!(
            refused.contains("lower-menu-placement"),
            "{tag} {value}: {refused}"
        );
    }
}

const NOTES: &str = r#"type Note = {
  id: string,
  title: string,
}
collection notes: Note key id origin:
  order (id)
component Notes:
  action add:
    write notes.add(Note(title="New"))
  view:
    column:
      button "Add note" press=add -exact-menu="PLACE"
      list virtualized=true height=384 estimated-item-height=48:
        for n in notes:
          row height=48:
            text n.title
"#;

#[test]
fn an_ios_app_with_collections_refuses_icon_and_keeps_dock() {
    let dir = std::env::temp_dir().join(format!("exact3-icon-menu-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.contract");
    let check = |place: &str, host: &str| {
        std::fs::write(&path, NOTES.replace("PLACE", place)).unwrap();
        contract::compile_path_ported_for_target(&path, host).map(drop)
    };
    for place in ["icon", "menu(icon)  icon", "file icon separator"] {
        let errors = check(place, "ios").unwrap_err();
        assert!(
            errors.iter().any(|e| e.id == "lower-menu-placement"
                && e.message.contains("without collections")
                && e.span.line == 12),
            "{place}: {errors:?}"
        );
        check(place, "macos").unwrap();
    }
    for place in ["dock", "menu(My icon)"] {
        check(place, "ios").unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
