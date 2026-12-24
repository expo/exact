use super::refused;
use exact_plan::{bytecode::instructions, table_id, Opcode, Plan, TypeKind};

const ARCHIVE: &str = r#"type Reply = { ok: bool }

source archive(id: string) -> Reply:
  url "https://example.invalid/archive"
  method "POST"
  body json

component App:
  state error = ""
  mutation archived as shape Reply parallel on failed(e, id):
    error = id + e.message
  action remove(id: string):
    send archived = archive(id) key=id
  view:
    column:
      for id in ["a", "b"] key=id:
        button `Archive ${id}` press=remove(id)
        if pending(archived, id):
          text "Saving"
      text `${error} ${pending(archived)}`
"#;

#[test]
fn archive_keeps_the_local_key_out_of_the_source_signature() {
    let formatted =
        contract_syntax::fmt::format_canonical(&ARCHIVE.replace("archived", "key")).unwrap();
    assert!(
        formatted.contains("send key = archive(id) key=id"),
        "{formatted}"
    );
    let p = contract::compile(ARCHIVE).unwrap();
    let p = Plan::decode(&p.encode()).unwrap();
    assert_eq!(p.sources[0].params.len, 1);
    let params = p.action(p.failure_action(0).unwrap()).params;
    assert_eq!(params.len, 2);
    assert_eq!(
        p.type_(p.param(params.iter().last().unwrap()).ty).kind,
        TypeKind::String
    );
    let mut ops = Vec::new();
    p.each_code(&mut |c| {
        for step in instructions(p.code(c)) {
            let ins = step.unwrap();
            if ins.op == Opcode::Send {
                assert_eq!(ins.args[2], 1);
            }
            ops.push(ins.op);
        }
    });
    for op in [
        Opcode::PendingMutation,
        Opcode::PendingKey,
        Opcode::SendKey,
        Opcode::Send,
    ] {
        assert!(ops.contains(&op), "{ops:?}");
    }
    for target in ["ios", "macos", "web"] {
        let errors =
            contract::check_plan_target(&p, target, None, "app.contract".as_ref()).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.to_string().contains("app-owned write store")),
            "{errors:?}"
        );
    }
}

#[test]
fn every_send_and_pending_read_uses_the_same_scalar_type() {
    let single = ARCHIVE
        .replace("failed(e, id)", "failed(e)")
        .replace("id + ", "");
    for key in ["id", "3", "false"] {
        let source = single
            .replace("archive(id) key=id", &format!("archive(id) key={key}"))
            .replace(
                "pending(archived, id)",
                &format!("pending(archived, {key})"),
            );
        contract::compile(&source).unwrap();
    }
    for (from, to) in [
        ("archive(id) key=id", "archive(id)"),
        ("archive(id) key=id", "archive(id) key=[id]"),
        (
            "archive(id) key=id",
            "archive(id) key=id\n    send archived = archive(id)",
        ),
        (
            "archive(id) key=id",
            "archive(id)\n    send archived = archive(id) key=id",
        ),
        (
            "archive(id) key=id",
            "archive(id) key=id\n    send archived = archive(id) key=1",
        ),
        ("pending(archived, id)", "pending(archived, false)"),
        ("parallel", "queue"),
        ("parallel", ""),
    ] {
        let e = refused(&ARCHIVE.replace(from, to));
        assert_eq!(e.id, "type-send-key", "{to}: {e}");
    }
    let source = single.replace("archive(id) key=id", "archive(id)");
    assert_eq!(refused(&source).id, "type-pending-argument");
    assert_eq!(
        refused(&single.replace("parallel", "parallel then done")).id,
        "type-parallel-then"
    );
    let plain = source.replace("pending(archived, id)", "pending(archived)");
    assert!(contract::compile(&plain).unwrap().send_keys.is_empty());
}

#[test]
fn decoding_rejects_mismatched_send_keys_and_failure_parameters() {
    let plan = contract::compile(ARCHIVE).unwrap();
    const WITHOUT_KEYS: u128 = table_id::ALL_MASK & !table_id::SEND_KEY_MASK;
    assert!(Plan::decode_admitted::<WITHOUT_KEYS>(&plan.encode()).is_err());
    let mut bad = plan.clone();
    bad.send_keys.push(bad.send_keys[0].clone());
    assert!(Plan::decode(&bad.encode()).is_err());
    let mut bad = plan.clone();
    bad.mutations[0].mode = exact_plan::MutationMode::Queue;
    assert!(Plan::decode(&bad.encode()).is_err());
    let mut bad = plan.clone();
    bad.send_keys[0].ty = bad.mutations[0].ty;
    assert!(Plan::decode(&bad.encode()).is_err());
    let mut bad = plan.clone();
    let second = bad.action(bad.failure_action(0).unwrap()).params.start + 1;
    bad.params[second as usize].ty = bad
        .types
        .iter()
        .position(|t| t.kind == TypeKind::Bool)
        .map(|i| exact_plan::TypesId(i as u32))
        .unwrap();
    assert!(Plan::decode(&bad.encode()).is_err());
    let mut bad = plan.clone();
    bad.send_keys.clear();
    assert!(Plan::decode(&bad.encode()).is_err());
    let mut bad = plan;
    let key = instructions(&bad.code_bytes())
        .flatten()
        .find(|i| i.op == Opcode::SendKey)
        .unwrap();
    bad.code_mut()[key.pc] = Opcode::PendingMutation as u8;
    assert!(Plan::decode(&bad.encode()).is_err());
}

#[test]
fn a_jump_cannot_skip_the_key_of_a_send() {
    use exact_plan::{
        asm::{Arg, Asm},
        builder::PlanBuilder,
        CodeError, MutationsId,
    };
    let mut b = PlanBuilder::from_plan(contract::compile(ARCHIVE).unwrap());
    let mut asm = Asm::new();
    let send = asm.label();
    let id = b.str("a");
    asm.str(id)
        .jump(send)
        .str(id)
        .op(Opcode::SendKey, &[Arg::Idx(0)])
        .place(send)
        .send(MutationsId(0), b.str("archive"), 1);
    let code = b.code(asm);
    assert!(matches!(
        b.plan().check_code(code),
        Err(CodeError::BadJump { .. })
    ));
}
