use exact_plan::{
    builder::PlanBuilder, input::PlanInput, table_id::ALL_MASK, LocalesRow, Plan, PlanError, StrId,
    TextsRange, TextsRow, TypeKind,
};

fn build_large_localized_plan() -> Plan {
    let mut b = PlanBuilder::new(1, 1);
    let str_ty = b.primitive(TypeKind::String);
    let init = b.constant(&exact_plan::Value::str("en"));
    let locale_slot = b.slot("locale", str_ty, init);
    let mut plan = b.finish().unwrap();
    plan.locale = Some(locale_slot);

    let locale_name = StrId(plan.strings.len() as u32);
    plan.strings.push("en");
    let empty = StrId(plan.strings.len() as u32);
    plan.strings.push("");

    let start = plan.texts.len() as u32;
    for i in 0..2500usize {
        let key = StrId(plan.strings.len() as u32);
        plan.strings.push(format!("k.{i:05}"));
        let text = StrId(plan.strings.len() as u32);
        if i % 64 == 0 {
            plan.strings.push(format!(
                "Long message #{i} for {{name}}: {}",
                "localized copy block ".repeat(10)
            ));
        } else {
            plan.strings
                .push(format!("Message #{i} for {{name}} in section {}", i / 16));
        }
        plan.texts.push(TextsRow { key, text });
    }
    plan.locales.push(LocalesRow {
        name: locale_name,
        rtl: false,
        format: empty,
        texts: TextsRange { start, len: 2500 },
    });
    plan.validate().unwrap();
    plan
}

#[test]
fn mapped_plan_borrows_prevalidated_string_spans_across_length_boundaries() {
    let plan = build_large_localized_plan();
    let bytes: &'static [u8] = plan.encode().leak();

    let input = PlanInput::decode_mapped::<ALL_MASK>(bytes).unwrap();
    let decoded = input.plan();
    assert!(decoded.strings.is_lent());
    let range = bytes.as_ptr_range();
    for id in 0..decoded.strings.len() {
        let s = decoded.str(StrId(id as u32));
        assert_eq!(s, plan.str(StrId(id as u32)));
        assert!(range.contains(&s.as_ptr()), "string {id} not borrowed");
    }
    assert_eq!(
        decoded.localized("en", "k.01234"),
        plan.localized("en", "k.01234")
    );
    assert_eq!(decoded.encode(), bytes);
}

#[test]
fn mapped_and_owned_decoders_refuse_corrupted_utf8_identically() {
    let plan = build_large_localized_plan();
    let mut bad = plan.encode();
    let needle = b"k.01500";
    let at = bad.windows(needle.len()).position(|w| w == needle).unwrap();
    bad[at] = 0xff;
    let leaked: &'static [u8] = bad.clone().leak();

    assert_eq!(
        PlanInput::decode::<ALL_MASK>(&bad).err(),
        Some(PlanError::BadUtf8)
    );
    assert_eq!(
        PlanInput::decode_mapped::<ALL_MASK>(leaked).err(),
        Some(PlanError::BadUtf8)
    );
    // Truncate immediately after the damaged string; earlier UTF-8 refusal still wins.
    assert_eq!(
        PlanInput::decode::<ALL_MASK>(&bad[..at + needle.len() + 2]).err(),
        Some(PlanError::BadUtf8)
    );
    assert_eq!(
        PlanInput::decode_mapped::<ALL_MASK>(&leaked[..at + needle.len() + 2]).err(),
        Some(PlanError::BadUtf8)
    );
}


#[test]
fn data_pool_deduplicates_identical_values() {
    let mut b = exact_plan::builder::PlanBuilder::new(1, 0);
    let empty = b.no_data();
    assert_eq!(empty.offset, 0);
    assert_eq!(empty.len, 0);
    let a = b.data(&exact_plan::Value::list(Vec::new()));
    let c = b.data(&exact_plan::Value::list(Vec::new()));
    let d = b.data(&exact_plan::Value::str("distinct"));
    let e = b.data(&exact_plan::Value::str("distinct"));
    assert_eq!(a, c);
    assert_eq!(d, e);
    assert_ne!(a, d);
    let plan = b.finish().unwrap();
    assert_eq!(plan.data.len() as u32, a.len + d.len);
    assert_eq!(
        exact_plan::Value::from_bytes(plan.bytes(a)).unwrap(),
        exact_plan::Value::list(Vec::new())
    );
    assert_eq!(
        exact_plan::Value::from_bytes(plan.bytes(d)).unwrap(),
        exact_plan::Value::str("distinct")
    );
    let decoded = Plan::decode(&plan.encode()).unwrap();
    decoded.validate().unwrap();
    assert_eq!(decoded.data.len(), plan.data.len());
}

#[test]
fn compact_strings_remaps_tables_bytecode_commands_and_preserves_structure_and_native_roundtrip() {
    let mut b = exact_plan::builder::PlanBuilder::new(1, 0);
    let ty = b.primitive(exact_plan::TypeKind::String);
    let _dead1 = b.str("orphan_action#1");
    let _dead2 = b.str("@capture:99:0");
    let live_lit = b.str("hello");
    let cmd_name = b.str("focus");
    let mut asm = exact_plan::asm::Asm::default();
    asm.str(live_lit);
    let code = b.code(asm);
    let mut act_asm = exact_plan::asm::Asm::default();
    act_asm.str(live_lit);
    act_asm.command(cmd_name, 1);
    let act_code = b.code(act_asm);
    let slot = b.slot("title", ty, code);
    let derive = b.derive("shown", ty, code);
    let action = b.action("go", &[], &[], act_code);
    let mut plan = b.finish().unwrap();
    // Inject a duplicate string to verify duplicate collapse alongside dead-string removal.
    let dup_id = StrId(plan.strings.len() as u32);
    plan.strings.push("shown");
    plan.derives[derive.0 as usize].name = dup_id;

    let before_len = plan.strings.len();
    plan.compact_strings();

    // Dead strings removed, duplicate collapsed, no stale StrIds remain.
    assert!(plan.strings.len() < before_len);
    assert!(!plan.strings.iter().any(|s| s == "orphan_action#1" || s == "@capture:99:0"));
    assert_eq!(plan.strings.iter().filter(|&s| s == "shown").count(), 1);
    assert_eq!(plan.str(plan.slots[slot.0 as usize].name), "title");
    assert_eq!(plan.str(plan.derives[derive.0 as usize].name), "shown");
    assert_eq!(plan.str(plan.actions[action.0 as usize].name), "go");

    // Warm-cache / with_design compatibility: compaction is idempotent and with_design succeeds across a design edit.
    let after_structure = plan.structure();
    plan.compact_strings();
    assert_eq!(plan.structure(), after_structure);
    assert!(plan.with_design(&plan).is_some());

    // Owned + mapped (native zero-copy) roundtrip validation.
    let wire = plan.encode();
    let owned = Plan::decode(&wire).unwrap();
    owned.validate().unwrap();
    let leased: &'static [u8] = Box::leak(wire.into_boxed_slice());
    use exact_plan::input::IntoPlan;
    let mapped = PlanInput::decode_mapped::<{ exact_plan::table_id::ALL_MASK }>(leased).unwrap().into_plan();
    assert!(mapped.strings.is_lent());
    mapped.validate().unwrap();
    assert_eq!(mapped.str(mapped.derives[derive.0 as usize].name), "shown");
    // Verify remapped bytecode Opcode::Str and Opcode::Command operands resolve to live strings.
    let ops: Vec<_> = exact_plan::bytecode::instructions(mapped.code(mapped.actions[action.0 as usize].body))
        .map(Result::unwrap)
        .collect();
    assert_eq!(mapped.str(StrId(ops[0].args[0] as u32)), "hello");
    assert_eq!(mapped.str(StrId(ops[1].args[0] as u32)), "focus");
}

#[test]
fn identical_non_input_handler_ranges_share_rows_while_input_stays_per_node() {
    use exact_plan::{ActionsId, EventKind, NodesId};
    let mut b = PlanBuilder::new(1, 1);
    let body = b.code(exact_plan::asm::Asm::new());
    let act = b.action("go", &[], &[], body);
    let root = b.node(0, None, None, 0, &[], &[], None);
    let n1 = b.node(0, Some(root), None, 0, &[], &[(EventKind::Press, act, &[])], None);
    let n2 = b.node(0, Some(root), None, 1, &[], &[(EventKind::Press, act, &[])], None);
    let n3 = b.node(0, Some(root), None, 2, &[], &[(EventKind::Input, act, &[])], None);
    let n4 = b.node(0, Some(root), None, 3, &[], &[(EventKind::Input, act, &[])], None);
    let plan = b.finish().unwrap();
    assert_eq!(plan.node(n1).handlers, plan.node(n2).handlers, "identical Press ranges share");
    assert_ne!(plan.node(n3).handlers.start, plan.node(n4).handlers.start, "Input ranges stay per-node");
    assert_eq!(plan.handlers.len(), 3, "1 shared Press + 2 distinct Input rows");
    assert_eq!(plan.handler(plan.node(n1).handlers.iter().next().unwrap()).action, ActionsId(0));
    assert_eq!(n1, NodesId(1));
    assert_eq!(n2, NodesId(2));
}
