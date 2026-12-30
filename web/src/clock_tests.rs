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

fn timing(tasks: &str) -> String {
    let source = format!(
        r#"component App:
  state armed = false
  state other = false
  state ticks = 0
  action fire:
    ticks = ticks + 1
{tasks}
  view:
    text `${{ticks}}`
"#
    );
    let compiled = contract::compile(&source).unwrap();
    let plan = Plan::new(&compiled);
    let runtime = include_str!("mutation.js");
    let wired = wire(&plan, runtime.into(), true, false, false).unwrap();
    let (_, turn) = wired.split_once("const timing=").unwrap();
    turn.split_once(';').unwrap().0.to_owned()
}

#[test]
fn constant_gates_keep_timer_positions_and_live_keys() {
    let keys = timing(
        r#"  task dead when false && other key=(1 / ticks):
    every(100, fire)
  task always when true || other && armed key=ticks:
    every(100, fire)
  task live when ("web" == "web") && (false || armed):
    every(100, fire)
  task nested when !(false && other) && (!false ? armed : other):
    every(100, fire)
  task off when !true || "web" == "else":
    every(100, fire)"#,
    );
    assert_eq!(keys, "[null,s2,(s0)||null,(s0)||null,null]");
}

#[test]
fn timer_gates_preserve_grouping_and_evaluate_the_left_operand() {
    let keys = timing(
        r#"  task choose when (armed ? other : armed) && ticks > 0 key=ticks:
    every(100, fire)
  task either when (armed ? other : false) || ticks > 0:
    every(100, fire)
  task mixed when false && other || armed:
    every(100, fire)
  task left_and when (armed && 1 / ticks > 0) && false:
    every(100, fire)
  task left_or when (other && 1 / ticks > 0) || true:
    every(100, fire)
  task zero when -0 == 0 && armed:
    every(100, fire)
  task nonfinite when (0 / 0) == (0 / 0) && armed:
    every(100, fire)"#,
    );
    assert!(keys.contains("0/0"), "{keys}");
    crate::tests::run_js(&format!(
        r#"
        const keys = (s0,s1,s2) => {keys};
        for (const a of [true, false]) for (const b of [true, false]) {{
            for (const n of [0, 1]) {{
                const got = keys(a, b, n);
                const want = [a && b && n ? n : null, (a && b || n > 0) || null,
                              a || null, null, true, a || null, null];
                if (got.length !== want.length || want.some((v, i) => v !== got[i]))
                    throw Error(JSON.stringify({{a, b, n, got, want}}));
            }}
            // Exactly one of the first two gates compares ticks. Each live division reads it again.
            let reads = 0;
            keys(a, b, {{valueOf() {{ reads++; return 1; }}}});
            if (reads !== 1 + a + b) throw Error(JSON.stringify({{a, b, reads}}));
        }}
    "#
    ));
}

#[test]
fn wire_hoists_shared_timer_callbacks_and_compacts_eight_or_more_rows() {
    let mut tasks = String::new();
    for i in 0..8 {
        let kind = match i % 3 {
            0 => "every(100, fire)",
            1 => "after(200, fire)",
            _ => "every(100, fire)",
        };
        tasks.push_str(&format!("  task t{i} when armed:\n    {kind}\n"));
    }
    let source = format!(
        r#"component App:
  state armed = false
  state ticks = 0
  action fire:
    ticks = ticks + 1
{tasks}
  view:
    text `${{ticks}}`
"#
    );
    let compiled = contract::compile(&source).unwrap();
    let plan = Plan::new(&compiled);
    let runtime = include_str!("mutation.js");
    let wired = wire(&plan, runtime.into(), true, false, false).unwrap();
    assert!(wired.contains("const $tf0="), "{wired}");
    assert!(wired.contains("const $tr="), "{wired}");
    assert!(wired.contains("$tr(100,$tf0,1)"), "{wired}");
    assert!(wired.contains("$tr(200,$tf0)"), "{wired}");

    // Verify $tr produces the exact expected row shapes at runtime.
    let (prefix, _) = wired.split_once("];").unwrap();
    crate::tests::run_js(&format!(
        r#"
        let s1 = 0;
        {prefix}];
        if (T.length !== 8) throw Error("length " + T.length);
        for (let i = 0; i < 8; i++) {{
            const row = T[i];
            const wantRepeat = i % 3 !== 1;
            if (row.d !== (wantRepeat ? 100 : 200)) throw Error("delay " + i);
            if (Boolean(row.repeat) !== wantRepeat) throw Error("repeat " + i);
            if (row.k !== null || row.at !== Infinity || typeof row.f !== "function")
                throw Error("shape " + i);
            if (row.f !== T[0].f) throw Error("expected shared callback");
        }}
        "#
    ));
}
