use super::body_links;
use exact_plan::{
    asm::{Arg, Asm},
    builder::PlanBuilder,
    Opcode, Stdlib, TypeKind, Value,
};

#[test]
fn capped_body_links_still_lowers_every_body_before_emitting_resolver() {
    let mut builder = PlanBuilder::new(exact_kernel_style::SCHEMA_DIGEST, 1);
    let num = builder.primitive(TypeKind::Number);
    for i in 0..4_100 {
        let body = builder.constant(&Value::Number(i as f64));
        builder.derive(&format!("d{i}"), num, body);
    }
    let valid = builder.finish().unwrap();
    let links = body_links(&valid, true, false).unwrap();
    assert!(links.contains("body: exact_core_eval::lower"));
    assert!(links.contains("opcodes: exact_core_eval::supports"));
    assert!(!links.contains("static BODIES:"));

    // Invalid opcode in a capped plan is rejected directly by `body_links`.
    let mut bad_opcode = valid.clone();
    let last_offset = bad_opcode.derives.last().unwrap().body.offset as usize;
    bad_opcode.code.to_mut()[last_offset] = u8::MAX;
    let err = body_links(&bad_opcode, true, false).unwrap_err();
    assert!(err.contains("Malformed"), "{err}");

    // Unsupported stdlib call in a capped plan is rejected directly by `body_links`.
    let unsupported = Stdlib::ALL
        .into_iter()
        .find(|&f| !exact_core_eval::calls::supports(f))
        .expect("an unsupported stdlib entry");
    let mut builder = PlanBuilder::from_plan(valid);
    let num = builder.primitive(TypeKind::Number);
    let mut asm = Asm::new();
    for _ in 0..unsupported.arity() {
        asm.number(0.0);
    }
    asm.op(Opcode::Call, &[Arg::Enum(unsupported as u8)]);
    let body = builder.code(asm);
    builder.derive("bad_call", num, body);
    let bad_call = builder.finish().unwrap();
    let err = body_links(&bad_call, true, false).unwrap_err();
    assert!(err.contains(unsupported.name()), "{err}");
}
