//! The grabbers and stops of the sheets that routes, pages and dialogs open.
use super::*;

#[test]
fn routed_grabbers_are_portable_and_require_closed_values() {
    let source = r#"routes nav:
  home "/":
    detail "/detail" modal-on-compact
component App:
  view:
    main navigationKey=`${top(nav).id}` navigationBack="back":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` navigationGrabber="hidden":
          text "Content"
"#;
    let plan = contract::compile(source).unwrap();
    let missing = |host, plan: &Plan| DYNAMIC.admit_on(host, plan, |_, _| {}).unwrap().missing;
    let key = "prop.navigationGrabber";
    for host in [
        AdmissionHost::UIKit,
        AdmissionHost::AppKit,
        AdmissionHost::AndroidCanvas,
        AdmissionHost::Gtk,
        AdmissionHost::Portable,
    ] {
        assert!(!missing(host, &plan).contains_key(key));
    }
    let mut seeded = plan.clone();
    let index = plan.strings.iter().position(|s| s == "hidden").unwrap();
    seeded.strings.set(index, "shown");
    assert_eq!(
        missing(AdmissionHost::UIKit, &seeded).get("value.prop.navigationGrabber"),
        Some(&1)
    );
}

#[test]
fn a_page_chooses_only_among_the_stops_of_its_sheet_routes() {
    let source = |guard: &str, detent: &str| {
        format!(
            r#"routes nav:
  reader "/":
    lookup "/lookup" modal detents="120 medium large" undimmed="120"
    notes "/notes" modal detents="300 large"
    plain "/plain" modal
component App:
  state editing = false
  state stops = "medium"
  action pick(value: string):
    stops = value
  view:
    main navigationKey=`${{top(nav).id}}` navigationBack="back":
      for e in stack(nav) key=e.id:
        if {guard}:
          column navigationKey=`${{e.id}}` {detent}:
            button "Pick" press=pick(e.name)
"#
        )
    };
    let gap = |host, guard: &str, detent: &str| {
        let plan = contract::compile(&source(guard, detent)).unwrap();
        let missing = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap().missing;
        missing
            .into_keys()
            .find(|key| key.contains("navigationDetent"))
    };
    let choice = |a: &str, b: &str| format!(r#"navigationDetent=(editing ? "{a}" : "{b}")"#);
    let lookup = r#"e.name == "lookup""#;
    let shared = r#"e.name != "reader""#;
    let either = r#"e.name == "lookup" || e.name == "notes""#;
    let ios = |guard: &str, detent: &str| gap(AdmissionHost::UIKit, guard, detent);
    let (absent, stops) = (
        Some("prop.navigationDetent".into()),
        Some("value.prop.navigationDetent-stops".into()),
    );
    let whole = choice("medium large", "120 medium large");
    assert_eq!(ios(lookup, &whole), None);
    assert_eq!(ios(lookup, &choice("large medium", "120")), None);
    assert_eq!(ios(either, &choice("300", "120 medium")), None);
    for wrong in ["medium full", "90 medium", "300", "", "medium medium"] {
        let detent = choice(wrong, "120 medium large");
        assert_eq!(ios(lookup, &detent), stops, "{wrong}");
    }
    assert_eq!(ios(lookup, "navigationDetent=stops"), stops);
    // The branch names a route without stops, or one that is no sheet.
    for route in ["plain", "reader"] {
        assert_eq!(ios(&format!("e.name == \"{route}\""), &whole), absent);
    }
    // A page that asks for the sheet itself keeps its literal list there.
    let own = r#"navigationPresentation="modal" navigationDetent="200 large""#;
    assert_eq!(ios(r#"e.name == "plain""#, own), None);
    assert_eq!(ios(shared, own), None);
    assert_eq!(ios(shared, &whole), absent);
    assert_eq!(ios(either, own), stops);
    for guard in [
        format!("{lookup} && editing"),
        format!("editing && {lookup}"),
        format!(r#"{lookup} || (editing && {lookup})"#),
        format!(r#"({either}) && {lookup}"#),
    ] {
        assert_eq!(ios(&guard, &whole), None);
        assert_eq!(ios(&guard, &choice("300", "120")), stops);
    }
    assert_eq!(ios(lookup, own), stops);
    use AdmissionHost::*;
    for host in [AppKit, Gtk] {
        assert_eq!(gap(host, lookup, &whole), absent);
    }
    assert_eq!(gap(AndroidCanvas, lookup, &whole), None);
    assert_eq!(gap(AndroidCanvas, lookup, &choice("90", "120")), stops);
    // Android has no heights of a page's own.
    assert_eq!(gap(AndroidCanvas, shared, own), absent);
    let many: Vec<_> = (1..=33).map(|n| n.to_string()).collect();
    let long = source(lookup, &whole).replace(
        "120 medium large\" undimmed",
        &format!("120 medium large {}\" undimmed", many.join(" ")),
    );
    let plan = contract::compile(&long).unwrap();
    let missing = DYNAMIC.admit_on(UIKit, &plan, |_, _| {}).unwrap().missing;
    assert!(missing.contains_key("value.prop.navigationDetent-stops"));
}

#[test]
fn a_sheet_can_limit_its_stops_in_a_tab_stack() {
    let source = r#"routes nav:
  tab reader "/":
    lookup "/lookup" modal detents="120 medium large"
    plain "/plain" modal
  tab other "/other"
component App:
  state editing = false
  view:
    main navigationKey=`${top(nav).id}`:
      for t in nav.tabs key=t.name:
        for e in t.stack key=e.id:
          if e.name == "lookup":
            column navigationKey=`${e.id}` navigationDetent=(editing ? "medium large" : "120"):
              text "Definition"
"#;
    let plan = contract::compile(source).unwrap();
    let report = DYNAMIC
        .admit_on(AdmissionHost::UIKit, &plan, |_, _| {})
        .unwrap();
    assert!(
        !report
            .missing
            .keys()
            .any(|k| k.contains("navigationDetent")),
        "{:?}",
        report.missing
    );
    assert!(crate::native_tables::limits_sheet_stops(&plan));
}

#[test]
fn only_a_page_in_the_route_stack_limits_sheet_stops() {
    let source = r#"routes nav:
  reader "/":
    lookup "/lookup" modal detents="120 medium large"
component App:
  view:
    main navigationKey="detail":
      column navigationKey="detail" navigationPresentation="modal" navigationDetent="200 large":
        text "Detail"
"#;
    let repeated = source
        .replace(
            r#"column navigationKey="detail""#,
            "for word in [\"one\", \"two\"] key=word:\n        column navigationKey=word",
        )
        .replace("        text", "          text");
    for page in [source, &repeated] {
        let plan = contract::compile(page).unwrap();
        let report = DYNAMIC
            .admit_on(AdmissionHost::UIKit, &plan, |_, _| {})
            .unwrap();
        assert!(report.missing.is_empty(), "{:?}", report.missing);
        assert!(!crate::native_tables::limits_sheet_stops(&plan));
    }
}

#[test]
fn adaptive_panel_reserves_detents_for_the_uikit_sheet() {
    let plan = |mode: &str, heights: &str, role: &str| {
        contract::compile(&format!(
            r#"component App:
  view:
    column:
      button "Open" popovertarget="panel"
      column id="panel" popover="{mode}" {role} {heights} navigationGrabber="visible":
        button "Close" popovertarget="panel" popovertargetaction="hide"
"#
        ))
        .unwrap()
    };
    let supports = |p: &Plan, host| {
        let gaps = DYNAMIC.admit_on(host, p, |_, _| {}).unwrap().missing;
        !gaps
            .keys()
            .any(|k| k.contains("navigationDetent") || k.contains("navigationGrabber"))
    };
    use AdmissionHost::*;
    for mode in ["manual", "auto"] {
        let automatic = plan(mode, r#"navigationDetent="auto""#, "");
        assert!(supports(&automatic, UIKit));
        for host in [AppKit, Gtk, AndroidCanvas] {
            assert!(!supports(&automatic, host));
        }
        let p = plan(mode, r#"navigationDetent="medium large""#, "");
        assert!(supports(&p, UIKit));
        assert_eq!(supports(&p, Portable), !cfg!(exact_native));
        for host in [AppKit, Gtk, AndroidCanvas] {
            assert!(!supports(&p, host));
        }
        for invalid in [
            "",
            r#"navigationDetent="""#,
            r#"navigationDetent="fit-content""#,
        ] {
            for host in [UIKit, Portable] {
                assert!(!supports(&plan(mode, invalid, ""), host));
            }
        }
        assert!(!supports(
            &plan(mode, r#"navigationDetent="large""#, r#"role="menu""#),
            UIKit
        ));
    }
}

#[test]
fn native_dialog_sheets_admit_closed_heights_and_grabbers() {
    let compile = |node: &str, attrs: &str| {
        contract::compile(&format!(
            "component App\n  view\n    column\n      {node} {attrs}\n        text \"Contents\"\n"
        ))
        .unwrap()
    };
    let inspect = |plan: &Plan, host| DYNAMIC.admit_on(host, plan, |_, _| {}).unwrap().missing;
    let dialog = r#"dialog id="sheet""#;
    let sheet_hosts = [
        AdmissionHost::UIKit,
        AdmissionHost::AppKit,
        AdmissionHost::AndroidCanvas,
    ];
    let mask = |attrs| native_tables::selection_for_native(&compile(dialog, attrs), false);
    let reader = mask(r#"closedby="none""#);
    assert_ne!(mask(""), reader);
    assert_eq!(mask(r#"navigationGrabber="visible""#), reader);
    assert_eq!(mask(r#"navigationDetent="large""#), reader);
    for heights in [
        "",
        "medium",
        "large",
        "medium large",
        "  medium   large  ",
        "fit-content",
        "fit-content large",
        "45% large",
        "20% medium 100%",
        "128.5 300 large",
    ] {
        for grabber in ["auto", "visible", "hidden"] {
            let plan = compile(
                dialog,
                &format!(r#"navigationDetent="{heights}" navigationGrabber="{grabber}""#),
            );
            for host in sheet_hosts {
                let gaps = inspect(&plan, host);
                assert!(gaps.is_empty(), "{heights}/{grabber}: {gaps:?}");
            }
        }
    }
    let attrs = r#"navigationDetent="medium large" navigationGrabber="hidden""#;
    let refused = |plan: &Plan, host| {
        let gaps = inspect(plan, host);
        for key in ["prop.navigationDetent", "prop.navigationGrabber"] {
            assert_eq!(gaps.get(key), Some(&1), "{key}: {gaps:?}");
        }
    };
    refused(&compile(dialog, attrs), AdmissionHost::Portable);
    for node in [
        "column",
        r#"column navigationKey="route""#,
        r#"dialog id="sheet" popover="auto""#,
    ] {
        let plan = compile(node, attrs);
        for host in sheet_hosts {
            refused(&plan, host);
        }
    }
    let alert = contract::compile(&format!(
        r#"component App
  view
    dialog id="alert" role="alertdialog" aria-label="Notice" {attrs}
      text "Complete"
      button commandfor="alert" command="close"
        text "OK"
"#
    ))
    .unwrap();
    let titled_alert = contract::compile(&format!(
        r#"component App
  view
    column
      dialog id="sheet" role="alertdialog" {attrs}
        text "Title"
        text "Contents"
        button "OK" commandfor="sheet" command="close"
"#
    ))
    .unwrap();
    for host in sheet_hosts {
        refused(&alert, host);
        refused(&titled_alert, host);
    }
    let mut branch = contract::compile(
        r#"component App
  state compact = false
  action toggle
    compact = !compact
  view
    column
      button "Toggle" press=toggle
      dialog id="sheet" navigationDetent=(compact ? "240" : "medium large")
        text "Contents"
"#,
    )
    .unwrap();
    let index = branch.strings.iter().position(|s| s == "240").unwrap();
    branch.strings.set(index, "-1");
    for host in sheet_hosts {
        assert_eq!(
            inspect(&branch, host).get("value.prop.navigationDetent"),
            Some(&1)
        );
    }
    // Seed malformed plan literals after lowering, which also checks authored literals.
    let plan = compile(dialog, attrs);
    let reject = |word: &str, bad: &str, key: &str| {
        let mut seeded = plan.clone();
        let index = plan.strings.iter().position(|s| s == word).unwrap();
        seeded.strings.set(index, bad);
        for host in sheet_hosts {
            let gaps = inspect(&seeded, host);
            assert_eq!(gaps.get(key), Some(&1), "{bad}: {gaps:?}");
        }
    };
    for bad in [
        "medium, large",
        "300px",
        "300pt",
        "large medium",
        "0%",
        "101%",
        "fit-content medium",
    ] {
        reject("medium large", bad, "value.prop.navigationDetent");
    }
    reject("hidden", "shown", "value.prop.navigationGrabber");
}
