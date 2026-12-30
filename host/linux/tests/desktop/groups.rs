//! What an app without a toolbar or a grid pays for their keys.
use super::*;

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn an_app_without_a_group_searches_for_none() {
    let page = r#"component App:
  state n = 0
  action add:
    n = n + 1
  view:
    column:
      button "Add" testId="add" press=add
      row role=ROLE:
        button "Other"
      text n
"#;
    let named = r#"(n > 9 ? "toolbar" : "group")"#;
    for (role, searches) in [
        (r#""group""#, 0),
        (r#""toolbar""#, 2),
        (r#""grid""#, 2),
        (named, 2),
    ] {
        let mut page = hover::Page::pressing(&page.replace("ROLE", role), &[], Some("add"));
        page.turn();
        assert_eq!(page.state.groups.groups.scans.get(), searches, "{role}");
    }
}
