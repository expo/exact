//! Equal runs of a table share one span; unequal runs stay apart, and the
//! shared plan decodes to the same plan.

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
fn equal_writes_source_params_and_refreshes_share_one_span() {
    let mut b = PlanBuilder::new(1, 2);
    let number = b.primitive(TypeKind::Number);
    let string = b.primitive(TypeKind::String);
    let zero = b.constant(&Value::Number(0.0));
    let body = b.constant(&Value::Unit);
    let [x, y] = ["x", "y"].map(|name| b.slot(name, number, zero));
    for (name, writes) in [("a", [x, y]), ("b", [x, y]), ("c", [y, x])] {
        b.action(name, &[], &writes, body);
    }
    b.source("p", &[number, string], string);
    b.source("q", &[number, string], string);
    b.source("r", &[string, number], string);
    let [p, q] = ["p", "q"].map(|source| b.resource(source, source, &[], string, None));
    let optional = b.option(number);
    let none = b.constant(&Value::Option(None));
    for (name, refreshes) in [("m", [p, q]), ("n", [p, q]), ("o", [q, p])] {
        let slot = b.slot(name, optional, none);
        let mutation = b.mutation(name, slot, number);
        b.mutation_refreshes(mutation, &refreshes);
    }
    let plan = b.finish().unwrap();

    let writes: Vec<WritesRange> = plan.actions.iter().map(|a| a.writes).collect();
    let [shared, apart] = [0, 2].map(|start| WritesRange { start, len: 2 });
    assert_eq!(writes, [shared, shared, apart]);
    assert_eq!(plan.writes.len(), 4);

    let params: Vec<SourceParamsRange> = plan.sources.iter().map(|s| s.params).collect();
    let [shared, apart] = [0, 2].map(|start| SourceParamsRange { start, len: 2 });
    assert_eq!(params, [shared, shared, apart]);
    assert_eq!(plan.source_params.len(), 4);

    let refreshes: Vec<_> = plan.mutations.iter().map(|m| m.refreshes).collect();
    let [shared, apart] = [0, 2].map(|start| MutationRefreshesRange { start, len: 2 });
    assert_eq!(refreshes, [shared, shared, apart]);
    assert_eq!(plan.mutation_refreshes.len(), 4);

    let bytes = plan.encode();
    assert_eq!(Plan::decode(&bytes).unwrap().encode(), bytes);
}
