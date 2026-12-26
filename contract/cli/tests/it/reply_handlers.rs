//! An action after `then` may take the answer that ran it (LLP 1172.013 E11).

use exact_plan::{Plan, PlanError};

fn app(head: &str, mutation: &str) -> String {
    format!(
        "type Ack = {{ error: string }}
component App:
  state problem = \"\"
  action save:
    send decided = decide()
  action {head}:
    problem = \"heard\"
  mutation decided as shape Ack {mutation}
  view:
    button \"Save\" press=save
    text problem
"
    )
    .replace("  view:\n", "  view:\n    column:\n  ")
    .replace("    text problem", "      text problem")
}

#[test]
fn only_the_answer_can_follow_then() {
    let says = "After `then`, `note` takes no parameter or only the answer of `decided`: `action note(reply: Ack)`";
    for head in ["note(r: string)", "note(r: Ack, n: number)"] {
        let error = contract::compile(&app(head, "then note")).unwrap_err();
        assert_eq!(
            (error.id.as_str(), error.message.as_str()),
            ("analyze-handler-arity", says)
        );
    }
    let error = contract::compile(&app("note(r: Ack)", "parallel then note")).unwrap_err();
    assert_eq!(error.id, "type-parallel-then");
}

#[test]
fn a_reply_handler_adds_one_row_and_other_plans_keep_their_bytes() {
    let plain = contract::compile(&app("note", "then note")).unwrap();
    assert!(plain.mutation_failures.is_empty());
    let plan = contract::compile(&app("note(r: Ack)", "then note")).unwrap();
    assert!(plan.takes_reply(0) && plan.failure_action(0).is_none());
    assert_eq!(plan.mutation_failures.len(), 1);
    let both = "then note\n    on failed(e):\n      problem = e.code";
    let both = contract::compile(&app("note(r: Ack)", both)).unwrap();
    assert_eq!(both.mutation_failures.len(), 2);
    assert!(both
        .failure_action(0)
        .is_some_and(|id| Some(id) != both.mutations[0].then));
    assert_eq!(Plan::decode(&both.encode()).unwrap(), both);

    let refused = |plan: &Plan, change: fn(&mut Plan)| {
        let mut plan = plan.clone();
        change(&mut plan);
        assert!(matches!(
            Plan::decode(&plan.encode()),
            Err(PlanError::BadReference { .. })
        ));
    };
    refused(&plan, |p| p.mutation_failures.clear());
    refused(&plan, |p| p.mutation_failures[0].action.0 = 0);
    refused(&both, |p| p.mutation_failures.reverse());
    refused(&both, |p| {
        p.mutation_failures.pop();
    });
}
