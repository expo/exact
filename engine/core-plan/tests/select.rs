use exact_core_link::DYNAMIC;
use exact_core_plan::AdmissionHost::{AndroidCanvas, AppKit, Gtk, UIKit};
use exact_plan::Plan;

const FIXED_ONLY: bool =
    cfg!(any(exact_core_product, target_os = "ios")) && !cfg!(exact_live_options);

fn compile(source: &str) -> Plan {
    Plan::decode(&contract::compile(source).unwrap().encode()).unwrap()
}

#[test]
fn select_checks_the_child_in_an_inactive_arm() {
    use exact_core_plan::{vocab::NodeType, AdmissionSite};
    use exact_plan::NodesId;
    let mut plan = compile(
        r#"component App:
  state shown = false
  view:
    column:
      select aria-label="Plan":
        if shown:
          option "Team" value="team"
      if shown:
        text "Outside"
"#,
    );
    let select = plan.regions[0].parent.unwrap();
    let outside = plan
        .nodes
        .iter()
        .position(|n| {
            n.arm
                .is_some_and(|a| plan.region(plan.arm(a).region).parent != Some(select))
                && n.node_type == NodeType::Text as u8
        })
        .unwrap();
    for host in [UIKit, AppKit, AndroidCanvas, Gtk] {
        let report = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap();
        if FIXED_ONLY {
            assert_eq!(report.missing.get("select.options"), Some(&1));
        } else {
            assert!(report.missing.is_empty(), "{:?}", report.missing);
        }
    }
    if FIXED_ONLY {
        return;
    }
    plan.regions[1].parent = Some(select);
    for host in [UIKit, AppKit, AndroidCanvas, Gtk] {
        let mut sites = Vec::new();
        let admission = DYNAMIC
            .admit_on(host, &plan, |at, key| {
                if key == "select.child" {
                    sites.push(at);
                }
            })
            .unwrap();
        assert_eq!(admission.missing.get("select.child"), Some(&1));
        assert_eq!(sites, [AdmissionSite::Node(NodesId(outside as u32))]);
        let flat = DYNAMIC
            .admit_linked_on::<true, { !exact_core_plan::COMPONENTS }>(host, &plan, |_, _| {})
            .unwrap();
        assert_eq!(flat.missing, admission.missing);
    }
}

#[test]
fn select_checks_shared_component_roots_and_each_slot_fill() {
    use exact_core_plan::vocab::NodeType;
    let plan = compile(
        r#"component App:
  view:
    column:
      select aria-label="Plan":
        option "Team" value="team"
      column:
        Label()
        Label()
      Panel():
        text "Free"
      Panel():
        text "Pro"
component Label:
  view:
    text "Business"
component Panel:
  slot
  view:
    column:
      children
"#,
    );
    let call = plan.component_uses[0].parent.unwrap();
    let outlet = plan.component_slots[0].parent.unwrap();
    let text = NodeType::Text as u8;
    let control = NodeType::Control as u8;
    let bindings = |kind| {
        plan.nodes
            .iter()
            .find(|n| n.node_type == kind && n.arm.is_none())
            .unwrap()
            .bindings
    };
    let select = bindings(control);
    let option = bindings(text);
    for (parent, host) in [call, outlet]
        .map(|p| [(p, UIKit), (p, AppKit), (p, AndroidCanvas)])
        .concat()
    {
        let mut probe = plan.clone();
        let n = &mut probe.nodes.to_mut()[parent.0 as usize];
        n.node_type = control;
        n.bindings = select;
        let result = DYNAMIC.admit_on(host, &probe, |_, _| {}).unwrap();
        if FIXED_ONLY {
            assert_eq!(result.missing.get("select.options"), Some(&1));
            continue;
        }
        assert!(result.missing.contains_key("select.child"));
        for n in probe
            .nodes
            .to_mut()
            .iter_mut()
            .filter(|n| n.node_type == text)
        {
            n.bindings = option;
        }
        let result = DYNAMIC.admit_on(host, &probe, |_, _| {}).unwrap();
        assert!(result.missing.is_empty(), "{:?}", result.missing);
    }
}

#[test]
fn every_host_takes_headings_and_second_lines() {
    use exact_core_plan::AdmissionHost::Portable;
    let plan = compile(
        r#"component App:
  state names = ["basic"]
  view:
    select aria-label="Type":
      option "None" value=""
      optgroup label="Installed":
        for name in names key=name:
          option value=name:
            text name
            text `A plain ${name}`
"#,
    );
    let refused = |host| {
        let report = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap();
        report.missing.keys().cloned().collect::<Vec<_>>()
    };
    assert!(refused(Portable).is_empty(), "{:?}", refused(Portable));
    if FIXED_ONLY {
        return;
    }
    for host in [UIKit, AppKit, AndroidCanvas, Gtk] {
        assert!(refused(host).is_empty(), "{:?}", refused(host));
    }
    // The iOS and Android builds admit their plans here.
    let fixed = compile(
        r#"component App:
  view:
    select aria-label="Type":
      optgroup label="Installed":
        option value="basic":
          text "Basic"
          text "Two sides"
"#,
    );
    exact_core_link::admit_ios(&fixed, false).unwrap();
    exact_core_link::emit_android(&fixed).unwrap();
    let report = DYNAMIC.admit_on(Gtk, &fixed, |_, _| {}).unwrap();
    assert!(report.missing.is_empty(), "{:?}", report.missing);
}

#[test]
fn saved_reminder_events_require_a_declared_provider() {
    use exact_core_plan::AdmissionHost::Portable;
    let entry =
        std::path::Path::new("../../modules/packages/notifications/tests/shows/app.contract");
    let contract::PortCompiled::Ordinary(plan, _) =
        contract::compile_path_ported_for_target(entry, "ios").unwrap()
    else {
        panic!()
    };
    let mut plan = Plan::decode(&plan.encode()).unwrap();
    let row = plan.module_events[0].clone();
    let name = plan.str(plan.action(row.action).name).to_owned();
    assert!(exact_core_plan::host_facts::reads_window_visibility(&plan));
    for host in [UIKit, AppKit, Portable] {
        plan.module_events[0] = row.clone();
        DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap();
        plan.module_events[0].declared = plan.action(row.action).name;
        let error = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap_err();
        assert!(error.contains(&name), "{error}");
        plan.module_events[0] = row.clone();
        plan.module_events[0].package = plan.action(row.action).name;
        let error = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap_err();
        assert!(error.contains("notificationshow"), "{error}");
    }
    plan.module_events[0] = row;
    for host in [Gtk, AndroidCanvas] {
        let error = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap_err();
        assert!(error.contains("notificationshow"), "{error}");
    }
    plan.module_events.clear();
    assert!(!exact_core_plan::host_facts::reads_window_visibility(&plan));
}

#[test]
fn saved_push_message_requires_a_bounded_ios_wake() {
    use exact_core_plan::AdmissionHost::Portable;
    let plan = compile("component App:\n  state count = 0\n  action receive:\n    count = count + 1\n  view:\n    text count\n");
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
    builder.module_event(
        ("", exact_core_plan::NOTIFICATIONS_PACKAGE),
        "pushmessage",
        exact_plan::ActionsId(0),
        "wake",
        1,
        25_000,
    );
    let activation = builder.str("activation");
    let mut plan = builder.finish().unwrap();
    for host in [UIKit, Portable] {
        let report = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap();
        assert!(report.missing.is_empty(), "{:?}", report.missing);
    }
    for host in [AppKit, Gtk, AndroidCanvas] {
        let error = DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap_err();
        assert!(error.contains("pushmessage"), "{error}");
    }
    let original = plan.module_events[0].clone();
    for change in [
        |row: &mut exact_plan::ModuleEventsRow| row.budget += 1,
        |row: &mut exact_plan::ModuleEventsRow| row.hold += 1,
    ] {
        change(&mut plan.module_events[0]);
        assert!(DYNAMIC.admit_on(UIKit, &plan, |_, _| {}).is_err());
        plan.module_events[0] = original.clone();
    }
    plan.module_events[0].raised = activation;
    assert!(DYNAMIC.admit_on(UIKit, &plan, |_, _| {}).is_err());
}

#[test]
fn android_admits_only_reminder_click_activations() {
    let plan = compile("component App:\n  state count = 0\n  action receive:\n    count = count + 1\n  view:\n    text count\n");
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
    builder.module_event(
        ("", exact_core_plan::NOTIFICATIONS_PACKAGE),
        "notificationclick",
        exact_plan::ActionsId(0),
        "activation",
        128,
        0,
    );
    let mut plan = builder.finish().unwrap();
    let admitted = |plan: &Plan| {
        DYNAMIC
            .admit_on(AndroidCanvas, plan, |_, _| {})
            .is_ok_and(|report| report.missing.is_empty())
    };
    assert!(admitted(&plan));
    let event = plan.module_events[0].clone();
    let other = plan.action(event.action).name;
    plan.module_events[0].declared = other;
    assert!(!admitted(&plan));
    plan.module_events[0] = event;
    plan.module_events[0].package = other;
    assert!(!admitted(&plan));
}
