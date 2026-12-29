use super::*;

const NOTES: &str = r#"
routes nav:
  list "/" split Sidebar width=240 minWidth=600:
    note "/notes/:id: uint" Editor

component App:
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%":
      outlet

component Sidebar:
  action pick(id: number):
    nav = open(nav, path("note", id))
  view:
    column:
      button "A" testId="a" press=pick(1)
      button "B" testId="b" press=pick(2)

component Editor(id: number):
  state draft = ""
  view:
    column -exact-confirm-leave=(draft != ""):
      input testId="title" bind=draft aria-label="Title"
"#;

fn editor(source: &str) -> (CoreEngine, u64) {
    let plan = Plan::decode(&contract::compile(source).unwrap().encode()).unwrap();
    let mut engine = CoreEngine::new(&plan, 1, host(900.0)).unwrap();
    engine.open("/notes/1").unwrap();
    let mut scene = exact_scene::Snapshot::default();
    apply_entries(&mut scene, &take_and_ack(&mut engine));
    let visit = engine.back_top_visit().unwrap();
    assert!(sorted_entries(&scene).iter().any(|e| e.visit == visit));
    (engine, visit)
}

fn send(engine: &mut CoreEngine, event: Event) {
    assert_eq!(engine.post(event), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
}

fn press(engine: &mut CoreEngine, name: &str) {
    let node = find_node(engine, name);
    send(engine, Event::Press { node });
}

fn edit(engine: &mut CoreEngine, text: &str) {
    let node = find_node(engine, "title");
    send(
        engine,
        Event::Text {
            node,
            text: text.into(),
        },
    );
    take_and_ack(engine);
}

#[test]
fn only_replacing_a_dirty_visit_asks() {
    let (mut engine, visit) = editor(NOTES);
    edit(&mut engine, "Draft");
    press(&mut engine, "a");
    assert_eq!(engine.back_top_visit(), Some(visit));
    assert!(engine.departing_visits().is_empty());
    press(&mut engine, "b");
    assert_eq!(engine.url(), "/notes/1");
    assert_eq!(engine.departing_visits(), &[visit]);
    edit(&mut engine, "");
    press(&mut engine, "b");
    assert_eq!(engine.url(), "/notes/2");
    assert!(engine.departing_visits().is_empty());
}

#[test]
fn compact_back_removes_the_editor_but_resize_keeps_it() {
    let (mut engine, visit) = editor(NOTES);
    edit(&mut engine, "Draft");
    assert_eq!(engine.resize(host(390.).viewport), Verdict::Accepted);
    take_and_ack(&mut engine);
    assert!(engine.departing_visits().is_empty());
    send(&mut engine, Event::Back);
    assert_eq!(engine.departing_visits(), &[visit]);
    assert_eq!(engine.back_top_visit(), Some(visit));
    assert_eq!(engine.reset("/"), Verdict::Accepted);
    assert!(engine.departing_visits().is_empty());
    assert_eq!(engine.url(), "/");
}

#[test]
fn the_same_visit_number_in_another_window_is_independent() {
    let app = ExactApp::new(contract::compile(NOTES).unwrap());
    let mut first = CoreEngine::new(app.plan(), 1, host(900.)).unwrap();
    let mut second = CoreEngine::new(app.plan(), 2, host(900.)).unwrap();
    for window in [&mut first, &mut second] {
        window.attach_app(app.clone(), true, || {});
        window.open("/notes/1").unwrap();
        take_and_ack(window);
    }
    let visit = first.back_top_visit().unwrap();
    assert_eq!(second.back_top_visit(), Some(visit));
    edit(&mut first, "Draft");
    press(&mut first, "b");
    press(&mut second, "b");
    assert_eq!(second.url(), "/notes/2");
    assert!(second.departing_visits().is_empty());
    assert_eq!(first.url(), "/notes/1");
    assert_eq!(first.departing_visits(), &[visit]);
}

#[test]
fn another_tab_covers_the_editor() {
    let (_, components) = NOTES.split_once("component Sidebar:").unwrap();
    let tabs = String::from(
        r#"
routes nav:
  tab list "/" split Sidebar width=240 minWidth=600:
    note "/notes/:id: uint" Editor
  tab other "/other" Other

component App:
  action pick(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%" display="flex" flex-direction="column":
      column flex=1 min-height=0 position="relative":
        outlet
      row role="tablist":
        button "Notes" role="tab" aria-controls="panel-list" aria-selected=(nav.tab == "list") press=pick("list") testId="notes"
        button "Other" role="tab" aria-controls="panel-other" aria-selected=(nav.tab == "other") press=pick("other") testId="other"

component Other:
  view:
    text "Other"

component Sidebar:"#,
    ) + components;
    let (mut engine, visit) = editor(&tabs);
    edit(&mut engine, "Draft");
    press(&mut engine, "other");
    assert_eq!(engine.url(), "/other");
    assert!(engine.departing_visits().is_empty());
    take_and_ack(&mut engine);
    press(&mut engine, "notes");
    assert_eq!(engine.back_top_visit(), Some(visit));
    take_and_ack(&mut engine);
    press(&mut engine, "b");
    assert_eq!(engine.departing_visits(), &[visit]);
}

#[test]
fn departure_requires_a_boolean_on_the_routed_root() {
    let condition = r#" -exact-confirm-leave=(draft != "")"#;
    for invalid in [
        NOTES.replace(condition, " -exact-confirm-leave=draft"),
        NOTES
            .replace(condition, "")
            .replace("input testId", &format!("input{condition} testId")),
        NOTES.replace(condition, "").replace(
            "main navigationKey",
            "main -exact-confirm-leave=true navigationKey",
        ),
    ] {
        assert!(contract::compile(&invalid).is_err(), "{invalid}");
    }
    let path = std::path::Path::new("app.contract");
    let (plan, map) = contract::compile_path_source_mapped(path, NOTES).unwrap();
    for &target in contract::MODULE_TARGETS {
        for sites in [Some(&map), None] {
            let result = contract::check_plan_target(&plan, target, sites, path);
            let errors = result.unwrap_err();
            assert!(
                errors[0].message.contains("-exact-confirm-leave"),
                "{target}: {errors:?}"
            );
            assert!(errors[0].message.contains("root"));
        }
    }
}

#[test]
fn only_participating_plans_link_the_check() {
    use exact_plan::code_links::CONFIRM_LEAVE;
    let plain = NOTES.replace(r#" -exact-confirm-leave=(draft != "")"#, "");
    for (source, selected) in [(NOTES, true), (plain.as_str(), false)] {
        let plan = contract::compile(source).unwrap();
        assert_eq!(
            exact_core_link::archive_code(&plan).links(CONFIRM_LEAVE),
            selected
        );
        for emit in [exact_core_link::emit_appkit, exact_core_link::emit_uikit] {
            let links = emit(&plan, false, false, true, true).unwrap();
            assert_eq!(links.contains(CONFIRM_LEAVE), selected);
        }
    }
}
