use super::fast::{eval, format_number_fast, FastProg, FastScratch};
use super::{eval_machine, Constants, Env, Scratch, Strings};
use exact_plan::{asm::Asm, builder::PlanBuilder, ArmsId, Opcode, Stdlib, Value};
use std::sync::Arc;

fn assert_same_value(actual: &Value, expected: &Value, label: &str) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) if a.is_nan() && b.is_nan() => {}
        (Value::Number(a), Value::Number(b)) => {
            assert_eq!(a.to_bits(), b.to_bits(), "{label}: {a:?} vs {b:?}");
        }
        _ => assert_eq!(actual, expected, "{label}"),
    }
}

fn run_both(
    build: impl FnOnce(&mut PlanBuilder) -> Asm,
    slots: &[Value],
    expect_fast_hit: bool,
    label: &str,
) {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let ty = b.primitive(exact_plan::TypeKind::Number);
    for (idx, v) in slots.iter().enumerate() {
        let init = b.constant(v);
        b.slot(&format!("s{idx}"), ty, init);
    }
    let body = build(&mut b);
    let code_ref = b.code(body);
    let plan = b.finish().unwrap();
    let constants = Arc::new(Constants::new(&plan));
    let strings = Strings::with_constants(&plan, constants);
    let code = plan.code(code_ref);
    let env = Env {
        plan: &plan,
        strings: &strings,
        router: None,
        lists: None,
        format: None,
        geometry: None,
        slots,
        derives: &[],
        resources: (&[]).into(),
        params: &[],
        frames: &[],
        now_ms: 0.0,
        pending_resources: (&[]).into(),
        current_resources: (&[]).into(),
        failed_resources: (&[]).into(),
        failed_why: (&[]).into(),
        pending_mutations: &[],
        failed_mutations: &[],
        store_dependent_derives: &[],
        store_dependent_resources: (&[]).into(),
    };
    let mut scratch = Scratch::default();
    let expected = eval_machine(code, &env, &[], &mut scratch);

    let mut fast_scratch = FastScratch::default();
    let fast_val = eval(code, &env, &mut fast_scratch);
    if expect_fast_hit {
        assert!(fast_val.is_some(), "{label}: expected fast::eval to hit");
    }
    if let Some(fast_val) = fast_val {
        let exp_val = expected
            .as_ref()
            .unwrap_or_else(|e| panic!("{label}: fast returned {fast_val:?} but vm trapped {e:?}"))
            .value
            .clone();
        assert_same_value(&fast_val, &exp_val, label);
    }

    let prog = FastProg::compile(code, &plan);
    if expect_fast_hit {
        assert!(
            prog.is_some(),
            "{label}: expected FastProg::compile to succeed"
        );
    }
    if let Some(prog) = prog {
        let mut prog_scratch = Scratch::default();
        let prog_val = prog.eval(&env, &mut prog_scratch);
        if expect_fast_hit {
            assert!(
                prog_val.is_some(),
                "{label}: expected FastProg::eval to hit"
            );
        }
        if let Some(prog_val) = prog_val {
            let exp_val = expected
                .as_ref()
                .unwrap_or_else(|e| {
                    panic!("{label}: FastProg returned {prog_val:?} but vm trapped {e:?}")
                })
                .value
                .clone();
            assert_same_value(&prog_val, &exp_val, label);
        }
    }
}

#[test]
fn format_number_fast_matches_stdlib_to_string_for_edge_values() {
    let plan = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1)
        .finish()
        .unwrap();
    let cases = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        42.0,
        -42.0,
        100000.0,
        -100000.0,
        12.5,
        -0.125,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        i32::MAX as f64,
        i32::MIN as f64,
        1e20,
        1e21,
        1e-7,
    ];
    for n in cases {
        let expected = crate::stdlib::call(
            Stdlib::ToString,
            &[Value::Number(n)],
            0.0,
            &plan,
            None,
            None,
            None,
        )
        .expect("ToString succeeds");
        assert_eq!(format_number_fast(n), expected, "n={n:?}");
    }
}

#[test]
fn fast_eval_and_fast_prog_match_general_vm_on_arithmetic_branches_and_strings() {
    run_both(
        |_| {
            let mut a = Asm::new();
            a.number(10.0)
                .number(3.5)
                .op(Opcode::Add, &[])
                .number(2.0)
                .op(Opcode::Mul, &[])
                .number(4.0)
                .op(Opcode::Sub, &[])
                .op(Opcode::Return, &[]);
            a
        },
        &[],
        true,
        "add_mul_sub",
    );

    run_both(
        |_| {
            let mut b = Asm::new();
            b.number(f64::NAN)
                .number(f64::NAN)
                .op(Opcode::Eq, &[])
                .op(Opcode::Return, &[]);
            b
        },
        &[],
        true,
        "nan_eq",
    );

    run_both(
        |pb| {
            let px = pb.str("px");
            let mut c = Asm::new();
            c.number(-0.0)
                .call(Stdlib::ToString)
                .str(px)
                .op(Opcode::Concat, &[])
                .op(Opcode::Return, &[]);
            c
        },
        &[],
        true,
        "neg_zero_to_string_concat",
    );

    run_both(
        |_| {
            let mut d = Asm::new();
            d.load_slot(exact_plan::SlotsId(0))
                .number(1.75)
                .op(Opcode::Add, &[])
                .call(Stdlib::Floor)
                .call(Stdlib::ToString)
                .op(Opcode::Return, &[]);
            d
        },
        &[Value::Number(41.5)],
        true,
        "slot_add_floor_tostring",
    );

    run_both(
        |_| {
            let mut e = Asm::new();
            e.load_slot(exact_plan::SlotsId(0))
                .load_slot(exact_plan::SlotsId(1))
                .call(Stdlib::Min)
                .op(Opcode::Return, &[]);
            e
        },
        &[Value::Number(0.0), Value::Number(-0.0)],
        true,
        "min_neg_zero",
    );

    run_both(
        |_| {
            let mut f = Asm::new();
            f.bool(true)
                .number(1.0)
                .op(Opcode::Add, &[])
                .op(Opcode::Return, &[]);
            f
        },
        &[],
        false,
        "type_mismatch_falls_back_to_trap",
    );
}

#[test]
fn owned_slot_bails_out_of_fast_path() {
    let mut b = PlanBuilder::new(exact_kernel::SCHEMA_DIGEST, 1);
    let ty = b.primitive(exact_plan::TypeKind::Number);
    let init = b.constant(&Value::Number(7.0));
    let slot = b.slot("owned", ty, init);
    let mut asm = Asm::new();
    asm.load_slot(slot).op(Opcode::Return, &[]);
    let code_ref = b.code(asm);
    let mut plan = b.finish().unwrap();
    // Mark the slot as region-owned.
    plan.slots[slot.0 as usize].owner = Some(ArmsId(0));
    let code = plan.code(code_ref);
    assert!(
        FastProg::compile(code, &plan).is_none(),
        "owned LoadSlot must not compile into FastProg"
    );
    let constants = Arc::new(Constants::new(&plan));
    let strings = Strings::with_constants(&plan, constants);
    let env = Env {
        plan: &plan,
        strings: &strings,
        router: None,
        lists: None,
        format: None,
        geometry: None,
        slots: &[Value::Unit],
        derives: &[],
        resources: (&[]).into(),
        params: &[],
        frames: &[],
        now_ms: 0.0,
        pending_resources: (&[]).into(),
        current_resources: (&[]).into(),
        failed_resources: (&[]).into(),
        failed_why: (&[]).into(),
        pending_mutations: &[],
        failed_mutations: &[],
        store_dependent_derives: &[],
        store_dependent_resources: (&[]).into(),
    };
    let mut fast_scratch = FastScratch::default();
    assert!(
        eval(code, &env, &mut fast_scratch).is_none(),
        "owned LoadSlot must fall back to general VM instead of reading global Unit"
    );
}
