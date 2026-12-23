use super::*;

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
  view:
    column:
      input bind=query aria-label="Search"
      text hits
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
    assert!(contract::compile(&literal).unwrap().visit_inputs.is_empty());
    assert!(exact_core_link::admit(&plan)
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
