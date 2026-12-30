//! Cards that hold a copy of a child that reads the viewport, and cards in a `dialog`.

use super::bare_actions::{shares_alike, uses};
use super::{accepted, boot, find_by_test_id, same, snap_tree};
use exact_runner::Event;

use super::exact_runner;

const NOTES: &str = r#"type Viewport = { width: number }
component App:
  state log = ""
  action pick(id: string):
    log = `${log}${id}`
  view:
    column:
      text log
      Card(title="a", pick=pick)
      Card(title="b", pick=pick)
      column a11y-merge=true testId="merged":
        Card(title="c", pick=pick)
component Note(note: string):
  resource viewport = exactViewport() as shape Viewport
  derive size = viewport.width > 600 ? "wide" : "narrow"
  view:
    row role="note":
      text `${note} ${size}` aria-label=`${note} is ${size}`
      if viewport.width > 600:
        text `${viewport.width}`
component Card(title: string, pick: action(string)):
  state taps = 0
  action tap:
    taps = taps + 1
    pick(title)
  view:
    column:
      button press=tap testId=title appearance="none":
        text `${title}${taps}`
      Note(note=title)
      if taps > 0:
        Note(note=`${title} again`)
"#;

#[test]
fn a_copied_child_reads_the_viewport_of_now() {
    let source = NOTES.replace(
        "      column a11y-merge=true testId=\"merged\":\n        Card(title=\"c\", pick=pick)\n",
        "      Card(title=\"c\", pick=pick)\n",
    );
    shares_alike("notes", &source, &[("Card", 3)]);
    let (shared, inline) = accepted(&source);
    assert_eq!(shared.resources.len(), 1);
    let [mut a, mut b] = [shared, inline].map(|plan| boot(plan.redecode().unwrap()).unwrap());
    for (step, width) in [601., 600., 1024., 320.].into_iter().enumerate() {
        a.set_viewport(width, 800.).unwrap();
        b.set_viewport(width, 800.).unwrap();
        same(&mut a, &mut b, &format!("at {width}")).unwrap();
        let card = ["a", "b", "a", "c"][step];
        let button = find_by_test_id(&a, card).unwrap();
        a.dispatch(button, Event::Press).unwrap();
        b.dispatch(button, Event::Press).unwrap();
        same(&mut a, &mut b, &format!("{card} pressed at {width}")).unwrap();
    }
}

/// The label of an element that merges its text belongs to the caller, which cannot see the
/// viewport of a child in a shared body.
#[test]
fn a_merged_label_with_the_viewport_of_a_child_reads_as_expanded() {
    let source = r#"type Viewport = { width: number }
component App:
  view:
    column:
      Panel(name="a")
      Panel(name="b")
      column a11y-merge=true:
        Card(name="c")
component Panel(name: string):
  view:
    column a11y-merge=true testId=name:
      text name
      Card(name=name)
component Card(name: string):
  view:
    column:
      text name
      Note()
component Note:
  resource viewport = exactViewport() as shape Viewport
  view:
    row role="note":
      text `${viewport.width}`
"#;
    let (shared, inline) = accepted(source);
    let [mut a, mut b] = [shared, inline].map(|plan| boot(plan.redecode().unwrap()).unwrap());
    for width in [601., 320.] {
        a.set_viewport(width, 800.).unwrap();
        b.set_viewport(width, 800.).unwrap();
        same(&mut a, &mut b, &format!("at {width}")).unwrap();
    }
}

const DIALOGS: &str = r#"component App:
  state log = ""
  action pick(id: string):
    log = `${log}${id}`
  view:
    column:
      text log
      button "Open" commandfor="one" command="show-modal" testId="open"
      Card(title="a", pick=pick)
      dialog id="one" aria-label="One":
        Card(title="b", pick=pick)
      dialog id="two" aria-label="Two" closedby="any":
        column:
          Card(title="c", pick=pick)
          for id in ["d", "e"] key=id:
            Card(title=id, pick=pick)
          button "Close" commandfor="two" command="close"
component Card(title: string, pick: action(string)):
  state taps = 0
  action tap:
    taps = taps + 1
    pick(title)
  view:
    column:
      button press=tap testId=title:
        text `${title}${taps}`
      if taps > 1:
        input aria-label=title testId=`${title}-field`
test "in and out of the dialogs":
  tap "a"
  tap "b"
  tap "b"
  tap "d"
  tap "e"
  tap "open"
  tap "c"
"#;

#[test]
fn a_card_in_a_dialog_shares_the_body_of_the_page() {
    shares_alike("dialogs", DIALOGS, &[("Card", 4)]);
}

/// The web finds the dialog that a button closes among the elements around the button, so the
/// button has to be in the dialog's own tree.
#[test]
fn a_button_that_closes_its_dialog_stays_in_it() {
    let page = |dialog: &str| {
        format!(
            r#"component App:
  view:
    column:
      Frame():
        text "a"
      Frame():
        text "b"
      dialog id="one" aria-label="One":
        column:
{dialog}component Frame:
  slot
  view:
    column padding=4:
      children
component Done(label: string):
  view:
    button label commandfor="one" command="close" appearance="none"
component Foot(label: string):
  view:
    row:
      Done(label=label)
"#
        )
    };
    for (dialog, frames) in [
        ("          Frame():\n            text \"c\"\n", 3),
        (
            "          Done(label=\"x\")\n          Done(label=\"y\")\n",
            2,
        ),
        (
            "          Foot(label=\"x\")\n          Foot(label=\"y\")\n",
            2,
        ),
        ("          Frame():\n            Done(label=\"x\")\n", 2),
        (
            "          Frame():\n            button \"x\" commandfor=\"one\" command=\"close\"\n",
            2,
        ),
    ] {
        shares_alike(dialog, &page(dialog), &[("Frame", frames)]);
    }
}

#[test]
fn an_alert_keeps_its_own_rows() {
    let source = r#"component App:
  state asked = 0
  action ask:
    asked = asked + 1
  view:
    column:
      Line(label="a")
      Line(label="b")
      dialog id="sure" role="alertdialog" aria-label="Sure?":
        Line(label="c")
        button "Yes" press=ask commandfor="sure" command="close"
        button "No" commandfor="sure" command="close"
component Line(label: string):
  view:
    text label
"#;
    let (shared, _) = accepted(source);
    assert_eq!(uses(&shared), [("Line", 2)]);
}

/// The web finds the element that a constant reference names in the tree of the reference, which
/// a shared body is not part of. A page that names nothing shares each of these components.
#[test]
fn a_component_with_an_id_that_the_page_names_stays_inline() {
    let page = |named: &str, id: &str, calls: &str, body: &str| {
        format!(
            r#"type Viewport = {{ width: number }}
component App:
  state log = ""
  action pick(id: string):
    log = `${{log}}${{id}}`
  view:
    column:
      text log
      column role="region" {named}="{id}":
        text "region"
{calls}{body}"#
        )
    };
    let two = "      Box(id=\"a\", pick=pick)\n      Box(id=\"b\", pick=pick)\n";
    let dialog = "      dialog id=\"d\" aria-label=\"D\":\n        Box(id=\"a\", pick=pick)\n        Box(id=\"b\", pick=pick)\n";
    for (name, calls, body) in [
        (
            "in a dialog",
            dialog,
            "component Box(id: string, pick: action(string)):\n  view:\n    column:\n      text id id=id\n      button press=pick(id) testId=id appearance=\"none\":\n        text \"go\"\n",
        ),
        (
            "a statement",
            two,
            "component Box(id: string, pick: action):\n  action go:\n    pick(id)\n  view:\n    column:\n      text id id=id\n      button press=go testId=id appearance=\"none\":\n        text \"go\"\n",
        ),
        (
            "a list",
            two,
            "component Box(id: string, pick: action(string)):\n  view:\n    list id=id height=90:\n      button press=pick(id) testId=id appearance=\"none\":\n        text id\n",
        ),
        (
            "a child that reads the viewport",
            two,
            "component Box(id: string, pick: action(string)):\n  view:\n    column id=id:\n      button press=pick(id) testId=id appearance=\"none\":\n        text id\n      Wide()\ncomponent Wide:\n  resource viewport = exactViewport() as shape Viewport\n  view:\n    row role=\"note\":\n      text `${viewport.width}`\n",
        ),
    ] {
        shares_alike(name, &page("aria-label", "x", calls, body), &[("Box", 2)]);
        let (plan, _) = accepted(&page("aria-labelledby", "b", calls, body));
        assert!(plan.component_uses.is_empty(), "{name}: {:?}", uses(&plan));
    }
}

#[test]
fn tied_component_calling_authored_bare_action_in_statement_preserves_external_id_target() {
    let src = r#"component App:
  state log = ""
  action pick(id: string):
    log = `${log}${id}`
  view:
    column:
      text log
      column role="region" aria-labelledby="b":
        text "region"
      Box(id="a", pick=pick)
      Box(id="b", pick=pick)
component Box(id: string, pick: action):
  action go:
    pick(id)
  view:
    column:
      text id id=id
      button press=go testId=id appearance="none":
        text "go"
"#;
    shares_alike("tied bare action statement", src, &[]);
}

/// A native sheet that holds one `scroll` is a flex column, also when a component draws it.
#[test]
fn a_sheet_that_a_component_scrolls_stays_a_column() {
    let arms = "    if long:\n      scroll max-height=300:\n        text title\n    else:\n      scroll max-height=90:\n        text title\n";
    for (view, uses) in [
        ("    scroll max-height=300:\n      text title\n", 4),
        (arms, 4),
        ("    column:\n      text title\n", 4),
    ] {
        let source = format!(
            r#"component App:
  state long = true
  view:
    column:
      dialog id="one" aria-label="One":
        Body(title="a", long=long)
      dialog id="two" aria-label="Two":
        if long:
          Body(title="b", long=long)
        else:
          Body(title="c", long=long)
      Body(title="d", long=long)
component Body(title: string, long: bool):
  view:
{view}"#
        );
        shares_alike(view, &source, &[("Body", uses)]);
    }
}

#[test]
fn nested_injects_read_defaults_and_providers_apart_from_local_names() {
    let page = r#"component App:
  view:
    column:
      Card(label="a")
      Card(label="b")
component Card(label: string):
  state title = "local"
  view:
    row:
      text title
      Badge(label=label)
component Badge(label: string):
  inject:
    title: string = "default"
  view:
    text `${label} ${title}`
"#;
    let both = &[("Badge", 1), ("Card", 2)];
    shares_alike("default", page, both);
    let root = page.replace(
        "  view:\n    column:",
        r#"  state caption = "root"
  action change:
    caption = "changed"
  provide:
    title = caption
  view:
    column:
      button "Change" testId="change" press=change"#,
    );
    let press = "test \"change\":\n  tap \"change\"\n";
    shares_alike("page state", &format!("{root}{press}"), both);
    let routed = format!("routes nav:\n  home \"/\"\n{root}{press}");
    shares_alike("page state beside a router", &routed, both);
    let override_title = root.replace("      Card(label=\"b\")", "      Pane()")
        + r#"component Pane:
  provide:
    title = "near"
  view:
    Card(label="b")
"#;
    shares_alike(
        "nearer provider",
        &format!("{override_title}{press}"),
        &[("Badge", 2)],
    );
}

/// A copied helper or a constant condition expands the body that holds the nested call.
#[test]
fn an_expanded_body_supplies_the_injects_of_its_nested_calls() {
    let page = r#"component App:
  state caption = "root"
  action change:
    caption = "changed"
  provide:
    title = caption
  view:
    column:
      button "Change" testId="change" press=change
      Card(label="a")
      Card(label="b")
component Card(label: string):
  state own = "local"
  view:
    column:
      text own
      Note(label=label)
      Badge(label=label)
component Note(label: string):
  view:
    text label role="note"
component Badge(label: string):
  inject:
    title: string
  view:
    text `${label} ${title}`
test "change":
  tap "change"
"#;
    let both = &[("Badge", 1), ("Card", 2)];
    shares_alike("copied helper", page, both);
    let forwarded = page.replace(
        "component Card(label: string):",
        "component Card(label: string):\n  inject:\n    title: string",
    );
    shares_alike("forwarded", &forwarded, both);
    let settled = page.replace(
        "      Note(label=label)",
        "      if true:\n        text \"always\"",
    );
    shares_alike("constant condition", &settled, both);
}

#[test]
fn a_framed_image_reads_the_source_at_each_call() {
    let page = r#"component App:
  state path = "/one.png"
  action change:
    path = "/three.png"
  view:
    column:
      button "Change" testId="change" press=change
      Photo(src=path)
      Photo(src="/two.png")
component Photo(src: string):
  view:
    row:
      image src
test "change":
  tap "change"
"#;
    shares_alike("photo", page, &[("Photo", 2)]);
}

#[test]
fn a_symbol_passed_through_a_component_keeps_its_role() {
    let page = r#"component App:
  view:
    column:
      Card(src="symbol:gear")
      Card(src="/photo.png")
component Card(src: string):
  view:
    row:
      Photo(src=src)
component Photo(src: string):
  view:
    row:
      image src
"#;
    shares_alike("forwarded symbol", page, &[]);
    let template = page.replace(r#""symbol:gear""#, r#"`symbol:${"gear"}`"#);
    shares_alike("template", &template, &[]);
    let tinted = page
        .replace("App:\n", "App:\n  state role = \"search\"\n")
        .replace(r#""symbol:gear""#, "`symbol:${role}`")
        .replace("image src", "image src color=\"red\"");
    shares_alike("computed role", &tinted, &[]);
    let unknown = page.replace("symbol:gear", "symbol:gearr");
    super::assert_both_refused(
        super::compile_both_source(&unknown).unwrap(),
        "lower-attr-value",
    );
}

#[test]
fn a_framed_media_query_follows_the_pages_viewport() {
    let page = r#"component App:
  view:
    column:
      Card(label="a")
      Card(label="b")
component Card(label: string):
  state count = 0
  view:
    row opacity=1:
      @media (min-width: 600px):
        opacity=0.5
      text `${label}${count}`
"#;
    let (shared, inline) = accepted(page);
    assert_eq!(uses(&shared), [("Card", 2)]);
    assert_eq!(shared.resources.len(), 1);
    let [mut a, mut b] = [shared, inline].map(|plan| boot(plan.redecode().unwrap()).unwrap());
    for width in [599., 600., 599.] {
        a.set_viewport(width, 800.).unwrap();
        b.set_viewport(width, 800.).unwrap();
        same(&mut a, &mut b, &format!("at {width}")).unwrap();
    }
}

const CONTAINERS: &str = r#"component App:
  state log = ""
  state ids = ["g", "h"]
  action pick(id: string):
    log = `${log}${id}`
  action turn:
    ids = ["h", "g", "i"]
  view:
    column:
      text log
      button "Turn" press=turn testId="turn"
      ul:
        Card(title="a", pick=pick)
        li:
          Card(title="b", pick=pick)
      ol:
        Card(title="c", pick=pick)
        li:
          column:
            Card(title="d", pick=pick)
      table:
        tr:
          th:
            Card(title="e", pick=pick)
          td:
            Card(title="f", pick=pick)
      list listStyle="none":
        for id in ids key=id:
          Card(title=id, pick=pick)
component Card(title: string, pick: action(string)):
  state taps = 0
  action tap:
    taps = taps + 1
    pick(title)
  view:
    column:
      button press=tap testId=title appearance="none":
        text `${title}${taps}`
test "each place":
  tap "a"
  tap "b"
  tap "c"
  tap "d"
  tap "e"
  tap "f"
  tap "g"
  tap "turn"
  tap "g"
  tap "i"
"#;

#[test]
fn cards_in_lists_and_table_cells_share_one_body() {
    shares_alike("containers", CONTAINERS, &[("Card", 7)]);
}

/// The list reads its rows' height, margins and flow from the row's own element.
#[test]
fn a_list_that_reads_its_rows_keeps_them_inline() {
    let page = |list: &str, style: &str| {
        format!(
            r#"component App:
  state ids = ["a", "b"]
  action move(id: string, before: option<string>):
    ids = ["b", "a"]
  view:
    column:
      list id="rows" listStyle="none" {list}:
        for id in ids key=id:
          Row(name=id)
      column:
        Row(name="c")
        Row(name="d")
{style}component Row(name: string):
  view:
    column width=80 height=60 margin-top=4:
      text name
"#
        )
    };
    for list in [
        "virtualized=true height=300",
        "display=\"flex\" flex-wrap=\"wrap\" reorderdrop=move",
    ] {
        shares_alike(list, &page(list, ""), &[("Row", 2)]);
    }
}

#[test]
fn web_mounted_references_admits_plain_dialog_ids_while_preserving_default_native_commandfor_alertdialog_and_cache(
) {
    let source = r#"component App:
  view:
    column:
      Shell(helper="outside"):
        input id="f0" aria-label="f0"
      dialog id="edit" aria-label="Edit":
        column:
          Shell(helper="d1"):
            input id="f1" aria-label="f1"
          Shell(helper="d2"):
            input id="f2" aria-label="f2"
          Shell(helper="cmd"):
            button "Close" commandfor="edit" command="close" appearance="none"
          ComboInput(id="c1")
          ComboInput(id="c2")
      dialog id="sure" role="alertdialog" aria-label="Sure?":
        Line(label="alert")
        button "No" commandfor="sure" command="close"
      button "Menu" popovertarget="m" appearance="none"
      column id="m" popover="auto":
        text "item"
      Line(label="l1")
      Line(label="l2")
component Shell(helper: string):
  slot
  view:
    column width="100%":
      children
      if helper != "":
        text helper
component ComboInput(id: string):
  view:
    input id=id aria-label=id aria-controls=`${id}-menu`
component Line(label: string):
  view:
    text label
"#;
    let file = contract_syntax::parse(source).unwrap();
    let checked = contract_types::check(&file, contract_lower::is_module_tag).unwrap();
    let analysis = contract_analyze::check(&checked).unwrap();
    let inline = contract_lower::lower_inline(&checked, &analysis, None).unwrap();
    let lower_with = |web_target: bool, mounted_refs: bool| {
        let mut opts = contract_lower::LowerOptions::default();
        opts.web_target = web_target;
        opts.web_mounted_references = mounted_refs;
        let (plan, _) = contract_lower::lower_all_with_options(
            &checked,
            &analysis,
            None,
            false,
            contract_lower::Profile::default(),
            None,
            contract_lower::ComponentTier::Frames,
            opts,
            None,
        )
        .unwrap();
        plan
    };

    // 1. Default / disabled (web_target=true, web_mounted_references=false) and non-web targets
    //    keep dialog ids and alertdialog inline.
    let off_plan = lower_with(true, false);
    assert_eq!(
        uses(&off_plan),
        [("Line", 2)],
        "disabled mounted_refs keeps dialog ids inline"
    );
    let native_plan = lower_with(false, true);
    assert_eq!(
        uses(&native_plan),
        [("Line", 2)],
        "non-web target ignores web_mounted_references"
    );

    // 2. Explicitly enabled on web (web_target=true, web_mounted_references=true):
    //    Shell frames its 3 plain-id uses while keeping commandfor, alertdialog, and ComboInput inline.
    let on_plan = lower_with(true, true);
    assert_eq!(uses(&on_plan), [("Line", 2), ("Shell", 3)]);
    assert_ne!(off_plan.encode(), on_plan.encode());
    let [t_on, t_inline] =
        [&on_plan, &inline].map(|p| snap_tree(&boot(p.redecode().unwrap()).unwrap()));
    assert_eq!(t_on, t_inline, "mounted-refs framed tree matches inline");

    // 3. SessionCache option switch (off -> on -> off) via CompileSession invalidates cache.
    let dir = std::env::temp_dir().join(format!("exact-mounted-refs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("app.contract");
    std::fs::write(&entry, source).unwrap();
    let manifest_path = dir.join("app.json");
    let write_manifest = |mounted: bool| {
        std::fs::write(
            &manifest_path,
            format!(
                r#"{{"name":"Test","app":{{"id":"dev.exact.test","name":"Test"}},"web_mounted_references":{mounted}}}"#
            ),
        )
        .unwrap();
    };
    let mut session = contract::CompileSession::for_target(Some("web"));
    write_manifest(false);
    let (p_off_1, _) = session
        .compile_path_mapped_with_omissions(&entry, true)
        .unwrap();
    assert_eq!(uses(&p_off_1), [("Line", 2)], "session off");
    write_manifest(true);
    let (p_on_1, _) = session
        .compile_path_mapped_with_omissions(&entry, true)
        .unwrap();
    assert_eq!(
        uses(&p_on_1),
        [("Line", 2), ("Shell", 3)],
        "session switched off -> on invalidates cache"
    );
    write_manifest(false);
    let (p_off_2, _) = session
        .compile_path_mapped_with_omissions(&entry, true)
        .unwrap();
    assert_eq!(
        uses(&p_off_2),
        [("Line", 2)],
        "session switched on -> off invalidates cache"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // 4. Refusal provenance parity inside a mounted-refs dialog.
    let bad_src = r##"component App:
  view:
    column:
      dialog id="d" aria-label="D":
        column:
          Shell(c="#112233", id="a")
          Shell(c="not-a-color", id="b")
      button "M" popovertarget="m" appearance="none"
      column id="m" popover="auto":
        text "x"
component Shell(c: string, id: string):
  view:
    column id=id:
      svg width=16 height=16 viewBox="0 0 24 24" color=c:
        path d="M2 2h20v20H2z" fill="currentColor"
"##;
    let bad_file = contract_syntax::parse(bad_src).unwrap();
    let bad_checked = contract_types::check(&bad_file, contract_lower::is_module_tag).unwrap();
    let bad_analysis = contract_analyze::check(&bad_checked).unwrap();
    let mut bad_opts = contract_lower::LowerOptions::default();
    bad_opts.web_target = true;
    bad_opts.web_mounted_references = true;
    let f_err = contract_lower::lower_all_with_options(
        &bad_checked,
        &bad_analysis,
        None,
        false,
        contract_lower::Profile::default(),
        None,
        contract_lower::ComponentTier::Frames,
        bad_opts,
        None,
    )
    .expect_err("framed must refuse invalid tint")
    .into_iter()
    .next()
    .unwrap();
    let i_err = contract_lower::lower_inline(&bad_checked, &bad_analysis, None)
        .expect_err("inline must refuse invalid tint");
    assert_eq!(f_err.id, i_err.id);
    assert_eq!(f_err.span, i_err.span);
}

/// The shared and the inline plan of `src` for the web. The browser finds the element of each ID
/// reference when `mounted`.
fn on_the_web(src: &str, mounted: bool) -> (exact_plan::Plan, exact_plan::Plan) {
    let file = contract_syntax::parse(src).unwrap();
    let checked = contract_types::check(&file, contract_lower::is_module_tag).unwrap();
    let analysis = contract_analyze::check(&checked).unwrap();
    let [shared, inline] = [
        contract_lower::ComponentTier::Frames,
        contract_lower::ComponentTier::Inline,
    ]
    .map(|tier| {
        let mut options = contract_lower::LowerOptions::default();
        options.web_target = true;
        options.web_mounted_references = mounted;
        let lowered = contract_lower::lower_all_with_options(
            &checked,
            &analysis,
            None,
            false,
            contract_lower::Profile::default(),
            None,
            tier,
            options,
            None,
        );
        lowered.unwrap().0.redecode().unwrap()
    });
    (shared, inline)
}

/// The number of calls of `name` that share a body.
fn shared_calls(plan: &exact_plan::Plan, name: &str) -> usize {
    (uses(plan).into_iter().filter(|(n, _)| *n == name))
        .map(|(_, count)| count)
        .sum()
}

/// Press each button in both plans, which show the same after each step.
fn press_alike(shared: exact_plan::Plan, inline: exact_plan::Plan, buttons: &[&str]) {
    let [mut a, mut b] = [shared, inline].map(|plan| boot(plan).unwrap());
    same(&mut a, &mut b, "at first").unwrap();
    for id in buttons {
        for r in [&mut a, &mut b] {
            let button = find_by_test_id(r, id).unwrap();
            r.dispatch(button, Event::Press).unwrap();
        }
        same(&mut a, &mut b, id).unwrap();
    }
}

#[test]
fn a_button_that_names_no_menu_shares_its_body_in_a_dialog() {
    let src = r##"component App:
  state hits = ""
  state dynMenu = "m1"
  action tapA:
    hits = `${hits}A`
  action tapB:
    hits = `${hits}B`
  action cancel:
    close("dlg")
  view:
    column:
      text hits testId="hits"
      Btn(label="Out1", press=tapA, testId="out1")
      Btn(label="Out2", press=tapB, testId="out2")
      dialog id="dlg" aria-label="Confirm" closedby="any":
        column id="m1" popover="auto":
          text "Menu item"
        Btn(label="Save", press=tapA, testId="dlg-save")
        Btn(label="Apply", press=tapB, testId="dlg-apply")
        Btn(label="Cancel", press=cancel, testId="dlg-cancel")
        Btn(label="Menu", menu="m1", press=tapA, testId="dlg-menu")
        Btn(label="DynMenu", menu=dynMenu, press=tapB, testId="dlg-dyn")
        DefMenuBtn(label="Def1", press=tapA, testId="dlg-def1")
        DefMenuBtn(label="Def2", press=tapB, testId="dlg-def2")
        ShadBtn(items=["m1"], press=tapA)
        ShadBtn(items=["m1"], press=tapB)
        TransWrap(label="Tr1", target="m1", press=tapA, testId="dlg-tr1")
        TransWrap(label="Tr2", target="m1", press=tapB, testId="dlg-tr2")
component Btn(label: string, appleMenu: string = "", menu: string = "", press: action(), testId: string):
  state down = false
  derive opens = appleMenu != "" ? appleMenu : menu
  action pressDown:
    down = true
  view:
    column:
      BtnCore(label=label, opens=opens, press=press, pressDown=pressDown, testId=testId)
component BtnCore(label: string, opens: string = "", press: action(), pressDown: action(), testId: string):
  view:
    button press=press
      pointerdown=pressDown
      popovertarget=opens
      aria-haspopup=(opens == "" ? "" : "menu")
      aria-label=label
      appearance="none"
      testId=testId
      text label
component DefMenuBtn(label: string, menu: string = "m1", press: action(), testId: string):
  view:
    column:
      BtnCore(label=label, opens=menu, press=press, pressDown=press, testId=testId)
component ShadBtn(items: string[], menu: string = "", press: action()):
  view:
    column:
      for menu in items key=menu:
        BtnCore(label=menu, opens=menu, press=press, pressDown=press, testId=menu)
component TransWrap(label: string, target: string, press: action(), testId: string):
  view:
    column:
      Btn(label=label, menu=target, press=press, testId=testId)
"##;
    let (shared, inline) = on_the_web(src, true);
    // Both calls on the page and three in the dialog.
    assert_eq!(shared_calls(&shared, "Btn"), 5);
    for name in ["DefMenuBtn", "ShadBtn", "TransWrap"] {
        assert_eq!(shared_calls(&shared, name), 0, "{name} names a menu");
    }
    press_alike(
        shared,
        inline,
        &["out1", "dlg-save", "dlg-apply", "dlg-menu"],
    );

    let (shared, _) = on_the_web(src, false);
    assert_eq!(shared_calls(&shared, "Btn"), 2);
}

const NAMED_DIALOG: &str = r#"component App:
  state hits = 0
  action bump:
    hits = hits + 1
  view:
    column:
      text `${hits}`
      dialog id="dlg" aria-labelledby="t1":
        Title(id="t1", press=bump)
        Title(id="t2", press=bump)
        Help(to="t2")
        Help(to="t2")
component Title(id: string, press: action()):
  view:
    column:
      text id id=id
      button press=press appearance="none" testId=`${id}-press`:
        text "Press"
component Help(to: string):
  view:
    column:
      text "Help" aria-describedby=to
"#;

/// The dialog names the title that a shared body holds. The browser finds it once it is mounted.
#[test]
fn a_body_with_an_id_is_shared_in_a_dialog_that_the_browser_resolves() {
    for (mounted, titles) in [(true, 2), (false, 0)] {
        let (shared, inline) = on_the_web(NAMED_DIALOG, mounted);
        assert_eq!(shared_calls(&shared, "Title"), titles, "mounted: {mounted}");
        assert_eq!(shared_calls(&shared, "Help"), 0, "mounted: {mounted}");
        press_alike(shared, inline, &["t1-press", "t2-press"]);
    }
}

/// Only the web build of an app that asks for it leaves the references to the browser.
#[test]
fn the_manifest_leaves_the_references_to_the_browser() {
    let app = std::env::temp_dir().join(format!("exact-named-dialog-{}", std::process::id()));
    std::fs::create_dir_all(&app).unwrap();
    let entry = app.join("app.contract");
    std::fs::write(&entry, NAMED_DIALOG).unwrap();
    for (mounted, titles) in [(true, 2), (false, 0)] {
        let manifest = format!(
            r#"{{"name":"Dialog","app":{{"id":"dialog.test","name":"Dialog"}},"web_mounted_references":{mounted}}}"#
        );
        std::fs::write(app.join("app.json"), manifest).unwrap();
        let (web, _) = contract::compile_path_mapped_with_omissions(&entry, false).unwrap();
        assert_eq!(shared_calls(&web, "Title"), titles, "mounted: {mounted}");
        let any = contract::compile_path(&entry).unwrap();
        assert_eq!(shared_calls(&any, "Title"), 0);
    }
    std::fs::remove_dir_all(app).unwrap();
}

/// Following each derive again for every reader of it would take 2^48 steps here.
#[test]
fn a_chain_of_derives_is_followed_once() {
    let derives: String = (1..=48)
        .map(|i| format!("  derive d{i} = on ? d{0} : d{0}\n", i - 1))
        .collect();
    let src = format!(
        r#"component App:
  view:
    column:
      dialog id="d" aria-label="D":
        Btn(on=true)
        Btn(on=false)
component Btn(on: bool, menu: string = ""):
  derive d0 = menu
{derives}  view:
    column:
      button "x" popovertarget=d48
"#
    );
    let (shared, inline) = on_the_web(&src, true);
    press_alike(shared, inline, &[]);
}

#[test]
fn a_scroller_in_an_arm_that_a_call_closes_does_not_keep_it_inline() {
    let src = r##"component App:
  state hits = 0
  action bump:
    hits = hits + 1
  view:
    column viewport-fit="cover":
      text `${hits}` testId="hits"
      MediaCard(label="A", press=bump, testId="m1")
      MediaCard(label="B", press=bump, testId="m2")
      MediaCard(label="Z", zoomId="z1", press=bump, testId="mz")
      FlagCard(label="C", press=bump, testId="f1")
      FlagCard(label="D", press=bump, testId="f2")
      FlagCard(label="E", expandable=true, press=bump, testId="fe")
component MediaCard(label: string, zoomId: string = "", press: action(), testId: string):
  view:
    column:
      button press=press appearance="none" testId=testId:
        text label
      if zoomId != "":
        ZoomSheet(id=zoomId)
component FlagCard(label: string, expandable: bool = false, press: action(), testId: string):
  view:
    column:
      button press=press appearance="none" testId=testId:
        text label
      if expandable:
        ZoomSheet(id="flag")
component ZoomSheet(id: string):
  view:
    dialog id=id aria-label="Zoom" closedby="any":
      scroll height=120:
        text id
"##;
    let (shared, inline) = accepted(src);
    assert_eq!(uses(&shared), [("FlagCard", 2), ("MediaCard", 2)]);
    let [shared, inline] = [shared, inline].map(|plan| plan.redecode().unwrap());
    press_alike(shared, inline, &["m1", "mz", "f1", "fe"]);
}

const GUARDED: &str = r#"component App:
  state now = ""
  action pick(id: string):
    now = id
  view:
    column:
      text now
      Outer(name="a", pick=pick)
      Outer(name="b", pick=pick)
      Outer(name="c", pick=pick, sheet="s")
      Outer(name="d", pick=pick, sheet=now)
      Loop(names=["e", ""], pick=pick)
      Loop(names=["g"], pick=pick)
component Outer(name: string, pick: action(string), sheet: string = ""):
  view:
    column:
      Card(name=name, pick=pick, sheet=sheet)
component Loop(names: string[], pick: action(string), sheet: string = ""):
  view:
    column:
      if sheet != "":
        Sheet(id=sheet)
      for sheet in names key=sheet:
        column:
          if sheet != "":
            text `loop ${sheet}`
          button press=pick(sheet) appearance="none" testId=`l${sheet}`:
            text "Loop"
component Card(name: string, pick: action(string), sheet: string):
  action tap:
    pick(name)
  view:
    column:
      button press=tap appearance="none" testId=name:
        text name
      if sheet != "":
        Sheet(id=sheet)
      else:
        text "no sheet"
component Sheet(id: string):
  state open = false
  action toggle:
    open = !open
  view:
    column:
      button press=toggle appearance="none" testId=`sheet-${id}`:
        text `${id} ${open}`
      dialog id=`sheet-${id}` aria-label=id:
        scroll height=120:
          text id
test "each call shows its own arm":
  tap "a"
  tap "c"
  tap "d"
  tap "le"
  tap "b"
"#;

/// Only the wrapper call that might open the sheet expands. A loop variable
/// named `sheet` keeps its own arm even when the prop is empty.
#[test]
fn an_empty_prop_closes_an_arm_through_a_wrapper() {
    let opened = [
        "      Outer(name=\"c\", pick=pick, sheet=\"s\")\n",
        "      Outer(name=\"d\", pick=pick, sheet=now)\n",
    ];
    let closed = opened.map(|call| call.replace(", sheet=\"s\"", "").replace(", sheet=now", ""));
    let source =
        |first: &str, second: &str| (GUARDED.replace(opened[0], first)).replace(opened[1], second);
    let shared = [("Card", 1), ("Loop", 2), ("Outer", 4)];
    shares_alike("closed", &source(&closed[0], &closed[1]), &shared);
    let mixed = [("Card", 1), ("Loop", 2), ("Outer", 3)];
    shares_alike("literal", &source(opened[0], &closed[1]), &mixed);
    shares_alike("state", &source(&closed[0], opened[1]), &mixed);
}

/// The arm can be all that a body has.
#[test]
fn an_empty_prop_can_leave_a_body_with_nothing() {
    let source = r#"component App:
  state hits = 0
  action bump:
    hits = hits + 1
  view:
    column viewport-fit="cover":
      button press=bump appearance="none" testId="bump":
        text `${hits}`
      Zoom(id="")
      Zoom(id="")
      Zoom(id="")
      Zoom(id="")
      Zoom(id="z")
component Zoom(id: string):
  view:
    if id != "":
      column:
        Sheet(id=id)
component Sheet(id: string):
  state n = 0
  view:
    dialog id=id aria-label="Zoom":
      scroll height=120:
        text `${id}${n}`
test "the calls stay alike":
  tap "bump"
"#;
    let (shared, inline) = accepted(source);
    let [shared, inline] = [shared, inline].map(|plan| plan.redecode().unwrap());
    press_alike(shared, inline, &["bump"]);
}
