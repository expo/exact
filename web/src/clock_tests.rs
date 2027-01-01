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

fn wire_tasks(tasks: &str) -> String {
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
    wire(&plan, runtime.into(), true, false, false).unwrap()
}

fn timing(tasks: &str) -> String {
    let wired = wire_tasks(tasks);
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
fn shared_timer_callbacks_keep_independent_deadlines_and_modes() {
    let mut tasks = String::new();
    for i in 0..7 {
        let task = ["every(100, fire)", "after(200, fire)", "every(frame, fire)"][i % 3];
        tasks.push_str(&format!("  task t{i} when armed:\n    {task}\n"));
    }
    let small = wire_tasks(&tasks);
    assert!(small.contains("const $tf0=") && !small.contains("$tr"));
    tasks.push_str(
        "  task last when armed:\n    after(300, clear)\n  action clear:\n    ticks = 0\n",
    );
    let wired = wire_tasks(&tasks);
    let (prefix, _) = wired.split_once("];").unwrap();
    assert!(prefix.contains("const $tr="));
    crate::tests::run_js(&format!(
        r#"
        {}
        let s1=0;
        function write(slot,value) {{
            if (slot!==1) throw Error("unexpected slot");
            s1=value;
        }}
        {prefix}];
        if (T.length!==8 || new Set(T).size!==8) throw Error("expected eight rows");
        for (const [i,row] of T.entries()) {{
            const frame=i%3===2, repeat=i%3===0;
            if (row.d!==(i===7?300:[100,200,Infinity][i%3])) throw Error("delay "+i);
            if (!!row.repeat!==repeat || !!row.frame!==frame || (frame && row.epoch!==0))
                throw Error("mode "+i);
            if (row.k!==null || row.at!==Infinity) throw Error("armed "+i);
            if ((row.f===T[0].f)!==(i!==7)) throw Error("callback "+i);
            row.f();
            if (s1!==(i===7?0:i+1)) throw Error("action "+i);
        }}
        "#,
        include_str!("finite.js")
    ));
}
