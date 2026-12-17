use exact_plan::{
    asm::{Arg, Asm},
    builder::PlanBuilder,
    Opcode, Plan, Stdlib, TypeKind, Value,
};

#[test]
fn development_links_do_not_embed_app_operands_or_change_other_selections() {
    let app = |n: u32| {
        contract::compile(&format!(
            "component App:\n  state n = 0\n  action increment:\n    n = n + {n}\n  view:\n    button n.toString() press=increment\n"
        ))
        .unwrap()
    };
    let first = app(1);
    let second = app(7);
    assert_ne!(
        exact_core_link::emit(&first).unwrap(),
        exact_core_link::emit(&second).unwrap()
    );
    for emit in [
        exact_core_link::emit_appkit_development,
        exact_core_link::emit_uikit_development,
    ] {
        let dev = emit(&first, false, false, false, false).unwrap();
        assert_eq!(dev, emit(&second, false, false, false, false).unwrap());
        assert!(dev.contains("body: exact_core_eval::lower"));
        assert!(dev.contains("opcodes: exact_core_eval::supports"));
    }
    let android = |p: &Plan| exact_core_link::emit_module_development(p, false, false).unwrap();
    assert_eq!(android(&first), android(&second));
    let plain = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    assert_ne!(android(&first), android(&plain));
    assert!(!android(&plain).contains("body: exact_core_eval::lower"));
}

fn plan_with_literal_bodies(total_bodies: usize) -> Plan {
    let base = contract::compile("component App:\n  view:\n    text \"hi\"\n").unwrap();
    let mut existing = std::collections::BTreeSet::new();
    base.each_code(&mut |row| {
        if row.len > 0 {
            existing.insert(base.code(row).to_vec());
        }
    });
    let extra = total_bodies.checked_sub(existing.len()).unwrap();
    let mut builder = PlanBuilder::from_plan(base);
    let num = builder.primitive(TypeKind::Number);
    for i in 0..extra {
        let body = builder.constant(&Value::Number(i as f64));
        builder.derive(&format!("d{i}"), num, body);
    }
    builder.finish().unwrap()
}

fn plan_with_large_wire_bytes(body_count: usize, additions_per_body: usize) -> Plan {
    let base = contract::compile("component App:\n  view:\n    text \"hi\"\n").unwrap();
    let mut builder = PlanBuilder::from_plan(base);
    let num = builder.primitive(TypeKind::Number);
    for i in 0..body_count {
        let mut asm = Asm::new();
        asm.number(i as f64);
        for _ in 0..additions_per_body {
            asm.number(1.0).simple(Opcode::Add);
        }
        let body = builder.code(asm);
        builder.derive(&format!("w{i}"), num, body);
    }
    builder.finish().unwrap()
}

/// Plans above the static body count or wire-byte cap keep only the admitted wire bytes and
/// lower a hit on boot, still failing closed on invalid or unsupported bodies at build time
/// (LLP 1172 P9, LLP 1172.008.002 D1).
#[test]
fn large_plans_cap_static_body_tables_and_still_validate_at_build() {
    let over_count = plan_with_literal_bodies(4_100);
    assert_capped(&exact_core_link::emit(&over_count).unwrap());

    // Exceeding the wire-byte cap with <= 4,096 distinct bodies also uses `lower`.
    let over_bytes = plan_with_large_wire_bytes(300, 100);
    let wire_bytes: usize = {
        let mut unique = std::collections::BTreeSet::new();
        over_bytes.each_code(&mut |row| {
            if row.len > 0 {
                unique.insert(over_bytes.code(row));
            }
        });
        assert!(unique.len() <= 4_096);
        unique.iter().map(|b| b.len()).sum()
    };
    assert!(wire_bytes > 262_144);
    assert_capped(&exact_core_link::emit(&over_bytes).unwrap());

    // Fail closed when a capped plan carries an unsupported stdlib call.
    let unsupported = Stdlib::ALL
        .into_iter()
        .find(|&f| !exact_core_eval::calls::supports(f))
        .expect("an unsupported stdlib entry");
    let mut builder = PlanBuilder::from_plan(over_count.clone());
    let num = builder.primitive(TypeKind::Number);
    let mut call_asm = Asm::new();
    for _ in 0..unsupported.arity() {
        call_asm.number(0.0);
    }
    call_asm.op(Opcode::Call, &[Arg::Enum(unsupported as u8)]);
    let call_code = builder.code(call_asm);
    builder.derive("bad_call", num, call_code);
    let bad_call = builder.finish().unwrap();
    let err = exact_core_link::emit(&bad_call).unwrap_err();
    assert!(err.contains(unsupported.name()), "{err}");

    // Fail closed when a capped plan carries an invalid opcode byte.
    let mut bad_opcode = over_count;
    let last_offset = bad_opcode.derives.last().unwrap().body.offset as usize;
    bad_opcode.code.to_mut()[last_offset] = u8::MAX;
    assert!(exact_core_link::emit(&bad_opcode).is_err());
}

fn assert_capped(links: &str) {
    assert!(links.contains("static BODIES:"));
    assert!(links.contains("Ok(i) => exact_core_eval::lower(BODIES[i].0),"));
    assert!(links.contains("opcodes: |_| true,"));
    assert!(!links.contains("exact_core_eval::Step {"));
    assert!(!links.contains("body: exact_core_eval::lower"));
}

/// Medium plans keep the static body table and small/reference plans stay byte-identical.
#[test]
fn medium_and_small_plans_keep_static_body_tables() {
    let medium = plan_with_literal_bodies(300);
    let medium_links = exact_core_link::emit(&medium).unwrap();
    assert!(medium_links.contains("static BODIES:"));
    assert!(medium_links.contains("exact_core_eval::Step {"));
    assert!(medium_links.contains("opcodes: |_| true,"));
    assert!(!medium_links.contains("exact_core_eval::lower"));

    let at_cap = plan_with_literal_bodies(4_096);
    let at_cap_links = exact_core_link::emit(&at_cap).unwrap();
    assert!(at_cap_links.contains("exact_core_eval::Step {"));
    assert!(!at_cap_links.contains("exact_core_eval::lower"));

    let calls = contract::compile(include_str!("../fixtures/products/calls.contract")).unwrap();
    let calls_links = exact_core_link::emit(&calls).unwrap();
    assert_eq!(calls_links, include_str!("../fixtures/products/calls.expr"));
    assert!(!calls_links.contains("exact_core_eval::lower"));

    let hello_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/hello/app.contract");
    let hello = contract::compile_path(&hello_path).unwrap();
    let hello_links = exact_core_link::emit(&hello).unwrap();
    assert!(!hello_links.contains("exact_core_eval::lower"));
    assert!(!hello_links.contains("static BODIES:"));
}
