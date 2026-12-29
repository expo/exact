use super::*;
#[test]
fn seeded_interval_hook_refuses_missing_and_duplicate_firing() {
    let source = include_str!("clock.js");
    let anchor = "t.at=Infinity;turn(t.f);";
    assert!(interval(source).is_ok());
    for replacement in [String::new(), anchor.repeat(2)] {
        assert!(interval(&source.replace(anchor, &replacement)).is_err());
    }
}
#[test]
fn seeded_clock_hooks_refuse_missing_and_duplicate_anchors() {
    let plan = contract::compile_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .find(|p| p.join("apps/web-fixture/clock/app.contract").is_file())
            .expect("the repository's clock fixture")
            .join("apps/web-fixture/clock/app.contract")
            .as_path(),
    )
    .unwrap();
    let plan = crate::plan::Plan::new(&plan);
    let runtime = include_str!("mutation.js");
    assert!(wire(&plan, runtime.into(), true, false, false).is_ok());
    for &anchor in if plan.facts.cold_region.is_some() {
        &HOOKS[1..]
    } else {
        &HOOKS[..]
    } {
        for changed in [
            runtime.replace(anchor, ""),
            runtime.replace(anchor, &anchor.repeat(2)),
        ] {
            let error = wire(&plan, changed, true, false, false).unwrap_err();
            assert!(error.contains(anchor), "{error}");
            assert!(error.contains("exactly one"), "{error}");
        }
    }
}

#[test]
fn constant_false_and_literal_eq_timer_gates_fold_inside_turn_preserving_live_timers() {
    let source = concat!(
        "component App:\n",
        "  state armed = false\n",
        "  state other = \"hello-world\"\n",
        "  state ticks = 0\n",
        "  action fire:\n",
        "    ticks = ticks + 1\n",
        "  task dead_gate when (false && (armed && other != \"\")):\n",
        "    every(100, fire)\n",
        "  task live_gate when ((\"web\" == \"web\") && armed):\n",
        "    every(100, fire)\n",
        "  view:\n",
        "    text `${ticks}`\n",
    );
    let compiled = contract::compile(source).unwrap();
    let plan = crate::plan::Plan::new(&compiled);
    let wired = wire(&plan, include_str!("mutation.js").into(), true, false, false).unwrap();
    let timing = wired.split_once("const timing=").unwrap().1.split_once(";").unwrap().0;
    eprintln!("TURN_TIMING_FOLDED timing={timing} bytes={}", timing.len());
    assert!(!timing.contains("false?"), "dead false-guarded branch must fold inside turn(): {timing}");
    assert!(!timing.contains("hello-world"), "dead RHS under false&& must not emit into turn(): {timing}");
    assert!(!timing.contains("equal(\"web\",\"web\")"), "literal string equality must fold inside turn(): {timing}");
    assert!(timing.contains("null"), "dead timer slot must stay index-aligned as null: {timing}");
    assert!(timing.contains("s0"), "live reactive timer gate must remain intact: {timing}");
}

#[test]
fn signed_zero_and_nonfinite_equality_preserve_js_semantics_and_traps() {
    // `-0 == 0` matches JS `===` / `equal` (`true`); `0 / 0` stays runtime-checked (non-finite trap preserved).
    let source = concat!(
        "component App:\n",
        "  state armed = false\n",
        "  state ticks = 0\n",
        "  action fire:\n",
        "    ticks = ticks + 1\n",
        "  task z_gate when ((-0 == 0) && armed):\n",
        "    every(100, fire)\n",
        "  task nan_gate when (((0 / 0) == (0 / 0)) && armed):\n",
        "    every(100, fire)\n",
        "  task lhs_trap_gate when ((armed && (1 / ticks > 0)) && false):\n",
        "    every(100, fire)\n",
        "  view:\n",
        "    text `${ticks}`\n",
    );
    let compiled = contract::compile(source).unwrap();
    let plan = crate::plan::Plan::new(&compiled);
    let wired = wire(&plan, include_str!("mutation.js").into(), true, false, false).unwrap();
    let timing = wired.split_once("const timing=").unwrap().1.split_once(";").unwrap().0;
    assert!(timing.contains("-0") || timing.contains("===0") || timing.contains("equal("), "numeric equality stays untouched by string-only timer folder: {timing}");
    assert!(timing.contains("(0/0)"), "non-finite 0/0 equality must not be folded away: {timing}");
    assert!(timing.contains("(1/s1)"), "trapping LHS before &&false must never be dropped: {timing}");
}

#[test]
fn fold_timer_gate_preserves_ternary_inside_logical_and_precedence() {
    // Regression for v4b mobile product-detail bugs: `((a ? b : a) && c && d)` had its parens
    // stripped around `a ? b : a` when folding `lhs` of `&&`, turning it into `a ? b : (a && c && d)`
    // which evaluated to `true` whenever `a && b` held even when `c` or `d` was `false`.
    let raw = r#"((((d3('')?(equal(d71(''),"product")):d3(''))&&d104(''))&&(equal(q,"bids"))))?(d0('')[0]):null"#;
    let folded = fold_timer_gate(raw.to_owned());
    let probe = format!(
        r#"
        const equal = (a, b) => a === b;
        const d3 = () => true;
        const d71 = () => "product";
        const d104 = () => true;
        const d0 = () => ["visit-1"];
        for (const [q, expected] of [["", null], ["bids", "visit-1"]]) {{
            const got = ({folded});
            if (got !== expected) throw new Error("q=" + q + " expected=" + expected + " got=" + got + " expr=" + {expr:?});
        }}
        "#,
        expr = folded,
    );
    crate::tests::run_js(&probe);

    // Also verify `||` with a ternary LHS keeps precedence intact when `a=true, b=false, c=true`.
    let raw_or = r#"((a?b:false)||c)?1:null"#;
    let folded_or = fold_timer_gate(raw_or.to_owned());
    let probe_or = format!(
        r#"
        const a = true, b = false, c = true;
        const got = ({folded_or});
        if (got !== 1) throw new Error("or precedence broken: got=" + got + " expr=" + {expr:?});
        "#,
        expr = folded_or,
    );
    crate::tests::run_js(&probe_or);
}
