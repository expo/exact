//! When a child's task runs, and where its use may stand.
use super::*;

#[test]
fn a_childs_task_keeps_its_schedule_literals() {
    let source = r#"component App:
  view:
    Clock(idle=5)
component Clock(idle: number):
  state n = 0
  action tick:
    n = n + 1
  task refresh mount:
    after(500, tick, wait=idle)
  view:
    text(n.toString())
"#;
    contract::compile(source).unwrap();
    for (schedule, id) in [
        ("after(500, tick, tolerance=idle)", "lower-timer-wait"),
        ("every(idle, tick)", "lower-timer-literal"),
        ("after(idle, tick)", "lower-timer-computed"),
    ] {
        let invalid = source.replace("after(500, tick, wait=idle)", schedule);
        let error = contract::compile(&invalid).expect_err(schedule);
        assert_eq!(error.id, id, "{error}");
    }
}

#[test]
fn a_childs_task_reads_the_gate_key_delay_and_live_props_of_its_use() {
    let mut r = boot(
        r#"component App:
  state amount = 3
  action tick:
    amount = 9
  view:
    Clock(step=amount)
component Clock(step: number):
  state delay = 100
  state n = 0
  action tick:
    n = n + step
  action restart:
    delay = delay + 100
  task refresh when n == 0 key=delay:
    after(delay, tick)
  view:
    text(n.toString(), testId="clock", press=restart, role="button")
"#,
    );
    r.advance_timed(50.0);
    press(&mut r, "clock").unwrap();
    r.act("tick", vec![]).unwrap();
    assert_eq!(r.timer_due_ms(), Some(250.0));
    r.advance_timed(250.0);
    assert_eq!(text(&r, "clock"), "9");
    press(&mut r, "clock").unwrap();
    assert_eq!(r.timer_due_ms(), None);
}

#[test]
fn a_childs_task_cannot_run_outside_its_owner() {
    for site in [
        "component App\n  view\n    for row in [1, 2] key=row\n      Clock()",
        "component App\n  view\n    match some(1)\n      case some(n)\n        Clock()\n      case none\n        text \"none\"",
        "component App\n  view\n    main navigationKey=\"tabs\"\n      column role=\"tabpanel\"\n        Clock()",
        "routes nav\n  home \"/\" Clock\ncomponent App\n  view\n    main\n      outlet",
    ] {
        let src = format!("{site}\ncomponent Clock\n  state n = 0\n  action tick\n    n = n + 1\n  task refresh mount\n    every(1000, tick)\n  view\n    text n.toString()\n");
        let err = contract::compile(&src).unwrap_err();
        assert_eq!(err.id, "syntax-child-request-place", "{site}: {err}");
    }
}
