//! Portable correctness, ID-preservation, relocation, and round-trip tests for `Plan::share_code`.

use exact_plan::asm::Asm;
use exact_plan::builder::PlanBuilder;
use exact_plan::{Opcode, Plan, TypeKind};

#[test]
fn share_code_extracts_parameterized_branching_bodies_and_preserves_ids_and_relocations() {
    let mut b = PlanBuilder::new(0, 0);
    let num_ty = b.primitive(TypeKind::Number);
    let str_ty = b.primitive(TypeKind::String);
    let s_a = b.str("branch-zero-long-payload");
    let s_b = b.str("branch-nonzero-long-payload");
    let s_c = b.str("-suffix-constant");

    let mut slot_ids = Vec::new();
    let mut derive_ids = Vec::new();
    for i in 0..8usize {
        let init = b.constant(&exact_plan::Value::Number(i as f64));
        let slot = b.slot(&format!("s{i}"), num_ty, init);
        slot_ids.push(slot);

        // Repeated branching body: `let x = slot[i]; (x == 0 ? s_a : s_b) + s_c`
        let mut asm = Asm::new();
        let else_lbl = asm.label();
        let end_lbl = asm.label();
        asm.load_slot(slot);
        asm.simple(Opcode::BindLocal);
        asm.load_local(0);
        asm.number(0.0);
        asm.simple(Opcode::Eq);
        asm.jump_if_false(else_lbl);
        asm.str(s_a);
        asm.jump(end_lbl);
        asm.place(else_lbl);
        asm.str(s_b);
        asm.place(end_lbl);
        asm.str(s_c);
        asm.simple(Opcode::Concat);
        asm.simple(Opcode::DropLocal);
        let body = b.code(asm);
        let d = b.derive(&format!("d{i}"), str_ty, body);
        derive_ids.push(d);
    }

    let mut plan = b.finish().expect("valid initial plan");
    let before_wire = plan.encode();
    let before_pool = plan.code.len();
    assert_eq!(plan.functions.len(), 0);

    let report = plan.share_all_code();
    assert_eq!(report.functions_added, 1, "expected 1 canonical function: {report:?}");
    assert_eq!(report.bodies_rewritten, 8);
    assert!(report.pool_bytes_after < before_pool, "code pool must shrink");

    // Table row counts and IDs preserved.
    assert_eq!(plan.slots.len(), slot_ids.len());
    assert_eq!(plan.derives.len(), derive_ids.len());
    assert_eq!(plan.functions.len(), 1);
    assert_eq!(plan.functions[0].arity, 1);

    // Validated round-trip and smaller encoded .plan bytes.
    plan.validate().expect("shared plan must validate");
    let after_wire = plan.encode();
    assert!(after_wire.len() < before_wire.len(), "encoded .plan must shrink");
    let decoded = Plan::decode(&after_wire).expect("round-trip decode");
    decoded.validate().expect("decoded plan must validate");
    assert_eq!(decoded.structure(), plan.structure(), "structure() must be idempotent");

    // Running share_code a second time is a no-op (zero avoidable residual duplication).
    let mut again = decoded;
    let report2 = again.share_all_code();
    assert_eq!(report2.functions_added, 0);
    assert_eq!(report2.bodies_rewritten, 0);
}

#[test]
fn share_code_does_not_extract_side_effectful_action_bodies() {
    let mut b = PlanBuilder::new(0, 0);
    let num_ty = b.primitive(TypeKind::Number);
    for i in 0..6usize {
        let init = b.constant(&exact_plan::Value::Number(0.0));
        let slot = b.slot(&format!("s{i}"), num_ty, init);
        let mut asm = Asm::new();
        asm.load_slot(slot);
        asm.number(1.0);
        asm.simple(Opcode::Add);
        asm.number(2.0);
        asm.simple(Opcode::Mul);
        asm.number(3.0);
        asm.simple(Opcode::Add);
        asm.store_slot(slot);
        asm.simple(Opcode::Unit);
        let body = b.code(asm);
        b.action(&format!("a{i}"), &[], &[slot], body);
    }
    let mut plan = b.finish().unwrap();
    let report = plan.share_all_code();
    assert_eq!(report.functions_added, 0, "side-effectful StoreSlot bodies must not be extracted");
    assert_eq!(plan.functions.len(), 0);
}

#[test]
fn share_all_code_covers_all_three_stages_and_matches_compacted_finish_bytes() {
    let build_plan = |uncompacted: bool| {
        let mut b = PlanBuilder::new(0, 0);
        let bool_ty = b.primitive(TypeKind::Bool);
        let num_ty = b.primitive(TypeKind::Number);
        let str_ty = b.primitive(TypeKind::String);
        let s_a = b.str("stage-alpha-long-constant-payload-");
        let s_b = b.str("stage-beta-long-constant-payload-");
        let s_c = b.str("-stage-gamma-suffix");
        let s_fb = b.str("fb");
        for i in 0..4usize {
            let c_init = b.constant(&exact_plan::Value::Bool(true));
            let c_slot = b.slot(&format!("c{i}"), bool_ty, c_init);
            let n_init = b.constant(&exact_plan::Value::Number(i as f64));
            let n_slot = b.slot(&format!("n{i}"), num_ty, n_init);
            let o_init = b.constant(&exact_plan::Value::str(""));
            let o_slot = b.slot(&format!("o{i}"), str_ty, o_init);
            let mut w = Asm::new();
            let we = w.label();
            let wd = w.label();
            w.load_slot(n_slot);
            w.number(0.0);
            w.simple(Opcode::Eq);
            w.jump_if_false(we);
            w.str(s_a);
            w.jump(wd);
            w.place(we);
            w.str(s_b);
            w.place(wd);
            let w_code = b.code(w);
            let lazy_d = b.derive(&format!("whole{i}"), str_ty, w_code);
            let mut arm = Asm::new();
            let ae = arm.label();
            let ad = arm.label();
            let ie = arm.label();
            let id = arm.label();
            arm.load_slot(c_slot);
            arm.jump_if_false(ae);
            arm.str(s_fb);
            arm.jump(ad);
            arm.place(ae);
            arm.load_derive(lazy_d);
            arm.simple(Opcode::BindLocal);
            arm.load_local(0);
            arm.str(s_a);
            arm.simple(Opcode::Eq);
            arm.jump_if_false(ie);
            arm.str(s_a);
            arm.jump(id);
            arm.place(ie);
            arm.str(s_b);
            arm.place(id);
            arm.str(s_c);
            arm.simple(Opcode::Concat);
            arm.str(s_a);
            arm.simple(Opcode::Concat);
            arm.str(s_b);
            arm.simple(Opcode::Concat);
            arm.simple(Opcode::DropLocal);
            arm.place(ad);
            let arm_code = b.code(arm);
            b.derive(&format!("arm{i}"), str_ty, arm_code);
            let mut act = Asm::new();
            let xe = act.label();
            let xd = act.label();
            act.load_param(0);
            act.simple(Opcode::BindLocal);
            act.load_local(0);
            act.number(0.0);
            act.simple(Opcode::Eq);
            act.jump_if_false(xe);
            act.str(s_a);
            act.jump(xd);
            act.place(xe);
            act.str(s_b);
            act.place(xd);
            act.str(s_c);
            act.simple(Opcode::Concat);
            act.str(s_a);
            act.simple(Opcode::Concat);
            act.str(s_b);
            act.simple(Opcode::Concat);
            act.simple(Opcode::DropLocal);
            act.store_slot(o_slot);
            act.simple(Opcode::Unit);
            let act_code = b.code(act);
            b.action(&format!("act{i}"), &[("p", num_ty)], &[o_slot], act_code);
        }
        if uncompacted { b.finish_uncompacted().unwrap() } else { b.finish().unwrap() }
    };
    let mut p_double = build_plan(false);
    let r_double = p_double.share_all_code();
    p_double.compact_immutable_subruns();
    let mut p_single = build_plan(true);
    let r_single = p_single.share_all_code();
    p_single.compact_immutable_subruns();
    assert_eq!(r_single.functions_added, 3);
    assert_eq!(r_single.functions_added, r_double.functions_added);
    assert_eq!(p_single.encode(), p_double.encode());
    assert_eq!(p_single.structure(), p_double.structure());
    p_single.validate().unwrap();
    assert_eq!(p_single.share_all_code().functions_added, 0);
}

#[test]
fn share_all_code_handles_nested_forward_jumps_and_falls_back_on_divergent_local_depth_joins() {
    // 1. Nested forward jumps (short-circuit `&&` inside an outer `if`) before a repeated
    //    action RHS that binds and reads an inner local: `cfg_local_depths` tracks exact
    //    join depth across nested forward branches without hoisting the inner `LoadLocal`.
    let mut b = PlanBuilder::new(0, 0);
    let bool_ty = b.primitive(TypeKind::Bool);
    let str_ty = b.primitive(TypeKind::String);
    let s_pre = b.str("nested-jump-prefix-long-segment-");
    let s_mid = b.str("-nested-jump-middle-segment-");
    let s_end = b.str("-nested-jump-suffix");
    let c_true = b.constant(&exact_plan::Value::Bool(true));
    let c_false = b.constant(&exact_plan::Value::Bool(false));
    let c_empty = b.constant(&exact_plan::Value::str(""));
    let cond_a = b.slot("cond_a", bool_ty, c_true);
    let cond_b = b.slot("cond_b", bool_ty, c_false);
    for i in 0..4usize {
        let out = b.slot(&format!("out{i}"), str_ty, c_empty);
        let mut asm = Asm::new();
        let outer_end = asm.label();
        let sc_else = asm.label();
        let sc_end = asm.label();
        // Outer local 0
        asm.str(s_pre);
        asm.simple(Opcode::BindLocal);
        // Outer `if` containing short-circuit `cond_a && cond_b` (each arm drops local 1)
        asm.load_slot(cond_a);
        asm.jump_if_false(outer_end);
        asm.load_slot(cond_a);
        asm.simple(Opcode::BindLocal);
        asm.load_local(1);
        asm.jump_if_false(sc_else);
        asm.simple(Opcode::DropLocal);
        asm.load_slot(cond_b);
        asm.jump(sc_end);
        asm.place(sc_else);
        asm.load_local(1);
        asm.simple(Opcode::DropLocal);
        asm.place(sc_end);
        asm.simple(Opcode::Pop);
        asm.place(outer_end);
        // Repeated >48B RHS with inner local 1 (`LoadLocal(1)` must never hoist as a CallFn arg)
        asm.load_local(0);
        asm.str(s_mid);
        asm.simple(Opcode::Concat);
        asm.simple(Opcode::BindLocal);
        asm.load_local(1);
        asm.str(s_end);
        asm.simple(Opcode::Concat);
        asm.str(s_mid);
        asm.simple(Opcode::Concat);
        asm.str(s_end);
        asm.simple(Opcode::Concat);
        asm.load_local(1);
        asm.simple(Opcode::Concat);
        asm.str(s_mid);
        asm.simple(Opcode::Concat);
        asm.str(s_end);
        asm.simple(Opcode::Concat);
        asm.simple(Opcode::DropLocal);
        asm.store_slot(out);
        asm.simple(Opcode::DropLocal);
        let code = b.code(asm);
        b.action(&format!("a{i}"), &[], &[out], code);
    }
    let mut nested = b.finish().expect("nested forward jumps plan valid");
    nested.share_all_code();
    nested.validate().expect("shared nested forward jumps plan must validate");
    assert!(!nested.functions.is_empty(), "repeated RHS after nested jumps should share cleanly");

    // 2. Divergent branch local-depth join (unprovable local lifetime): `then` arm binds a local
    //    without dropping it while `else` arm does not, before a repeated >48B RHS.
    //    `cfg_local_depths` detects the mismatched join depth and safely skips extraction.
    let mut b2 = PlanBuilder::new(0, 0);
    let bool_ty = b2.primitive(TypeKind::Bool);
    let str_ty = b2.primitive(TypeKind::String);
    let s_pre = b2.str("divergent-prefix-long-segment-");
    let s_mid = b2.str("-divergent-middle-segment-");
    let s_end = b2.str("-divergent-suffix");
    let c2_false = b2.constant(&exact_plan::Value::Bool(false));
    let c2_empty = b2.constant(&exact_plan::Value::str(""));
    let cond = b2.slot("cond", bool_ty, c2_false);
    for i in 0..4usize {
        let out = b2.slot(&format!("out{i}"), str_ty, c2_empty);
        let mut asm = Asm::new();
        let skip = asm.label();
        asm.load_slot(cond);
        asm.jump_if_false(skip);
        asm.str(s_pre);
        asm.simple(Opcode::BindLocal);
        asm.place(skip);
        // Repeated >48B span after divergent join (depth 1 on then-path, depth 0 on else-path)
        asm.str(s_pre);
        asm.str(s_mid);
        asm.simple(Opcode::Concat);
        asm.str(s_end);
        asm.simple(Opcode::Concat);
        asm.str(s_mid);
        asm.simple(Opcode::Concat);
        asm.str(s_end);
        asm.simple(Opcode::Concat);
        asm.store_slot(out);
        let code = b2.code(asm);
        b2.action(&format!("d{i}"), &[], &[out], code);
    }
    // Build raw plan bypassing validate (since divergent local depths are intentionally malformed)
    // and assert `share_all_code()` falls back safely without panicking or extracting a function.
    let mut div = b2.plan().clone();
    let rep = div.share_all_code();
    assert_eq!(rep.functions_added, 0, "divergent local-depth join must safely skip sharing: {rep:?}");
    assert!(div.functions.is_empty());
}

fn collect_deps(plan: &Plan, code: exact_plan::Code) -> std::collections::BTreeSet<(u8, u32)> {
    let mut deps = std::collections::BTreeSet::new();
    let mut stack = vec![code];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(c) = stack.pop() {
        if !seen.insert((c.offset, c.len)) {
            continue;
        }
        let bytes = plan.code_at(c);
        for ins in exact_plan::bytecode::instructions(&bytes).flatten() {
            match ins.op {
                Opcode::LoadSlot | Opcode::LoadDerive | Opcode::LoadResource => {
                    deps.insert((ins.op as u8, ins.args[0] as u32));
                }
                Opcode::CallFn => {
                    if let Some(f) = plan.functions.get(ins.args[0] as usize) {
                        stack.push(f.body);
                    }
                }
                _ => {}
            }
        }
    }
    deps
}

#[test]
fn share_all_code_refuses_hoisting_lazy_untaken_derive_and_late_or_arm_owned_slots() {
    let mut b = PlanBuilder::new(0, 0);
    let num_ty = b.primitive(TypeKind::Number);
    let str_ty = b.primitive(TypeKind::String);
    let unit = b.constant(&exact_plan::Value::Unit);
    let (_, arms) = b.region(exact_plan::RegionKind::When, None, None, 0, unit, unit, 2);
    let arm0 = arms[0];
    let s_ok = b.str("safe-long-branch-payload-alpha");
    let s_pad = b.str("-padding-for-min-savings-budget");

    // 1. Lazy untaken LoadDerive after branch must NOT be hoisted.
    for i in 0..4usize {
        let flag_init = b.constant(&exact_plan::Value::Number(0.0));
        let flag = b.slot(&format!("flag_{i}"), num_ty, flag_init);
        let lazy_code = b.constant(&exact_plan::Value::str(&format!("lazy_{i}")));
        let lazy_d = b.derive(&format!("lazy_{i}"), str_ty, lazy_code);
        let mut asm = Asm::new();
        let e = asm.label();
        let d = asm.label();
        asm.load_slot(flag);
        asm.number(0.0);
        asm.simple(Opcode::Eq);
        asm.jump_if_false(e);
        asm.str(s_ok);
        asm.str(s_pad);
        asm.simple(Opcode::Concat);
        asm.jump(d);
        asm.place(e);
        asm.load_derive(lazy_d);
        asm.str(s_pad);
        asm.simple(Opcode::Concat);
        asm.place(d);
        let body = b.code(asm);
        b.derive(&format!("guarded_derive_{i}"), str_ty, body);
    }

    // 2. Late slot and arm-owned slot after branch must NOT be hoisted.
    for i in 0..4usize {
        let flag_init = b.constant(&exact_plan::Value::Number(0.0));
        let flag = b.slot(&format!("lflag_{i}"), num_ty, flag_init);
        let late_init = b.constant(&exact_plan::Value::str(&format!("late_{i}")));
        let late_slot = b.slot(&format!("late_{i}"), str_ty, late_init);
        b.set_slot_late(late_slot);
        let arm_init = b.constant(&exact_plan::Value::str(&format!("arm_{i}")));
        let arm_slot = b.slot(&format!("arm_{i}"), str_ty, arm_init);
        b.set_slot_owner(arm_slot, arm0);
        for (tag, bad_slot) in [("late", late_slot), ("arm", arm_slot)] {
            let mut asm = Asm::new();
            let e = asm.label();
            let d = asm.label();
            asm.load_slot(flag);
            asm.number(0.0);
            asm.simple(Opcode::Eq);
            asm.jump_if_false(e);
            asm.str(s_ok);
            asm.str(s_pad);
            asm.simple(Opcode::Concat);
            asm.jump(d);
            asm.place(e);
            asm.load_slot(bad_slot);
            asm.str(s_pad);
            asm.simple(Opcode::Concat);
            asm.place(d);
            let body = b.code(asm);
            b.derive(&format!("guarded_{tag}_{i}"), str_ty, body);
        }
    }

    let mut plan = b.finish().unwrap();
    let report = plan.share_all_code();
    assert_eq!(
        report.functions_added,
        0,
        "lazy untaken derive and late/arm-owned slots must never be hoisted across a branch: {report:?}"
    );
    plan.validate().unwrap();
}

#[test]
fn share_all_code_shares_post_branch_rereads_and_short_circuit_droplocal_preserving_deps() {
    let mut b = PlanBuilder::new(0, 0);
    let num_ty = b.primitive(TypeKind::Number);
    let str_ty = b.primitive(TypeKind::String);
    let bool_ty = b.primitive(TypeKind::Bool);
    let s_eq = b.str("target-token-value");
    let s_suffix = b.str("-computed-long-suffix-payload-alpha");

    let mut tracked_derives = Vec::new();
    // 1. Post-branch re-read of a pre-branch LoadDerive (safe: already evaluated before branch).
    for i in 0..5usize {
        let src_code = b.constant(&exact_plan::Value::str(&format!("src_{i}")));
        let src_d = b.derive(&format!("src_{i}"), str_ty, src_code);
        let mut asm = Asm::new();
        let e = asm.label();
        let d = asm.label();
        asm.load_derive(src_d);
        asm.str(s_eq);
        asm.simple(Opcode::Eq);
        asm.jump_if_false(e);
        asm.load_derive(src_d);
        asm.str(s_suffix);
        asm.simple(Opcode::Concat);
        asm.jump(d);
        asm.place(e);
        asm.str(s_eq);
        asm.str(s_suffix);
        asm.simple(Opcode::Concat);
        asm.place(d);
        let body = b.code(asm);
        tracked_derives.push(b.derive(&format!("reread_{i}"), str_ty, body));
    }

    // 2. Short-circuit `&&` RHS with leading `DropLocal` + non-late root `LoadSlot`.
    let shared_root_init = b.constant(&exact_plan::Value::Number(7.0));
    let shared_root = b.slot("shared_root", num_ty, shared_root_init);
    for i in 0..5usize {
        let cond_init = b.constant(&exact_plan::Value::Bool(true));
        let cond = b.slot(&format!("cond_{i}"), bool_ty, cond_init);
        let mut asm = Asm::new();
        let else_lbl = asm.label();
        let end_lbl = asm.label();
        asm.load_slot(cond);
        asm.simple(Opcode::BindLocal);
        asm.load_local(0);
        asm.jump_if_false(else_lbl);
        asm.simple(Opcode::DropLocal);
        // Closed RHS span (> 48 bytes) using shared_root + cond.
        asm.load_slot(shared_root);
        asm.number(1.0);
        asm.simple(Opcode::Add);
        asm.number(2.0);
        asm.simple(Opcode::Add);
        asm.number(3.0);
        asm.simple(Opcode::Add);
        asm.number(4.0);
        asm.simple(Opcode::Add);
        asm.number(17.0);
        asm.simple(Opcode::Eq);
        asm.jump(end_lbl);
        asm.place(else_lbl);
        asm.load_local(0);
        asm.simple(Opcode::DropLocal);
        asm.place(end_lbl);
        let body = b.code(asm);
        tracked_derives.push(b.derive(&format!("sc_{i}"), bool_ty, body));
    }

    let before = b.finish().unwrap();
    let deps_before: Vec<_> = tracked_derives
        .iter()
        .map(|&id| collect_deps(&before, before.derives[id.0 as usize].body))
        .collect();

    let mut after = before.clone();
    let rep = after.share_all_code();
    assert!(rep.functions_added >= 2, "expected both reread and short-circuit families shared: {rep:?}");
    assert!(after.code.len() < before.code.len());
    after.validate().unwrap();
    let redecoded = Plan::decode(&after.encode()).unwrap();
    redecoded.validate().unwrap();

    // Dependency sets for every derive must be 100% identical before vs after sharing.
    for (idx, &id) in tracked_derives.iter().enumerate() {
        let deps_after = collect_deps(&redecoded, redecoded.derives[id.0 as usize].body);
        assert_eq!(deps_after, deps_before[idx], "dependency set changed for derive {idx}");
    }
}

#[test]
fn share_all_code_shares_action_map_filter_pure_spans_and_refuses_post_branch_late_or_arm_slots() {
    let mut b = PlanBuilder::new(0, 0);
    let num_ty = b.primitive(TypeKind::Number);
    let list_ty = b.list(num_ty);

    // 1. Positive: 4 actions with identical pure Filter+BindLocal+DropLocal RHS before StoreSlot.
    let mut tracked_actions = Vec::new();
    for i in 0..4usize {
        let src_init = b.constant(&exact_plan::Value::List(vec![exact_plan::Value::Number(1.0)].into()));
        let src = b.slot(&format!("items_{i}"), list_ty, src_init);
        let dst_init = b.constant(&exact_plan::Value::List(Vec::new().into()));
        let dst = b.slot(&format!("out_{i}"), list_ty, dst_init);
        let mut asm = Asm::new();
        let cb_end = asm.label();
        asm.load_slot(src);
        asm.simple(Opcode::BindLocal);
        asm.load_local(0);
        asm.each_item(Opcode::Filter, cb_end);
        asm.load_local(1);
        asm.number(0.0);
        asm.simple(Opcode::Gt);
        asm.load_local(1);
        asm.number(100.0);
        asm.simple(Opcode::Lt);
        asm.simple(Opcode::Eq);
        asm.load_local(1);
        asm.number(50.0);
        asm.simple(Opcode::Ne);
        asm.simple(Opcode::Eq);
        asm.place(cb_end);
        asm.simple(Opcode::DropLocal);
        asm.store_slot(dst);
        asm.simple(Opcode::Return);
        let body = b.code(asm);
        tracked_actions.push(b.action(&format!("filter_act_{i}"), &[], &[dst], body));
    }

    let before = b.finish().unwrap();
    let deps_before: Vec<_> = tracked_actions
        .iter()
        .map(|&id| collect_deps(&before, before.actions[id.0 as usize].body))
        .collect();
    let mut after = before.clone();
    let rep = after.share_all_code();
    assert!(rep.functions_added >= 1, "expected Filter action pure span to share: {rep:?}");
    assert!(after.code.len() < before.code.len());
    after.validate().unwrap();
    let redecoded = Plan::decode(&after.encode()).unwrap();
    redecoded.validate().unwrap();
    for (idx, &id) in tracked_actions.iter().enumerate() {
        assert_eq!(
            collect_deps(&redecoded, redecoded.actions[id.0 as usize].body),
            deps_before[idx],
            "action[{idx}] dep set changed"
        );
    }

    // 2. Negative: action pure RHS reading a late or arm-owned slot AFTER a branch must NOT hoist.
    let mut b2 = PlanBuilder::new(0, 0);
    let num2 = b2.primitive(TypeKind::Number);
    let str2 = b2.primitive(TypeKind::String);
    let unit2 = b2.constant(&exact_plan::Value::Unit);
    let (_, arms2) = b2.region(exact_plan::RegionKind::When, None, None, 0, unit2, unit2, 2);
    let s_ok = b2.str("safe-action-branch-payload-alpha");
    let s_pad = b2.str("-padding-for-min-savings-budget");
    for i in 0..4usize {
        let c0 = b2.constant(&exact_plan::Value::Number(0.0));
        let flag = b2.slot(&format!("f_{i}"), num2, c0);
        let c_empty = b2.constant(&exact_plan::Value::str(""));
        let dst = b2.slot(&format!("d_{i}"), str2, c_empty);
        let c_x = b2.constant(&exact_plan::Value::str("x"));
        let late_s = b2.slot(&format!("late_{i}"), str2, c_x);
        b2.set_slot_late(late_s);
        let c_y = b2.constant(&exact_plan::Value::str("y"));
        let arm_s = b2.slot(&format!("arm_{i}"), str2, c_y);
        b2.set_slot_owner(arm_s, arms2[0]);
        for (tag, bad) in [("late", late_s), ("arm", arm_s)] {
            let mut asm = Asm::new();
            let e = asm.label();
            let d = asm.label();
            asm.load_slot(flag);
            asm.number(0.0);
            asm.simple(Opcode::Eq);
            asm.jump_if_false(e);
            asm.str(s_ok);
            asm.str(s_pad);
            asm.simple(Opcode::Concat);
            asm.jump(d);
            asm.place(e);
            asm.load_slot(bad);
            asm.str(s_pad);
            asm.simple(Opcode::Concat);
            asm.place(d);
            asm.store_slot(dst);
            asm.simple(Opcode::Return);
            let body = b2.code(asm);
            b2.action(&format!("bad_{tag}_{i}"), &[], &[dst], body);
        }
    }
    let mut p2 = b2.finish().unwrap();
    let rep2 = p2.share_all_code();
    assert_eq!(
        rep2.functions_added,
        0,
        "post-branch late/arm-owned slot in action span must never be hoisted: {rep2:?}"
    );
    p2.validate().unwrap();
}
