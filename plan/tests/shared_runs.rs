//! Equal argument and parameter runs share one span; unequal runs stay apart,
//! and the shared plan decodes to the same plan.

use exact_plan::builder::PlanBuilder;
use exact_plan::{
    ArgsRange, EventKind, MutationRefreshesRange, ParamsRange, Plan, SourceParamsRange, TypeKind,
    Value, WritesRange,
};

#[test]
fn equal_runs_share_one_span_and_unequal_runs_stay_apart() {
    let mut b = PlanBuilder::new(1, 2);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let [one, two] = [1.0, 2.0].map(|n| b.constant(&Value::Number(n)));
    let body = b.constant(&Value::Unit);
    let pair = [("a", number), ("b", string)];
    let first = b.action("first", &pair, &[], body);
    let second = b.action("second", &pair, &[], body);
    b.action("swapped", &[("b", string), ("a", number)], &[], body);
    let root = b.node(0, None, None, 0, &[], &[], None);
    let (run, reversed) = ([one, two], [two, one]);
    let handlers = [
        (EventKind::Press, first, &run[..]),
        (EventKind::Press, second, &run[..]),
        (EventKind::Press, first, &reversed[..]),
    ];
    b.node(1, Some(root), None, 0, &[], &handlers, None);
    b.node(1, Some(root), None, 1, &[], &handlers[..1], None);
    let plan = b.finish().unwrap();

    let args: Vec<ArgsRange> = plan.handlers.iter().map(|h| h.args).collect();
    let shared = ArgsRange { start: 0, len: 2 };
    let apart = ArgsRange { start: 2, len: 2 };
    assert_eq!(args, [shared, shared, apart, shared]);
    assert_eq!(plan.args.len(), 4);

    let params: Vec<ParamsRange> = plan.actions.iter().map(|a| a.params).collect();
    let shared = ParamsRange { start: 0, len: 2 };
    let apart = ParamsRange { start: 2, len: 2 };
    assert_eq!(params, [shared, shared, apart]);
    assert_eq!(plan.params.len(), 4);

    let bytes = plan.encode();
    let decoded = Plan::decode(&bytes).unwrap();
    assert_eq!(decoded.encode(), bytes);
    let [a, b] = [0, 1].map(|i| plan.arg(plan.handlers[3].args.iter().nth(i).unwrap()).expr);
    assert_eq!([a, b], [one, two]);
}

#[test]
fn writes_handlers_source_params_and_mutation_refreshes_share_equal_runs() {
    let mut b = PlanBuilder::new(1, 2);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let zero = b.constant(&Value::Number(0.0));
    let body = b.constant(&Value::Unit);
    let s0 = b.slot("s0", number, zero);
    let s1 = b.slot("s1", number, zero);
    let opt_num = b.option(number);
    let none = b.constant(&Value::Option(None));
    let ms0 = b.slot("ms0", opt_num, none);
    let ms1 = b.slot("ms1", opt_num, none);

    let a0 = b.action("a0", &[], &[s0, s1], body);
    let a1 = b.action("a1", &[], &[s0, s1], body);
    let a2 = b.action("a2", &[], &[s1, s0], body);

    let src0 = b.source("src0", &[number, string], string);
    let src1 = b.source("src1", &[number, string], number);
    let src2 = b.source("src2", &[string, number], number);
    let r0 = b.resource("r0", "src0", &[], string, None);
    let r1 = b.resource("r1", "src1", &[], number, None);
    let m0 = b.mutation("m0", ms0, number);
    let m1 = b.mutation("m1", ms1, number);
    let m2 = b.mutation("m2", ms0, number);
    b.mutation_refreshes(m0, &[r0, r1]);
    b.mutation_refreshes(m1, &[r0, r1]);
    b.mutation_refreshes(m2, &[r1, r0]);

    let _ = (src0, src1, src2, a0, a1, a2);

    let plan = b.finish().unwrap();
    assert_eq!(plan.writes.len(), 4);
    assert_eq!(plan.actions[0].writes, WritesRange { start: 0, len: 2 });
    assert_eq!(plan.actions[1].writes, WritesRange { start: 0, len: 2 });
    assert_eq!(plan.actions[2].writes, WritesRange { start: 2, len: 2 });

    assert_eq!(plan.source_params.len(), 4);
    assert_eq!(plan.sources[0].params, SourceParamsRange { start: 0, len: 2 });
    assert_eq!(plan.sources[1].params, SourceParamsRange { start: 0, len: 2 });
    assert_eq!(plan.sources[2].params, SourceParamsRange { start: 2, len: 2 });

    assert_eq!(plan.mutation_refreshes.len(), 4);
    assert_eq!(plan.mutations[0].refreshes, MutationRefreshesRange { start: 0, len: 2 });
    assert_eq!(plan.mutations[1].refreshes, MutationRefreshesRange { start: 0, len: 2 });
    assert_eq!(plan.mutations[2].refreshes, MutationRefreshesRange { start: 2, len: 2 });

    let bytes = plan.encode();
    let decoded = Plan::decode(&bytes).unwrap();
    assert_eq!(decoded.encode(), bytes);
}

#[test]
fn shorter_immutable_subruns_fold_into_longer_superruns() {
    let mut b = PlanBuilder::new(1, 2);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let zero = b.constant(&Value::Number(0.0));
    let one = b.constant(&Value::Number(1.0));
    let two = b.constant(&Value::Number(2.0));
    let body = b.constant(&Value::Unit);
    let s0 = b.slot("s0", number, zero);
    let s1 = b.slot("s1", number, zero);
    let s2 = b.slot("s2", number, zero);

    // Writes: [s1] and [s0, s1] are contiguous subruns of [s0, s1, s2].
    let a_short = b.action("short", &[("b", string)], &[s1], body);
    let a_mid = b.action("mid", &[("a", number), ("b", string)], &[s0, s1], body);
    let a_long = b.action(
        "long",
        &[("a", number), ("b", string), ("c", number)],
        &[s0, s1, s2],
        body,
    );
    // Args: [one] and [one, two] are contiguous subruns of [zero, one, two].
    let root = b.node(0, None, None, 0, &[], &[], None);
    b.node(
        1,
        Some(root),
        None,
        0,
        &[],
        &[
            (EventKind::Press, a_short, &[one]),
            (EventKind::Press, a_mid, &[one, two]),
            (EventKind::Press, a_long, &[zero, one, two]),
        ],
        None,
    );
    let plan = b.finish().unwrap();
    assert_eq!(plan.writes.len(), 3);
    assert_eq!(plan.params.len(), 3);
    assert_eq!(plan.args.len(), 3);
    // Verify every action and handler still reads its exact original slice.
    assert_eq!(
        plan.action(a_short).writes.iter().map(|id| plan.write(id).slot).collect::<Vec<_>>(),
        vec![s1]
    );
    assert_eq!(
        plan.action(a_mid).writes.iter().map(|id| plan.write(id).slot).collect::<Vec<_>>(),
        vec![s0, s1]
    );
    assert_eq!(
        plan.action(a_long).writes.iter().map(|id| plan.write(id).slot).collect::<Vec<_>>(),
        vec![s0, s1, s2]
    );
    assert_eq!(
        plan.handlers[0].args.iter().map(|id| plan.arg(id).expr).collect::<Vec<_>>(),
        vec![one]
    );
    assert_eq!(
        plan.handlers[1].args.iter().map(|id| plan.arg(id).expr).collect::<Vec<_>>(),
        vec![one, two]
    );
    assert_eq!(
        plan.handlers[2].args.iter().map(|id| plan.arg(id).expr).collect::<Vec<_>>(),
        vec![zero, one, two]
    );
    let bytes = plan.encode();
    let decoded = Plan::decode(&bytes).unwrap();
    assert_eq!(decoded.encode(), bytes);
}

#[test]
fn literal_only_node_bindings_share_while_dynamic_and_looks_stay_independent() {
    use exact_plan::asm::Asm;
    use exact_plan::{BindingKind, BindingsRange, BindingsRow};

    let mut b = PlanBuilder::new(1, 2);
    let number = b.primitive(TypeKind::Number);
    let zero = b.constant(&Value::Number(0.0));
    let one = b.constant(&Value::Number(1.0));
    let slot = b.slot("s", number, zero);
    let mut dyn_asm = Asm::default();
    dyn_asm.load_slot(slot);
    let dyn_code = b.code(dyn_asm);

    let lit_row = BindingsRow {
        kind: BindingKind::Style,
        id: 7,
        expr: one,
        written: true,
    };
    let dyn_row = BindingsRow {
        kind: BindingKind::Style,
        id: 7,
        expr: dyn_code,
        written: true,
    };

    let root = b.node(0, None, None, 0, &[], &[], None);
    let n0 = b.node(1, Some(root), None, 0, &[lit_row], &[], None);
    let n1 = b.node(1, Some(root), None, 1, &[lit_row], &[], None);
    let n2 = b.node(1, Some(root), None, 2, &[dyn_row], &[], None);
    let n3 = b.node(1, Some(root), None, 3, &[dyn_row], &[], None);
    b.set_looks(n2, &[(1, vec![lit_row]), (3, vec![lit_row])]);
    b.set_looks(n3, &[(1, vec![lit_row]), (3, vec![lit_row])]);

    let plan = b.finish().unwrap();
    // n0 and n1 share the same literal-only binding range.
    assert_eq!(plan.node(n0).bindings, BindingsRange { start: 0, len: 1 });
    assert_eq!(plan.node(n1).bindings, BindingsRange { start: 0, len: 1 });
    // n2 and n3 have identical dynamic bindings and share one immutable storage range.
    assert_eq!(plan.node(n2).bindings, BindingsRange { start: 1, len: 1 });
    assert_eq!(plan.node(n3).bindings, BindingsRange { start: 1, len: 1 });
    // looks.bindings share within their own held-state partition (hover=1 vs pressed=3),
    // staying strictly disjoint from resting node bindings and from other held states.
    assert_eq!(plan.looks[0].bindings, BindingsRange { start: 2, len: 1 });
    assert_eq!(plan.looks[1].bindings, BindingsRange { start: 3, len: 1 });
    assert_eq!(plan.looks[2].bindings, BindingsRange { start: 2, len: 1 });
    assert_eq!(plan.looks[3].bindings, BindingsRange { start: 3, len: 1 });
    assert_eq!(plan.bindings.len(), 4);

    let bytes = plan.encode();
    let decoded = Plan::decode(&bytes).unwrap();
    assert_eq!(decoded.encode(), bytes);
}
