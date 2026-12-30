use super::*;
use Op::*;
use Value::Number as N;

fn send() -> impl FnMut(f64, &str, &[Value]) -> Vec<Op> {
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    b.sound("a", 48000, 48000, 1, "");
    let mut voices = Voices::default();
    move |now, name, args| {
        let mut out = vec![];
        voices.apply(b.plan(), now, None, name, args, &mut out);
        out
    }
}

/// A host that plays sounds.
fn sounding(plan: &Plan) -> crate::failure_tests::Host {
    let host = crate::failure_tests::test_host(DEFAULT_VIEWPORT);
    let links = Links {
        native: Some(&exact_core_plan::native_tables::NativeTables::COMMAND_OBSERVER),
        ..exact_core_link::dynamic(host.column)
    };
    crate::failure_tests::Host {
        engine: CoreEngine::selected(plan, 7, host, links).unwrap(),
        scene: Default::default(),
        last: None,
    }
}

const METRONOME: &str = r#"sound "assets/high.wav"
sound "assets/low.wav"
type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
fn hit(beat: number, high: bool) -> Step = Step(beat=beat, src=high ? "assets/high.wav" : "assets/low.wav", gain=high ? 1 : 0.6, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="")
component App:
  state playing = false
  state rate = 120
  state accent = true
  derive tracks = [Track(beats=2, loops=0, offset=0, output="", steps=[hit(0, accent), hit(1, false)])]
  action toggle:
    playing = !playing
  action faster:
    rate = 150
  action unaccent:
    accent = false
  sequence click when playing:
    play(tracks, bpm=rate, from=-4, countIn=[hit(0, true), hit(1, true), hit(2, true), hit(3, true)])
  view:
    column:
      button "Start" press=toggle testId="toggle"
      button "Faster" press=faster testId="faster"
      button "Accent" press=unaccent testId="accent"
"#;

fn metronome(source: &str) -> Plan {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let silence = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0";
    for file in ["high", "low"] {
        std::fs::write(assets.join(format!("{file}.wav")), silence).unwrap();
    }
    let file = dir.path().join("app.contract");
    std::fs::write(&file, source).unwrap();
    contract::compile_path(&file).unwrap()
}

fn sequencing(plan: &Plan) -> Result<crate::failure_tests::Host, String> {
    let host = crate::failure_tests::test_host(DEFAULT_VIEWPORT);
    let links = Links {
        native: Some(&exact_core_plan::native_tables::NativeTables::SEQUENCE_OBSERVER),
        ..exact_core_link::dynamic(host.column)
    };
    Ok(crate::failure_tests::Host {
        engine: CoreEngine::selected(plan, 7, host, links)?,
        scene: Default::default(),
        last: None,
    })
}

#[test]
fn sequence_edits_preserve_the_beat_and_retract_only_future_hits() {
    use crate::failure_tests::Op as Input;
    let plan = metronome(METRONOME);
    let host = crate::failure_tests::test_host(DEFAULT_VIEWPORT);
    assert!(CoreEngine::new(&plan, 7, host).is_err());
    let mut h = sequencing(&plan).unwrap();
    let mut voices = Voices::default();
    let mut turn = |input| {
        h.apply(&input);
        h.apply(&Input::Present);
        h.engine.take_sounds(&mut voices)
    };
    assert!(turn(Input::Open("/")).is_empty());
    assert!(matches!(
        turn(Input::Press("toggle"))[..],
        [Play { at: 0., .. }, Play { at: 500., .. }]
    ));
    assert!(matches!(
        turn(Input::Clock(500.))[..],
        [Play { at: 1000., .. }]
    ));
    assert!(matches!(
        turn(Input::Clock(500.))[..],
        [Play { at: 1500., .. }]
    ));
    assert!(matches!(
        turn(Input::Clock(500.))[..],
        [Play {
            at: 2000.,
            id: 5,
            ..
        }]
    ));
    assert!(turn(Input::Clock(250.)).is_empty());
    assert!(matches!(
        turn(Input::Press("accent"))[..],
        [
            End { id: 5, at: 1750. },
            Play {
                at: 2000.,
                gain: 0.6,
                ..
            },
            Play { at: 2500., .. }
        ]
    ));
    assert!(turn(Input::Clock(375.)).is_empty());
    let ops = turn(Input::Press("faster"));
    assert!(
        matches!(
            ops[..],
            [
                End { id: 7, at: 2125. },
                Play { at: 2425., .. },
                Play { at: 2825., .. }
            ]
        ),
        "{ops:?}"
    );
    assert!(matches!(
        turn(Input::Press("toggle"))[..],
        [End { id: 8, .. }, End { id: 9, .. }]
    ));
    assert!(turn(Input::Clock(2000.)).is_empty());
    let play = "    play(tracks, bpm=rate";
    let head = "  sequence click when playing";
    let second = format!("  sequence other when playing:\n{play})\n  view:");
    for (from, to) in [
        ("bpm=rate", "bpm=rate, clock=\"external\""),
        ("bpm=rate", "bpm=rate, clockOut=\"synth\""),
        ("bpm=rate", "bpm=rate, ended=toggle"),
        (head, &format!("{head} key=rate")),
        ("  view:", &second),
    ] {
        let Err(reason) = sequencing(&metronome(&METRONOME.replace(from, to))) else {
            panic!("the scheduler accepted {to}")
        };
        assert!(reason.contains("sequence.unsupported"), "{to}: {reason}");
    }
}

#[test]
fn a_captured_host_wakes_when_a_sequence_needs_more_sounds() {
    use crate::failure_tests::Op as Input;
    let plan = metronome(METRONOME);
    for live in [false, true] {
        let mut h = sequencing(&plan).unwrap();
        let clock = std::rc::Rc::new(std::cell::Cell::new(0.));
        if live {
            let clock = clock.clone();
            h.engine.live_clock(Box::new(move || clock.get()));
        }
        let mut voices = Voices::default();
        h.apply(&Input::Open("/"));
        h.apply(&Input::Present);
        assert!(h.engine.take_sounds(&mut voices).is_empty());
        assert!(h.engine.armed_deadline().is_none());
        h.apply(&Input::Press("toggle"));
        h.apply(&Input::Present);
        assert_eq!(h.engine.take_sounds(&mut voices).len(), 2);
        // The second wake is late, as a timer's can be.
        for (due, now, starts) in [
            (500., 500., vec![1000.]),
            (1000., 1030., vec![1500., 2000.]),
            (1530., 1530., vec![2500.]),
        ] {
            let arm = h.engine.armed_deadline().unwrap();
            assert_eq!(arm.time.at_ms, due, "live {live}");
            clock.set(now);
            let turns = h.engine.recorded();
            assert_eq!(h.engine.post_deadline(arm, now), Verdict::Queued);
            h.engine.run();
            assert_eq!(h.engine.now_ms(), now, "live {live}");
            assert_eq!(h.engine.recorded(), turns + 1);
            let ops = h.engine.take_sounds(&mut voices);
            let ats: Vec<_> = ops
                .iter()
                .map(|op| match op {
                    Play { at, .. } => *at,
                    other => panic!("{other:?}"),
                })
                .collect();
            assert_eq!(ats, starts, "live {live}, at {now}");
        }
        if live {
            // A drain that no wake caused fills from the live time, not the last turn's.
            clock.set(2040.);
            let ops = h.engine.take_sounds(&mut voices);
            assert!(matches!(ops[..], [Play { at: 3000., .. }]), "{ops:?}");
        }
        h.apply(&Input::Press("toggle"));
        h.engine.take_sounds(&mut voices);
        assert!(h.engine.armed_deadline().is_none());
    }
}

#[test]
fn an_ios_host_admits_a_sequence_only_with_the_scheduler() {
    use exact_core_plan::{native_tables::NativeTables, AdmissionHost};
    let plan = metronome(METRONOME);
    let column = crate::failure_tests::test_host(DEFAULT_VIEWPORT).column;
    let refused = |native| {
        let links = Links {
            native: Some(native),
            ..exact_core_link::dynamic(column)
        };
        let missing = links
            .admit_on(AdmissionHost::UIKit, &plan, |_, _| {})
            .unwrap()
            .missing;
        missing.keys().any(|key| key.contains("sequence"))
    };
    assert!(!refused(&NativeTables::SEQUENCE_OBSERVER));
    assert!(refused(&NativeTables::COMMAND_OBSERVER));
}

#[test]
fn only_committed_sounds_leave_the_engine_once_in_order() {
    use crate::failure_tests::Op as Input;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../semantics/corpus/actions/play-sound.contract");
    let plan = contract::compile_path(&path).unwrap();
    let mut h = sounding(&plan);
    let mut voices = Voices::default();
    for input in [Input::Open("/"), Input::Present, Input::Press("broken")] {
        h.apply(&input);
    }
    assert!(h.engine.take_sounds(&mut voices).is_empty());
    h.apply(&Input::Press("tick"));
    h.apply(&Input::Press("stop"));
    let ops = h.engine.take_sounds(&mut voices);
    assert!(
        matches!(
            ops[..],
            [
                Play { id: 1, .. },
                Play {
                    id: 2,
                    at: 100.,
                    gain: 0.5,
                    ..
                },
                Play {
                    id: 3,
                    rate: 2.,
                    pan: -0.5,
                    ..
                },
                End { id: 2, .. },
                End { id: 1, .. },
                End { id: 3, .. }
            ]
        ),
        "{ops:?}"
    );
    assert!(h.engine.take_sounds(&mut voices).is_empty());
}

#[test]
fn a_loop_ends_with_the_page_that_started_it() {
    use crate::failure_tests::Op as Input;
    const APP: &str = r#"sound "assets/tick.wav"
routes nav:
  home "/":
    song "/song"
    more "/more" modal
    asked "/asked"
component App:
  action loop:
    playSound("assets/tick.wav", loop=true)
  action once:
    playSound("assets/tick.wav", session="ambient")
  action open(path: string):
    nav = push(nav, path)
  action leave:
    nav = back(nav)
  view:
    main navigationBack="leave":
      button "Loop" press=loop testId="loop"
      button "Once" press=once testId="once"
      button "Song" press=open("/song") testId="song"
      button "More" press=open("/more") testId="more"
      button "Asked" press=open("/asked") testId="asked"
      button "Back" press=leave testId="back"
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` navigationPresentation=(e.name == "asked" ? "modal" : ""):
          text e.name
"#;
    let dir = tempfile::tempdir().unwrap();
    let tick = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../semantics/corpus/actions/assets/tick.wav");
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::copy(tick, dir.path().join("assets/tick.wav")).unwrap();
    std::fs::write(dir.path().join("app.contract"), APP).unwrap();
    let plan = contract::compile_path(&dir.path().join("app.contract")).unwrap();
    let mut h = sounding(&plan);
    h.apply(&Input::Open("/"));
    h.apply(&Input::Present);
    let mut voices = Voices::default();
    let mut run = |inputs: &[&'static str]| {
        let mut ops = vec![];
        for &input in inputs {
            h.apply(&Input::Press(input));
            h.apply(&Input::Present);
            ops.extend(
                h.engine
                    .take_sounds(&mut voices)
                    .into_iter()
                    .map(|op| match op {
                        Play {
                            id,
                            looped,
                            ambient,
                            ..
                        } => {
                            assert_eq!(ambient, !looped);
                            (id, Some(looped))
                        }
                        End { id, .. } => (id, None),
                        op => panic!("{op:?}"),
                    }),
            );
        }
        ops
    };
    // A short sound goes on when its page is left.
    assert_eq!(run(&["loop", "once"]), [(1, Some(true)), (2, Some(false))]);
    assert_eq!(run(&["song"]), [(1, None)]);
    // The page beneath a modal is still there. What the modal started ends with it.
    assert_eq!(
        run(&["loop", "more", "loop"]),
        [(3, Some(true)), (4, Some(true))]
    );
    assert_eq!(run(&["back"]), [(4, None)]);
    // A modal can push a page of its own, and stays where it is.
    assert_eq!(run(&["more", "song"]), []);
    assert_eq!(run(&["back", "back"]), []);
    assert_eq!(run(&["back"]), [(3, None)]);
    // So it is beneath a page that asks to be a modal where its route does not say so.
    assert_eq!(run(&["loop", "asked"]), [(5, Some(true))]);
    assert_eq!(run(&["song", "back", "back"]), []);
    assert_eq!(run(&["song"]), [(5, None)]);
}

#[test]
fn reloading_the_plan_keeps_voices_until_session_end() {
    let mut voices = Voices::default();
    let mut ops = vec![];
    let mut old = exact_plan::builder::PlanBuilder::new(0, 0);
    old.sound("a", 48000, 48000, 1, "");
    for t in [0., 100.] {
        voices.apply(
            old.plan(),
            0.,
            None,
            "playSound",
            &[Value::str("a"), N(t)],
            &mut ops,
        );
    }
    let new = exact_plan::builder::PlanBuilder::new(0, 0);
    ops.clear();
    voices.apply(
        new.plan(),
        10.,
        None,
        "setSounds",
        &[Value::NONE, N(0.)],
        &mut ops,
    );
    assert!(matches!(
        ops[..],
        [
            Set {
                id: 1,
                ramp: 20.,
                ..
            },
            Set {
                id: 2,
                ramp: 0.,
                ..
            }
        ]
    ));
    assert_eq!(
        voices.end(20.),
        [End { id: 1, at: 20. }, End { id: 2, at: 20. }]
    );
    assert!(voices.end(20.).is_empty());
}

#[test]
fn clock_bounds_and_bad_values() {
    let mut run = send();
    let mut hit = [Value::str("a"), N(-1.), N(2.), Value::NONE, N(9.), N(-3.)];
    for i in [1, 2, 4, 5] {
        let good = core::mem::replace(&mut hit[i], N(f64::NAN));
        assert!(matches!(run(30., "playSound", &hit)[..], [Dropped(_)]));
        hit[i] = good;
    }
    assert_eq!(
        run(30., "playSound", &hit),
        [Play {
            id: 1,
            src: "a".into(),
            at: 30.,
            gain: 1.,
            rate: 4.,
            pan: -1.,
            looped: false,
            ambient: false,
        }]
    );
    assert!(matches!(
        run(30., "playSound", &[Value::str("missing")])[..],
        [Dropped(_)]
    ));
    assert!(matches!(
        run(
            30.,
            "setSounds",
            &[Value::NONE, N(-1.), N(0.), N(2.), Value::NONE]
        )[..],
        [Set {
            id: 1,
            gain: Some(0.),
            rate: Some(0.25),
            pan: Some(1.),
            ramp: 20.
        }]
    ));
}

#[test]
fn scheduled_group_cuts_and_live_changes() {
    let mut run = send();
    let group = Value::str("pad");
    let hit = |t| Value::record(vec![Value::str("a"), N(t), N(1.), group.clone()]);
    let ops = run(
        0.,
        "playSounds",
        &[Value::list(vec![hit(200.), hit(0.), hit(100.)])],
    );
    assert!(ops.contains(&End { id: 2, at: 100. }) && ops.contains(&End { id: 3, at: 200. }));
    run(10., "playSound", &[Value::str("a")]);
    let ops = run(
        110.,
        "setSounds",
        &[group.clone(), N(0.), Value::NONE, Value::NONE, N(40.)],
    );
    assert!(matches!(
        ops[..],
        [
            Set {
                id: 1,
                ramp: 0.,
                ..
            },
            Set {
                id: 3,
                ramp: 40.,
                ..
            }
        ]
    ));
    assert_eq!(
        run(110., "stopSounds", &[group]),
        [End { id: 1, at: 110. }, End { id: 3, at: 110. }]
    );
    assert_eq!(run(110., "stopSounds", &[]), [End { id: 4, at: 110. }]);
    assert!(run(111., "stopSounds", &[]).is_empty());
}

/// The web player answers to the same table (`web/tests/sounds-browser.test.mjs`).
#[test]
fn capacity_and_groups_match_the_shared_table() {
    fn value(json: &serde_json::Value) -> Value {
        match json {
            serde_json::Value::Null => Value::NONE,
            serde_json::Value::Bool(b) => Value::Bool(*b),
            serde_json::Value::String(s) if s == "NaN" => N(f64::NAN),
            serde_json::Value::String(s) => Value::str(s),
            serde_json::Value::Array(hits) => Value::list(
                hits.iter()
                    .map(|hit| Value::record(hit.as_array().unwrap().iter().map(value).collect()))
                    .collect(),
            ),
            n => N(n.as_f64().unwrap()),
        }
    }
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/sounds.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let mut run = send();
        let (mut plays, mut drops) = (std::collections::BTreeMap::new(), 0);
        for step in case["steps"].as_array().unwrap() {
            let command = step["command"].as_array().unwrap();
            let mut args: Vec<_> = command[1..].iter().map(value).collect();
            for _ in 0..step["times"].as_u64().unwrap_or(1) {
                let now = step["now"].as_f64().unwrap();
                for op in run(now, command[0].as_str().unwrap(), &args) {
                    match op {
                        Play { id, at, .. } => _ = plays.insert(id, (at, None)),
                        End { id, at } => plays.get_mut(&id).unwrap().1 = Some(at),
                        Dropped(_) => drops += 1,
                        Set { .. } => {}
                    }
                }
                if let (Some(every), Some(N(at))) = (step["every"].as_f64(), args.get_mut(1)) {
                    *at += every;
                }
            }
        }
        let name = &case["name"];
        assert_eq!(
            (plays.len() as u64, drops),
            (
                case["plays"].as_u64().unwrap(),
                case["drops"].as_u64().unwrap()
            ),
            "{name}"
        );
        if let Some(ends) = case["ends"].as_array() {
            let mut ended: Vec<_> = plays
                .values()
                .filter_map(|&(at, end)| Some([at, end?]))
                .collect();
            ended.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let ends: Vec<_> = ends
                .iter()
                .map(|e| [e[0].as_f64().unwrap(), e[1].as_f64().unwrap()])
                .collect();
            assert_eq!(ended, ends, "{name}");
        }
    }
}
