use super::*;
use exact_plan::{asm::Asm, builder::PlanBuilder, Opcode, SlotsId};

#[test]
fn alternative_expansion_stops_before_building_the_next_leaf() {
    for (width, expected, exceeded) in [(2, 4, false), (6, 64, false), (18, 64, true)] {
        let args: Vec<_> = (0..width)
            .map(|index| {
                let condition = Condition {
                    js: format!("flag{index}"),
                    key: None,
                    taken: None,
                };
                choice(
                    Entry::default(),
                    (condition, Entry::default(), Entry::default()),
                    true,
                )
            })
            .collect();
        let args: Vec<_> = args.iter().collect();
        let leaves = std::cell::Cell::new(0);
        let result = lift(&args, false, |_| {
            leaves.set(leaves.get() + 1);
            Some(Entry::default())
        });
        assert_eq!(leaves.get(), expected);
        assert_eq!(result.credential.exceeded(), exceeded);
        eprintln!("{width} choices built {} alternatives", leaves.get());
    }
}

#[test]
fn nested_choices_exhaust_credential_budget_and_stay_conservative() {
    // 24 conditional joins each double the printed JS text of local 0, exhausting BUDGET.
    let compiled = contract::compile(
        r#"component App:
  state flag = false
  state seed = "a"
  action toggle:
    flag = !flag
    seed = "b"
  view:
    button press=toggle:
      text (flag ? seed : "a")
"#,
    )
    .unwrap();
    let mut builder = PlanBuilder::from_plan(compiled);
    let mut body = Asm::new();
    let flag = SlotsId(0);
    let seed = SlotsId(1);
    let a = builder.str("a");
    let b = builder.str("b");
    body.load_slot(seed).bind_local();
    for level in 0u16..24 {
        let other = body.label();
        let done = body.label();
        body.load_slot(flag)
            .jump_if_false(other)
            .load_local(level)
            .str(a)
            .simple(Opcode::Concat)
            .jump(done)
            .place(other)
            .load_local(level)
            .str(b)
            .simple(Opcode::Concat)
            .place(done)
            .bind_local();
    }
    body.load_local(24);
    let code = builder.code(body);
    let plan_raw = builder.finish().unwrap();
    let plan = Plan::new(&plan_raw);
    let scope = Scope::default();
    let mut probe_scope = scope.clone();
    probe_scope.alternatives = true;
    probe_scope.budget = Some(Default::default());
    let err = match lower_checked(&plan, code, &probe_scope, None, &mut false, None) {
        Ok(_) => panic!("expected budget exhaustion"),
        Err(err) => err,
    };
    assert_eq!(err, EXHAUSTED);

    // Credential probe exhausts budget and conservatively treats the field as matching.
    assert!(matches(&plan, code, &scope, |s| s == "current-password"));
    // Constant probe exhausts budget and answers None (not constant), keeping any guarded arm.
    assert!(constant(&plan, code, &scope).is_none());

    // A probe nested on the same thread once reset its caller's thread-local counter.
    let mut outer = scope.clone();
    outer.budget = Some(Default::default());
    let spent = |scope: &Scope| scope.budget.as_ref().unwrap().get();
    spend(&outer.budget, 7).unwrap();
    assert!(constant(&plan, code, &scope).is_none());
    assert_eq!(
        spent(&outer),
        7,
        "an independent probe moved the outer budget"
    );
    assert!(constant(&plan, code, &outer).is_none());
    assert!(
        spent(&outer) > BUDGET,
        "a probe inside the outer one spends the outer budget"
    );
}
