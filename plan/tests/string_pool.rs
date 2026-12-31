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
    assert!(!plan
        .strings
        .iter()
        .any(|s| s == "orphan_action#1" || s == "@capture:99:0"));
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
    let mapped = PlanInput::decode_mapped::<{ exact_plan::table_id::ALL_MASK }>(leased)
        .unwrap()
        .into_plan();
    assert!(mapped.strings.is_lent());
    mapped.validate().unwrap();
    assert_eq!(mapped.str(mapped.derives[derive.0 as usize].name), "shown");
    // Verify remapped bytecode Opcode::Str and Opcode::Command operands resolve to live strings.
    let ops: Vec<_> =
        exact_plan::bytecode::instructions(mapped.code(mapped.actions[action.0 as usize].body))
            .map(Result::unwrap)
            .collect();
    assert_eq!(mapped.str(StrId(ops[0].args[0] as u32)), "hello");
    assert_eq!(mapped.str(StrId(ops[1].args[0] as u32)), "focus");
}

#[test]
fn compact_strings_leaves_a_plan_with_an_invalid_reference_unchanged() {
    let mut b = PlanBuilder::new(1, 0);
    let ty = b.primitive(TypeKind::String);
    b.str("dead");
    let init = b.constant(&exact_plan::Value::str("live"));
    b.slot("title", ty, init);
    let plan = b.finish().unwrap();
    let invalid: [fn(&mut Plan); 3] = [
        |p| p.slots[0].name = StrId(u32::MAX),
        |p| p.code_mut()[1..5].fill(0xff),
        // The body starts inside the operand of its first instruction.
        |p| p.slots[0].init.offset += 1,
    ];
    for break_plan in invalid {
        let mut broken = plan.clone();
        break_plan(&mut broken);
        let before = broken.encode();
        broken.compact_strings();
        assert!(broken.encode() == before);
    }
    let mut compact = plan.clone();
    compact.compact_strings();
    assert_eq!(compact.strings.len() + 1, plan.strings.len());
    assert_eq!(
        compact.structure().len() + 4 + "dead".len(),
        plan.structure().len()
    );
}

#[test]
fn native_lookup_refuses_a_damaged_table_only_when_needed() {
    let mut b = PlanBuilder::new(1, 1);
    let ty = b.primitive(TypeKind::String);
    let init = b.constant(&exact_plan::Value::str("en"));
    let slot = b.slot("locale", ty, init);
    b.set_locale(slot);
    b.locale("en", false, "", &[("a", "Hello"), ("b", "Base")]);
    b.locale("de", false, "", &[("a", "Hallo"), ("b", "Welt")]);
    let mut plan = b.finish().unwrap();
    plan.texts.swap(2, 3);
    let unordered = plan.encode();
    plan.texts.swap(2, 3);
    plan.strings.set(plan.texts[3].text.0 as usize, "{");
    for bytes in [unordered, plan.encode()] {
        assert!(Plan::decode(&bytes).is_err());
        let bytes = bytes.leak();
        for input in [
            PlanInput::decode_mapped::<ALL_MASK>(bytes),
            PlanInput::decode::<ALL_MASK>(bytes),
        ] {
            let input = input.unwrap();
            let p = input.plan();
            assert_eq!(p.localized("en", "a"), Some("Hello"));
            assert_eq!(p.localized("de", "a"), None);
            assert_eq!(p.checked_localized("de", "a"), Err("de"));
            assert!(p.validate().is_err());
        }
    }
}
