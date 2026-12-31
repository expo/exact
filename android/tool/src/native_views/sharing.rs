//! Private providers for the pictures of a share, and for the files that an app shares or shows.
//! A text or a URL needs no provider. An app with `share_target` also has an entry in the share sheet.

use exact_module_schema::android::{Component, Metadata};
use exact_plan::Plan;

pub(super) const ID: &str = "@exact/share";
pub(super) const PROVIDER: &str = include_str!("SharedPngs.kt");
pub(super) const SHOWN_ID: &str = "@exact/show-file";
pub(super) const SHOWN_PROVIDER: &str = include_str!("ShownFiles.kt");
pub(super) const LENT_FILES: &str = include_str!("LentFiles.kt");

pub(crate) fn used(plan: &Plan) -> bool {
    exact_core_plan::share_required(plan)
        && plan.actions.iter().any(|action| {
            let ops: Vec<_> = exact_plan::bytecode::instructions_of(plan.code_at(action.body))
                .flatten()
                .collect();
            exact_plan_analysis::arguments::shares_files(plan, &ops, "android")
        })
}

pub(crate) const CLASS: &str = "exact.modules.exact_share.SharedPngs";

pub(crate) const SHOWN_CLASS: &str = "exact.modules.exact_share.ShownFiles";

pub(crate) const TARGET_ID: &str = "@exact/share-target";
pub(crate) const TARGET_CLASS: &str = "exact.modules.exact_share.ShareTarget";
pub(super) const TARGET: &str =
    include_str!("../../../hybrid/app/src/main/java/exact/android/share/ShareTarget.kt");

pub(super) fn provider() -> Component {
    private(CLASS, "${applicationId}.exact-share")
}

pub(super) fn shown_provider() -> Component {
    private(SHOWN_CLASS, "${applicationId}.exact-show")
}

/// The activity that the share sheet starts. It opens `route` in the app's window and ends, so it
/// has no window, no entry in Recents and no place in the app's task.
pub(super) fn target(route: String) -> Component {
    let attributes = [
        ("excludeFromRecents", "true"),
        ("exported", "true"),
        ("taskAffinity", ""),
        ("theme", "@android:style/Theme.NoDisplay"),
    ];
    Component {
        metadata: [("exact.share".into(), Metadata::Value(route))].into(),
        filters: vec![r#"<intent-filter><action android:name="android.intent.action.SEND"/><category android:name="android.intent.category.DEFAULT"/><data android:mimeType="text/plain"/></intent-filter>"#.into()],
        ..component("activity", TARGET_CLASS, &attributes)
    }
}

fn private(class: &str, authority: &str) -> Component {
    let attributes = [
        ("authorities", authority),
        ("exported", "false"),
        ("grantUriPermissions", "true"),
    ];
    component("provider", class, &attributes)
}

fn component(element: &str, class: &str, attributes: &[(&str, &str)]) -> Component {
    let attributes = attributes.iter().map(|&(k, v)| (k.into(), v.into()));
    Component {
        element: element.into(),
        name: class.into(),
        attributes: attributes.collect(),
        metadata: Default::default(),
        properties: Default::default(),
        filters: vec![],
    }
}

#[test]
fn a_geometry_read_before_html_does_not_add_the_picture_provider() {
    for (call, expected) in [
        (r#"share(text="Notes", html=body)"#, false),
        (r##"share(text="Notes", files=["#card"], html=body)"##, true),
    ] {
        let plan = contract::compile(&format!(
            r#"component App:
  action send:
    let box = frame("card")
    let body = box.width > 0 ? "<b>Notes</b>" : "Notes"
    {call}
  view:
    button "Share" id="card" press=send
"#
        ))
        .unwrap();
        assert_eq!(used(&plan), expected, "{call}");
    }
}

#[test]
fn only_a_share_that_can_name_a_file_links_the_file_provider() {
    for (guard, files, linked) in [
        (
            "page.canShareFiles",
            r#"["app:/data/notes.txt"]"#,
            [true, true],
        ),
        ("page.canShare", r##"["#card"]"##, [true, false]),
        ("page.canShare", r##"["#card", path]"##, [true, true]),
        (
            r#"page.platform == "web""#,
            r#"["app:/data/notes.txt"]"#,
            [false, false],
        ),
    ] {
        let plan = contract::compile(&format!(
            r##"type Page = {{ canShare: bool, canShareFiles: bool, platform: string }}
component App:
  resource page = exactPage() as shape Page
  state path = "app:/data/notes.txt"
  action send:
    if {guard}:
      share(files={files})
    else:
      share(text="Notes")
    path = "app:/data/more.txt"
  view:
    button("Share", id="card", press=send)
"##
        ))
        .unwrap();
        assert_eq!(
            [used(&plan), crate::lends_files(&plan)],
            linked,
            "{guard} {files}"
        );
    }
}
