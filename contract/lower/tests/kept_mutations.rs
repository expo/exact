use exact_plan::Plan;

const APP: &str = r#"type Order = {
  id: string,
}
api shop:
  url "https://shop.example"
  source buy(item: string) -> Order:
    post "/orders"
    header "Idempotency-Key" "{operation}"
    body json
    timeout 20000
  source close() -> Order?:
    post "/orders/{operation}/close"
component App:
  state problem = ""
  mutation bought as shape Order
    keep 5m
    closes shop.close within 30d
    then thanks
    on failed(e):
      problem = e.message
  derive reference = operation(bought)?.id ?? ""
  action thanks:
    problem = "done"
  action buy:
    send bought = shop.buy("ticket")
  view:
    text reference
"#;

fn compile(src: &str) -> Result<Plan, (String, contract_syntax::Span, String)> {
    let f = contract_syntax::parse(src).map_err(|e| (e.id.into(), e.span, e.message))?;
    let c = contract_types::check(&f, contract_lower::tags::style)
        .map_err(|e| (e.id.into(), e.span, e.message))?;
    let a = contract_analyze::check(&c).map_err(|e| (e.id.into(), e.span, e.message))?;
    contract_lower::lower(&c, &a, None).map_err(|e| (e.id.into(), e.span, e.message))
}

#[test]
fn example() {
    let plan = compile(APP).unwrap();
    let [row] = plan.kept_mutations.as_slice() else {
        panic!("one operation")
    };
    let mutation = &plan.mutations[row.mutation.0 as usize];
    for (kind, visited, expected) in contract_lower::termination::Check::new(&plan)
        .coverage()
        .rows()
    {
        assert_eq!(visited, expected, "{kind}");
    }
    assert_eq!(
        (plan.str(mutation.name), row.keep_ms, row.within_ms),
        ("bought", 300_000.0, 2_592_000_000.0)
    );
    assert_eq!(plan.str(plan.slot(row.operation).name), "@operation:bought");
    assert_eq!(
        plan.str(plan.sources[row.closes.unwrap().0 as usize].name),
        "shop__close"
    );
    let buy = plan.fetch_named("shop__buy").unwrap();
    let close = plan.fetch_named("shop__close").unwrap();
    assert_eq!(
        plan.str(close.url),
        "https://shop.example/orders/{operation}/close"
    );
    assert_eq!(
        plan.fetch_parts(buy.headers).collect::<Vec<_>>(),
        [("Idempotency-Key", "{operation}")]
    );
    assert_eq!(
        plan.fetch_parts(buy.params).collect::<Vec<_>>(),
        [("item", "")]
    );
    assert!(plan.source_uses_operation(close.source));
    let derive = plan
        .derives
        .iter()
        .find(|d| plan.str(d.name) == "reference")
        .unwrap();
    assert!(exact_plan::bytecode::instructions(plan.code(derive.body))
        .flatten()
        .any(|s| s.op == exact_plan::Opcode::LoadSlot && s.args[0] == row.operation.0 as u64));
    assert_eq!(
        Plan::decode(&plan.encode()).unwrap().encode(),
        plan.encode()
    );
    let operation = plan.type_(plan.slot(row.operation).ty).elem.unwrap();
    let fields = plan.type_(operation).fields;
    let state = plan.field(fields.iter().last().unwrap()).ty;
    assert_eq!(
        plan.type_(state)
            .fields
            .iter()
            .map(|f| plan.str(plan.field(f).name))
            .collect::<Vec<_>>(),
        ["waiting", "sending", "checking", "closing", "lost"]
    );
}

fn without_keep() -> String {
    APP.replace("    keep 5m\n", "")
        .replace("    closes shop.close within 30d\n", "")
}

#[test]
fn refusals() {
    let cases = [
        (APP.replace("component App:", "component Root:\n  view:\n    App()\ncomponent App:"), "type-keep-root"),
        (APP.replace("Idempotency-Key\" \"{operation}", "Idempotency-Key\" \"literal"), "type-keep-operation"),
        (without_keep(), "type-operation-send"),
        (APP.replace("  derive reference", "  resource order = shop.buy(\"ticket\") as shape Order\n  derive reference"), "type-operation-resource"),
        (APP.replace("  derive reference", "  resource order = plain() as shape Order else shop__buy(\"ticket\")\n  derive reference"), "type-operation-resource"),
        (APP.replace("source close()", "source close(id: string)"), "type-keep-closes"),
        (APP.replace("/orders/{operation}/close", "/orders/close"), "type-keep-closes"),
        (APP.replace("post \"/orders/{operation}/close\"", "get \"/orders/{operation}/close\""), "type-keep-closes"),
        (APP.replace("post \"/orders/{operation}/close\"", "post \"/orders/{operation}/close\"\n    readonly"), "type-keep-closes"),
        (APP.replace("source close() -> Order?", "source close() -> Order"), "type-keep-closes"),
        (APP.replace("source close() -> Order?", "source close() -> string?"), "type-keep-closes"),
        (APP.replace("within 30d", "within 5m"), "type-closes-duration"),
        (APP.replace("within 30d", "within 0s"), "type-closes-duration"),
        (APP.replace("keep 5m", "keep 0s"), "type-keep-duration"),
        (APP.replace("keep 5m", "keep 31d"), "type-keep-duration"),
        (APP.replace("keep 5m", "keep 5m for 42"), "type-keep-owner"),
        (APP.replace("keep 5m", "keep 5m for some(42)"), "type-keep-owner"),
        (APP.replace("    closes shop.close within 30d\n", "").replace("https://shop.example", "wss://shop.example"), "type-keep-source"),
        (APP.replace("    keep 5m", "    parallel keep 5m"), "type-keep-parallel"),
        (APP.replace("shop.buy(\"ticket\")", "shop.buy(\"ticket\") key=\"ticket\""), "type-keep-key"),
        (APP.replace("send bought = shop.buy", "send bought = appBuy"), "type-keep-source"),
        (APP.replace("    body json", "    body json\n    live"), "type-keep-source"),
        (APP.replace("keep 5m", "keep 1.5m"), "syntax-mutation-duration"),
        (APP.replace("source buy(item: string)", "source buy(item: Picked)").replace("shop.buy(\"ticket\")", "shop.buy(file)"), "type-keep-source"),
        (APP.replace("    keep 5m\n", ""), "type-closes-keep"),
        (without_keep().replace("{operation}", "literal"), "type-operation-argument"),
        (APP.replace("source buy(item: string)", "source buy(operation: string)"), "type-keep-operation"),
        (APP.replace("action buy:", "action buy(bought: string):").replace("    send bought = shop.buy(\"ticket\")", "    problem = operation(bought)?.id ?? \"\""), "type-operation-argument"),
    ];
    let failures: Vec<_> = cases
        .into_iter()
        .filter_map(|(src, id)| check_refusal(compile(&src).err().as_ref(), id).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_refusal(
    found: Option<&(String, contract_syntax::Span, String)>,
    expected: &str,
) -> Result<(), String> {
    match found {
        Some((id, span, repair))
            if id == expected && span.line > 0 && span.col > 0 && !repair.is_empty() =>
        {
            Ok(())
        }
        other => Err(format!("{expected}: {other:?}")),
    }
}

#[test]
fn seeded_refusal_removed() {
    let found = compile(&APP.replace("keep 5m", "keep 0s")).err();
    check_refusal(found.as_ref(), "type-keep-duration").unwrap();
    let removed = found.filter(|(id, _, _)| id != "type-keep-duration");
    assert!(check_refusal(removed.as_ref(), "type-keep-duration").is_err());
}

#[test]
fn inline_queue_owner_and_optional_closing() {
    for (duration, expected_ms) in [
        ("300000", 300_000.0),
        ("300000ms", 300_000.0),
        ("300s", 300_000.0),
        ("5m", 300_000.0),
        ("1h", 3_600_000.0),
        ("30d", 2_592_000_000.0),
    ] {
        let src = APP
            .replace("    keep 5m\n    closes shop.close within 30d\n", "")
            .replace(
                "mutation bought as shape Order",
                &format!(
                    "mutation bought as shape Order queue keep {duration} for some(\"account\")"
                ),
            );
        let plan = compile(&src).unwrap();
        let formatted = contract_syntax::fmt::format(&src).unwrap();
        assert_eq!(compile(&formatted).unwrap().encode(), plan.encode());
        let row = &plan.kept_mutations[0];
        assert_eq!(row.keep_ms, expected_ms, "{duration}");
        let owner: Vec<_> = exact_plan::bytecode::instructions(plan.code(row.owner))
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            owner.iter().map(|s| s.op).collect::<Vec<_>>(),
            [
                exact_plan::Opcode::Str,
                exact_plan::Opcode::Some,
                exact_plan::Opcode::Return
            ]
        );
        assert_eq!(
            plan.str(exact_plan::StrId(owner[0].args[0] as u32)),
            "account"
        );
        assert_eq!(row.closes, None);
        assert_eq!(row.within_ms, 0.0);
        assert_eq!(plan.mutations[0].mode, exact_plan::MutationMode::Queue);
    }
    let src = APP.replace("    keep 5m", "    keep 5m for \"account\"");
    compile(&src).unwrap();
    compile(&APP.replace("within 30d", "within 365d")).unwrap();
    let matched = APP
        .replace(
            "operation(bought)?.id ?? \"\"",
            "match operation(bought) { case some(op) => op.id, case none => \"\" }",
        )
        .replace(
            "    text reference",
            "    column:\n      if reference != \"\":\n        text reference",
        );
    compile(&matched).unwrap();
    let graphql = APP.replace("    post \"/orders/{operation}/close\"", "    url \"https://shop.example/orders/{operation}/close\"\n    graphql \"mutation { close { id } }\"");
    compile(&graphql).unwrap();
}

#[test]
fn seeded_marker_lowered_as_literal() {
    let mut plan = compile(APP).unwrap();
    let literal = plan.fetch_named("shop__buy").unwrap().url;
    let closing = plan.kept_mutations[0].closes.unwrap();
    plan.fetches
        .iter_mut()
        .find(|f| f.source == closing)
        .unwrap()
        .url = literal;
    assert!(matches!(
        Plan::decode(&plan.encode()),
        Err(exact_plan::PlanError::BadReference {
            table: "kept_mutations",
            field: "closes",
            ..
        })
    ));
}

#[test]
fn invalid_plan_rows_are_refused() {
    let plan = compile(APP).unwrap();
    for field in [
        "keep_ms",
        "within_ms",
        "operation",
        "owner",
        "closes",
        "mutation",
    ] {
        let mut broken = plan.clone();
        let buy = broken.fetch_named("shop__buy").unwrap().source;
        let row = &mut broken.kept_mutations[0];
        match field {
            "keep_ms" => row.keep_ms = 0.0,
            "within_ms" => row.within_ms = row.keep_ms,
            "operation" => row.operation = broken.mutations[0].slot,
            "owner" => row.owner.len = 0,
            "closes" => row.closes = Some(buy),
            "mutation" => broken.mutations[0].mode = exact_plan::MutationMode::Parallel,
            _ => unreachable!(),
        }
        let failure = Plan::decode(&broken.encode()).unwrap_err();
        assert!(
            matches!(failure,
            exact_plan::PlanError::BadReference { table: "kept_mutations", field: found, .. }
            | exact_plan::PlanError::BadCode { table: "kept_mutations", field: found, .. } if found == field),
            "{field}: {failure:?}"
        );
    }
    let mut duplicate = plan.clone();
    duplicate
        .kept_mutations
        .push(plan.kept_mutations[0].clone());
    assert!(Plan::decode(&duplicate.encode()).is_err());
}

#[test]
fn owners_are_checked_without_actions() {
    let plain = "component App:\n  mutation saved as shape string keep 1s for 42\n  view:\n    text \"Ready\"\n";
    check_refusal(compile(plain).err().as_ref(), "type-keep-owner").unwrap();
}

#[test]
fn owner_outcomes_are_normalized_in_place() {
    let owner = "(user is Ok ? user : \"\")";
    let direct = format!("component App:\n  resource user = who() as shape string\n  mutation saved as shape string keep 1s for {owner}\n  action clear:\n    saved = none\n  view:\n    text \"Ready\"\n");
    compile(&direct).unwrap();
}

#[test]
fn closing_graphql_subscriptions_are_refused() {
    let source = APP.replace("    post \"/orders/{operation}/close\"", "    url \"https://shop.example/orders/{operation}/close\"\n    graphql \"subscription { close { id } }\"");
    check_refusal(compile(&source).err().as_ref(), "type-keep-closes").unwrap();
}

#[test]
fn enum_payloads_cannot_hide_a_picked_file() {
    let source = APP
        .replace(
            "type Order =",
            "enum Upload = File(file: Picked) | Empty\ntype Order =",
        )
        .replace("source buy(item: string)", "source buy(item: Upload)")
        .replace("shop.buy(\"ticket\")", "shop.buy(Upload.Empty)");
    check_refusal(compile(&source).err().as_ref(), "type-keep-source").unwrap();
}

#[test]
fn operation_sources_cannot_supply_static_pages_or_collections() {
    let pages = "source slugs() -> string[]:\n  url \"https://shop.example/{operation}\"\nroutes nav:\n  home \"/\"\n  item \"/item/:id\" render=build pages=slugs()\ncomponent App:\n  view:\n    text \"Ready\"\n";
    check_refusal(compile(pages).err().as_ref(), "type-operation-use").unwrap();
}

#[test]
fn operation_sources_cannot_serve_collections() {
    let src = "type Item = { id: string }\nsource items() -> Item[]:\n  url \"https://shop.example/{operation}\"\ncollection rows: Item key id from items():\n  order (id)\ncomponent App:\n  view:\n    text \"Ready\"\n";
    check_refusal(compile(src).err().as_ref(), "type-operation-use").unwrap();
}

#[test]
fn every_kept_send_requires_its_marker_in_the_plan() {
    let mut plan = compile(APP).unwrap();
    let fetch = plan.fetch_named("shop__buy").unwrap();
    let literal = fetch.url;
    let header = fetch.headers.start;
    plan.fetch_parts[header as usize].value = literal;
    assert!(
        Plan::decode(&plan.encode()).is_err(),
        "a kept Send loses its operation marker"
    );
}

#[test]
fn anonymous_owner_code_keeps_none_and_empty_string() {
    for (owner, expected) in [
        ("none", exact_plan::Opcode::None),
        ("\"\"", exact_plan::Opcode::Str),
    ] {
        let plan = compile(&APP.replace("keep 5m", &format!("keep 5m for {owner}"))).unwrap();
        let row = &plan.kept_mutations[0];
        let ops: Vec<_> = exact_plan::bytecode::instructions(plan.code(row.owner))
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            ops.iter().map(|s| s.op).collect::<Vec<_>>(),
            [expected, exact_plan::Opcode::Return]
        );
        if expected == exact_plan::Opcode::Str {
            assert_eq!(plan.str(exact_plan::StrId(ops[0].args[0] as u32)), "");
        }
    }
}
