use super::*;
use exact_engine_api::Reply;

const SEARCH: &str = r#"
routes nav:
  search "/" ?q: string = "" Search

source lookup(term: string) -> string:
  url "https://notes.example/search?q={term}"

component App:
  view:
    main:
      outlet

component Search:
  props:
    q: string
    visitId: string
  state query = q
  state enabled = true
  derive term = query
  derive active = enabled
  derive ready = active && term != ""
  resource hits = lookup(term) when ready as shape string
  action another:
    nav = push(nav, path("search", q="second"))
  action toggle:
    enabled = !enabled
  view:
    column:
      input bind=query aria-label="Search" testId=`input-${visitId}`
      text query testId=`draft-${visitId}`
      text hits testId=`hits-${visitId}`
      button "Push" press=another testId=`push-${visitId}`
      button "Toggle" press=toggle testId=`toggle-${visitId}`
"#;

#[test]
fn arguments_and_gates_resolve_to_the_owning_slots() {
    let source = SEARCH
        .replace("state query = q", "state seed = q\n  state query = seed")
        .replace(
            "derive term = query",
            "derive draft = query\n  derive term = draft",
        );
    let plan = contract::compile(&source).unwrap();
    let plan = Plan::decode(&plan.encode()).unwrap();
    let inputs: Vec<_> = plan
        .visit_inputs
        .iter()
        .map(|row| {
            let slot = plan.slot(row.slot);
            assert!(slot.owner.is_some());
            assert_eq!(row.resource.0, 0);
            (
                plan.str(slot.name).split('#').next().unwrap(),
                row.initial_only,
            )
        })
        .collect();
    assert_eq!(
        inputs,
        [("seed", true), ("query", false), ("enabled", false)]
    );
    let literal = source.replace("lookup(term) when ready", "lookup(\"notes\")");
    let literal = contract::compile(&literal).unwrap();
    assert!(literal.visit_inputs.is_empty());
    assert!(!exact_core_link::emit(&literal)
        .unwrap()
        .contains(".with_visit_inputs()"));
    assert!(exact_core_link::emit(&plan)
        .unwrap()
        .contains(".with_members().with_visit_inputs()"));
    let mut links = exact_core_link::DYNAMIC;
    links.data = Some(const { &exact_core_plan::READS.with_members() });
    assert!(links
        .admit(&plan)
        .unwrap()
        .missing
        .contains_key("resources.visit-inputs-unlinked"));

    let mut invalid = plan.clone();
    invalid.visit_inputs[0].slot = plan.router.unwrap();
    assert!(Plan::decode(&invalid.encode()).is_err());
    let mut invalid = plan.clone();
    invalid.visit_inputs.swap(0, 1);
    assert!(Plan::decode(&invalid.encode()).is_err());
}

#[test]
fn unavailable_inputs_name_the_binding_and_remedy() {
    let second = SEARCH
        .replace(
            "resource hits",
            "resource first = lookup(q) as shape string\n  resource hits",
        )
        .replace("derive term = query", "derive term = first");
    let error = contract::compile(&second).unwrap_err();
    assert_eq!(error.id, "syntax-child-request-state", "{error}");
    assert!(
        error.message.contains("first") && error.message.contains("route parameter"),
        "{error}"
    );
    let cycle = SEARCH.replace("state query = q", "state query = hits");
    let error = contract::compile(&cycle).unwrap_err();
    assert_eq!(error.id, "type-initializer-scope", "{error}");
    assert!(error.message.contains("hits") && error.message.contains("route parameter"));
}

#[test]
fn separate_route_arms_cannot_share_input_slots() {
    let source = SEARCH.replace(
        " Search\n",
        " Search\n  other \"/other\" ?q: string = \"\" Search\n",
    );
    let mut plan = contract::compile(&source).unwrap();
    assert_eq!(plan.visit_inputs.len(), 4);
    let second = plan.visit_inputs[2].slot;
    assert_ne!(
        plan.slot(plan.visit_inputs[0].slot).owner,
        plan.slot(second).owner
    );
    plan.visit_inputs[1].slot = second;
    assert!(Plan::decode(&plan.encode()).is_err());
}

fn present(engine: &mut CoreEngine) {
    if let Some(rev) = engine.take_revision().unwrap() {
        ack(engine, &rev);
    }
}

fn post(engine: &mut CoreEngine, id: &str, text: Option<&str>) {
    let Answered::Node(Some(node)) = engine.sync(Question::Find { test_id: id.into() }).unwrap()
    else {
        panic!("missing {id}")
    };
    let event = match text {
        Some(text) => Event::Text {
            node,
            text: text.into(),
        },
        None => Event::Press { node },
    };
    assert_eq!(engine.post(event), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    present(engine);
}

fn lookup(engine: &mut CoreEngine, term: &str) -> exact_core_engine::Capability {
    let work = engine.take_work();
    assert_eq!(work.len(), 1, "{term}: {work:?}");
    let request = work.into_iter().next().unwrap();
    assert_eq!(
        request.url,
        format!("https://notes.example/search?q={term}")
    );
    request.capability
}

fn reply(body: &str) -> Reply {
    Reply::Response {
        status: 200,
        headers: vec![],
        body: format!("\"{body}\"").into_bytes(),
    }
}

#[test]
fn the_first_request_reads_the_initial_draft() {
    let source = SEARCH
        .replace("state query = q", r#"state query = """#)
        .replace("lookup(term) when ready", "lookup(query)");
    let mut engine = visit_engine(&source);
    engine.open("/").unwrap();
    present(&mut engine);
    let initial = lookup(&mut engine, "");
    post(&mut engine, "input-0", Some("notes"));
    lookup(&mut engine, "notes");
    assert_eq!(engine.deliver(&initial, reply("Late")), Verdict::Cancelled);
}

#[test]
fn notes_search_edits_only_one_visit_and_back_keeps_its_answer() {
    let mut engine = visit_engine(SEARCH);
    engine.open("/").unwrap();
    present(&mut engine);
    assert!(engine.take_work().is_empty());
    post(&mut engine, "input-0", Some("old"));
    let old = lookup(&mut engine, "old");
    post(&mut engine, "input-0", Some("first"));
    let first = lookup(&mut engine, "first");
    assert_eq!(engine.deliver(&first, reply("Notes")), Verdict::Accepted);
    present(&mut engine);
    assert_eq!(engine.deliver(&old, reply("Older")), Verdict::Cancelled);
    post(&mut engine, "push-0", None);
    let second = lookup(&mut engine, "second");
    post(&mut engine, "toggle-1", None);
    assert!(engine.take_work().is_empty());
    assert_eq!(engine.deliver(&second, reply("Gated")), Verdict::Cancelled);
    post(&mut engine, "input-1", Some("last"));
    assert!(engine.take_work().is_empty());
    post(&mut engine, "toggle-1", None);
    let last = lookup(&mut engine, "last");
    assert_eq!(engine.post(Event::Back), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    present(&mut engine);
    assert_eq!(engine.deliver(&last, reply("Retired")), Verdict::Cancelled);
    assert!(engine.take_work().is_empty());
    for (id, value) in [("draft-0", "first"), ("hits-0", "Notes")] {
        let Answered::Node(Some(node)) =
            engine.sync(Question::Find { test_id: id.into() }).unwrap()
        else {
            panic!("missing {id}")
        };
        let Answered::Texts(words) = engine.sync(Question::Text { node }).unwrap() else {
            panic!("missing text")
        };
        assert_eq!(words.join(""), value);
    }
}
