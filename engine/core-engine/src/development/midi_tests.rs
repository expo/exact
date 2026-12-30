use super::super::*;
use super::{advance, press, starts, state, WAV};

/// Follows `clk`, or sends to `synth`. The track has `beats` beats and plays `src` at `beat`.
fn compile(beats: f64, beat: f64, src: &str) -> (tempfile::TempDir, Compiled) {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, bytes: &[u8]| {
        let file = dir.path().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    };
    write("assets/beat.wav", WAV);
    write(
        "strings/en.json",
        br#"{"purpose.midi":"Play with a clock"}"#,
    );
    write(
        "app.ts",
        br#"export const grants = "device.midi purpose.midi";"#,
    );
    let source = format!(
        r#"sound "assets/beat.wav"
type Step = {{
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}}
type Track = {{ beats: number, loops: number, offset: number, output: string, steps: Step[] }}
type Port = {{ id: string, state: string }}
type Ports = {{ state: string, inputs: Port[], outputs: Port[] }}
type Position = {{ state: string, reason: string, bpm: number, anchorAt: number, anchorBeat: number, clock: string }}
component App:
  state playing = false
  state from = 0
  state tempo = 125
  state level = 1
  state clock = "clk"
  state out = ""
  resource midi = exactMIDI() as shape Ports
  resource position = exactTransport() as shape Position
  state long = 0.25
  state more = false
  derive hit = Step(beat={beat}, src="{src}", gain=level, group="", note=36, velocity=100, channel=9, duration=long, haptic="")
  derive steps = more ? [Step(beat=0.75, src="", gain=1, group="", note=40, velocity=100, channel=9, duration=0.1, haptic=""), hit] : [hit]
  action toggle:
    playing = !playing
  action ask:
    requestMIDIAccess()
  action countIn:
    from = -1
  action slower:
    tempo = 60
  action softer:
    level = 0.5
  action hold:
    long = 1.5
  action add:
    more = true
  action alone:
    clock = ""
  action send:
    out = "synth"
  action other:
    clock = "alt"
  sequence click when playing:
    play([Track(beats={beats}, loops=0, offset=0, output="synth", steps=steps)], bpm=tempo, from=from, clock=clock, clockOut=out)
  view:
    column:
      text `${{position.state}} ${{position.reason}}`
      text `${{position.clock}} ${{midi.state}} ${{midi.inputs.length}} ${{midi.outputs.length}}`
      text `${{position.bpm}} ${{position.anchorAt}}`
      text `${{position.anchorBeat}}`
      button "a" press=toggle testId="toggle"
      button "b" press=ask testId="ask"
      button "c" press=countIn testId="countIn"
      button "d" press=slower testId="slower"
      button "e" press=softer testId="softer"
      button "f" press=alone testId="alone"
      button "g" press=send testId="send"
      button "h" press=hold testId="hold"
      button "i" press=add testId="add"
      button "j" press=other testId="other"
"#
    );
    write("app.contract", source.as_bytes());
    let app = Compiled::new(&dir.path().join("app.contract")).unwrap();
    (dir, app)
}

/// The ports are connected and access is granted. Then `presses` happen.
fn open(app: &Compiled, presses: &[&str]) -> CoreEngine {
    let mut engine = CoreEngine::compiled_for_test(app, 1, false).unwrap();
    engine.open("/").unwrap();
    let (inputs, outputs) = (["clk".to_string()], ["synth".to_string()]);
    engine
        .prefer_midi(None, Some(&inputs), Some(&outputs))
        .unwrap();
    for id in ["ask"].iter().chain(presses) {
        assert_eq!(press(&mut engine, id), Verdict::Accepted, "{id}");
    }
    engine
}

fn hear(engine: &mut CoreEngine, bytes: &[u8]) {
    engine.deliver_midi("clk", &[(0., bytes.to_vec())]).unwrap();
}

/// Ticks for `ms`, delivered every 50 ms.
fn clock(engine: &mut CoreEngine, bpm: f64, ms: f64) {
    let interval = 2500. / bpm;
    let (mut tick, mut edge) = (1., 0.);
    while edge < ms {
        edge += 50.;
        let mut packets = Vec::new();
        while tick * interval <= edge {
            packets.push((tick * interval - edge, vec![0xf8]));
            tick += 1.;
        }
        advance(engine, 50.);
        engine.deliver_midi("clk", &packets).unwrap();
    }
}

fn shows(engine: &CoreEngine) -> String {
    engine.screen().unwrap().remove(0)
}

/// The hits that nothing took back.
fn played(engine: &CoreEngine) -> Vec<f64> {
    let hits = engine.sequence_hits().unwrap().iter();
    hits.filter(|h| h.by == "end").map(|h| h.at).collect()
}

/// Each time is within 5 ms of the expected one.
fn near(times: &[f64], expected: &[f64]) {
    let same = times.len() == expected.len()
        && times.iter().zip(expected).all(|(a, b)| (a - b).abs() < 5.);
    assert!(same, "{times:?} is not {expected:?}");
}

const ON: [u8; 3] = [0x99, 36, 100];
const BEAT: &str = "assets/beat.wav";

#[test]
fn a_clock_starts_and_stops_the_sequence() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["countIn", "toggle"]);
    let screen = engine.screen().unwrap();
    assert_eq!(screen[..2], ["waiting ", "midi granted 1 1"]);
    clock(&mut engine, 125., 500.);
    assert!(starts(&engine).is_empty());
    hear(&mut engine, &[0xfa]);
    assert_eq!(shows(&engine), "countin ");
    clock(&mut engine, 125., 450.);
    assert_eq!(shows(&engine), "countin ");
    // Beat -1 fell on the tick at 520, so beat 0 is at 1000.
    advance(&mut engine, 50.);
    assert_eq!(shows(&engine), "playing ");
    assert_eq!(starts(&engine), [1000.]);
    assert!(engine.sent_midi("synth", &ON, Some(1000.)).unwrap());
    hear(&mut engine, &[0xfc]);
    assert_eq!(shows(&engine), "waiting clock");
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
    let screen = engine.screen().unwrap();
    assert_eq!(screen[..2], ["stopped gate", "internal granted 1 1"]);
}

/// Continue goes on from where Stop left the clock, or from the Song Position after it.
#[test]
fn a_clock_continues_where_it_stopped_or_at_a_song_position() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 125., 500.);
    let position = |engine: &CoreEngine| {
        let screen = engine.screen().unwrap();
        (screen[0].clone(), screen[2].clone(), screen[3].clone())
    };
    let is = |state: &str, at: &str, beat: &str| (state.into(), at.into(), beat.into());
    hear(&mut engine, &[0xfa]);
    clock(&mut engine, 125., 300.);
    hear(&mut engine, &[0xfc]);
    assert_eq!(position(&engine).0, "waiting clock");
    clock(&mut engine, 125., 200.);
    assert_eq!(starts(&engine), [520.]);
    // The clock stopped after 15 ticks, so beat 1 is 9 ticks after Continue's.
    hear(&mut engine, &[0xfb]);
    assert_eq!(position(&engine), is("playing ", "125 1020", "0.625"));
    clock(&mut engine, 125., 300.);
    near(&played(&engine), &[520., 1200.]);
    // Song Position 6 is a beat and a half.
    for bytes in [&[0xfc][..], &[0xf2, 6, 0], &[0xfb]] {
        hear(&mut engine, bytes);
    }
    assert_eq!(position(&engine), is("playing ", "125 1320", "1.5"));
    clock(&mut engine, 125., 300.);
    near(&played(&engine), &[520., 1200., 1560.]);
    assert!(engine
        .sent_midi("synth", &ON, Some(played(&engine)[2]))
        .unwrap());
}

/// A sequence that changes `clock=` waits for the new input, and hears the old one no more.
#[test]
fn another_clock_takes_the_sequence_over() {
    let (_dir, app) = compile(1., 0., BEAT);
    for start in [false, true] {
        let mut engine = open(&app, &["toggle"]);
        let inputs = ["clk".to_string(), "alt".to_string()];
        engine.prefer_midi(None, Some(&inputs), None).unwrap();
        if start {
            hear(&mut engine, &[0xfa]);
            assert_eq!(shows(&engine), "playing ");
        }
        advance(&mut engine, 100.);
        assert_eq!(press(&mut engine, "other"), Verdict::Accepted);
        assert_eq!(shows(&engine), "waiting ");
        let mut hear = |input| engine.deliver_midi(input, &[(0., vec![0xfa])]);
        assert!(hear("clk").unwrap_err().contains("No sequence follows"));
        hear("alt").unwrap();
        assert_eq!(shows(&engine), "playing ");
        assert_eq!(starts(&engine).last(), Some(&100.));
    }
}

/// Start is stamped before its delivery, and the beat on it still plays.
#[test]
fn a_start_in_a_batch_plays_its_first_beat() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    advance(&mut engine, 100.);
    let batch = [(-40., vec![0xfa]), (-40., vec![0xf8]), (-20., vec![0xf8])];
    engine.deliver_midi("clk", &batch).unwrap();
    assert_eq!(starts(&engine), [100.]);
}

/// A new tempo moves the hits, and none plays twice or is lost.
#[test]
fn every_step_plays_once_through_jitter_and_a_new_tempo() {
    let (_dir, app) = compile(0.25, 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 125., 300.);
    hear(&mut engine, &[0xfa]);
    let (mut now, mut at) = (300., 300.);
    for tick in 0..240 {
        at += if tick < 120 { 20. } else { 25. };
        let stamp: f64 = at + [0., -1., 1.5, -0.5, 2.][tick % 5];
        let arrive = stamp.max(at + [3., 1., 2., 0., 2.5][tick % 5]);
        advance(&mut engine, arrive - now);
        now = arrive;
        let packet = (stamp - arrive, vec![0xf8]);
        engine.deliver_midi("clk", &[packet]).unwrap();
    }
    let hits = engine.sequence_hits().unwrap();
    assert!(hits.iter().any(|h| h.by == "clock"));
    let played = played(&engine);
    // 239 ticks after the first are 39 steps of 6 ticks, and the next is issued ahead.
    assert!((40..=41).contains(&played.len()), "{played:?}");
    let gaps = played.windows(2).map(|w| w[1] - w[0]);
    assert!(
        gaps.into_iter().all(|gap| gap > 100. && gap < 180.),
        "{played:?}"
    );
    for at in played {
        assert!(engine.sent_midi("synth", &ON, Some(at)).unwrap(), "{at}");
    }
}

/// The first anchor leaves the hit at 62.4, which the hold has. The next one puts its beat after
/// the hold, and it does not play again there.
#[test]
fn two_anchors_in_a_row_issue_a_kept_hit_once() {
    let (_dir, app) = compile(1., 0.13, BEAT);
    let mut engine = open(&app, &["toggle"]);
    hear(&mut engine, &[0xfa]);
    for ms in [20., 10.] {
        advance(&mut engine, ms);
        hear(&mut engine, &[0xf8]);
    }
    assert_eq!(starts(&engine), [62.4]);
}

/// Start again takes back the hit that is due at that moment, and plays the first beat instead.
#[test]
fn a_start_on_the_time_of_a_hit_replaces_it() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 125., 500.);
    hear(&mut engine, &[0xfa]);
    clock(&mut engine, 125., 450.);
    advance(&mut engine, 50.);
    let batch = [
        (-40., vec![0xf8]),
        (-20., vec![0xf8]),
        (0., vec![0xf8]),
        (0., vec![0xfa]),
    ];
    engine.deliver_midi("clk", &batch).unwrap();
    let hits = engine.sequence_hits().unwrap().iter();
    let hits: Vec<_> = hits.map(|h| (h.at, h.by)).collect();
    assert_eq!(hits, [(520., "end"), (1000., "clock"), (1020., "end")]);
}

/// A clock that pauses goes on with the next beat, and says nothing late.
#[test]
fn a_gap_in_the_clock_repeats_no_beat() {
    let (_dir, app) = compile(0.25, 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    hear(&mut engine, &[0xfa]);
    for ms in [20., 20., 20., 1500., 20.] {
        advance(&mut engine, ms);
        hear(&mut engine, &[0xf8]);
    }
    let played = played(&engine);
    assert!(played.iter().any(|at| (at - 140.).abs() < 1.), "{played:?}");
    assert!(
        !played.iter().any(|at| (at - 1620.).abs() < 30.),
        "{played:?}"
    );
}

#[test]
fn an_edit_of_a_followed_sequence_keeps_its_clock() {
    let (_dir, app) = compile(0.25, 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 125., 500.);
    hear(&mut engine, &[0xfa]);
    clock(&mut engine, 125., 200.);
    assert_eq!(press(&mut engine, "softer"), Verdict::Accepted);
    clock(&mut engine, 125., 250.);
    let expected = [520., 640., 760., 880., 1000.];
    near(&played(&engine), &expected);
    let hits = engine.sequence_hits().unwrap();
    assert!(hits
        .iter()
        .all(|h| (h.gain == 1.) == (h.at < 750.) || h.by == "edit"));
    let ons = expected
        .iter()
        .filter(|at| engine.sent_midi("synth", &ON, Some(**at)).unwrap());
    assert_eq!(ons.count(), expected.len());
}

/// Hiding the page ends it for good, though the clock goes on.
#[test]
fn a_hidden_page_stops_a_followed_sequence() {
    let (_dir, app) = compile(1., 0., BEAT);
    for start in [false, true] {
        let mut engine = open(&app, &["toggle"]);
        if start {
            hear(&mut engine, &[0xfa]);
        }
        for value in ["hidden", "visible"] {
            engine.test_preference("visibility-state", value);
            assert_eq!(shows(&engine), "stopped background", "{start} {value}");
        }
        let why = engine.deliver_midi("clk", &[(0., vec![0xfa])]).unwrap_err();
        assert!(why.contains("No sequence follows"), "{why}");
    }
}

#[test]
fn a_port_that_is_not_connected_is_refused_by_name() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    let why = engine.prefer_midi(None, Some(&[]), None).unwrap_err();
    assert!(why.contains("`clock=`"), "{why}");
    assert_eq!(engine.screen().unwrap()[1], "internal granted 1 1");
    // The reason answered that call, and the next turn is its own.
    assert_eq!(press(&mut engine, "softer"), Verdict::Accepted);
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);

    // Access that no one asked for gives no port.
    let mut engine = CoreEngine::compiled_for_test(&app, 1, false).unwrap();
    engine.open("/").unwrap();
    assert_eq!(engine.screen().unwrap()[1], "internal prompt 0 0");
    assert_eq!(press(&mut engine, "toggle"), Verdict::AppRefused);
}

/// A step can send a note and play no sound, and an edit sends it once.
#[test]
fn a_step_without_a_sound_sends_its_note() {
    let (_dir, app) = compile(1., 0., "");
    let mut engine = open(&app, &["alone", "toggle"]);
    let on = |engine: &CoreEngine, at| engine.sent_midi("synth", &ON, Some(at)).unwrap();
    let off =
        |engine: &CoreEngine, at| engine.sent_midi("synth", &[0x89, 36, 0], Some(at)).unwrap();
    assert!(on(&engine, 0.) && off(&engine, 120.) && on(&engine, 480.) && on(&engine, 960.));
    advance(&mut engine, 450.);
    // The note at 480 is handed. At 60 beats a minute the next one is at 450 + 1062.5.
    assert_eq!(press(&mut engine, "slower"), Verdict::Accepted);
    assert!(on(&engine, 480.) && !on(&engine, 512.5) && !on(&engine, 960.));
    advance(&mut engine, 700.);
    assert!(on(&engine, 1512.5));
    assert!(engine.sequence_hits().unwrap().is_empty());
}

/// The note at 480 is handed as its beat moves to 512.5, and it has sounded at the next edit.
#[test]
fn a_second_edit_repeats_no_handed_note() {
    let (_dir, app) = compile(1., 0., "");
    let mut engine = open(&app, &["alone", "toggle"]);
    advance(&mut engine, 450.);
    assert_eq!(press(&mut engine, "slower"), Verdict::Accepted);
    advance(&mut engine, 50.);
    assert_eq!(press(&mut engine, "softer"), Verdict::Accepted);
    assert!(!engine.sent_midi("synth", &ON, Some(512.5)).unwrap());
}

/// A note that overlaps the next one on its key ends there, and only there.
#[test]
fn a_note_keeps_its_length_when_an_edit_moves_the_next_one() {
    let (_dir, app) = compile(1., 0., "");
    let mut engine = open(&app, &["alone", "hold", "toggle"]);
    let off =
        |engine: &CoreEngine, at| engine.sent_midi("synth", &[0x89, 36, 0], Some(at)).unwrap();
    assert!(off(&engine, 480.));
    advance(&mut engine, 100.);
    // The next note moves from 480 to 100 + 791.7, and the first one lasts 720.
    assert_eq!(press(&mut engine, "slower"), Verdict::Accepted);
    assert!(off(&engine, 720.) && !off(&engine, 480.));
}

/// The note that a stop leaves with the output is not the restarted sequence's.
#[test]
fn an_edit_after_a_restart_loses_no_note() {
    let (_dir, app) = compile(1., 0., "");
    let mut engine = open(&app, &["alone", "toggle"]);
    advance(&mut engine, 440.);
    for id in ["toggle", "toggle"] {
        assert_eq!(press(&mut engine, id), Verdict::Accepted);
    }
    advance(&mut engine, 10.);
    assert_eq!(press(&mut engine, "softer"), Verdict::Accepted);
    for at in [480., 440., 920.] {
        assert!(engine.sent_midi("synth", &ON, Some(at)).unwrap(), "{at}");
    }
}

/// The same for a second Start, one slow tick after the first.
#[test]
fn an_edit_after_a_second_start_loses_no_note() {
    let (_dir, app) = compile(1., 0., "");
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 40., 1000.);
    hear(&mut engine, &[0xfa]);
    advance(&mut engine, 62.5);
    hear(&mut engine, &[0xf8]);
    hear(&mut engine, &[0xfa]);
    assert_eq!(press(&mut engine, "softer"), Verdict::Accepted);
    for at in [1062.5, 1125.] {
        assert!(engine.sent_midi("synth", &ON, Some(at)).unwrap(), "{at}");
    }
}

/// A step that is put before another one leaves the beat that has just played alone.
#[test]
fn an_edit_on_a_beat_that_moves_its_step_plays_it_once() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    hear(&mut engine, &[0xfa]);
    assert_eq!(press(&mut engine, "add"), Verdict::Accepted);
    assert_eq!(starts(&engine), [0.]);

    let (_dir, app) = compile(1., 0., "");
    let engine = open(&app, &["alone", "toggle", "add"]);
    // A second note at 0 would end the first one there.
    let off = |at| engine.sent_midi("synth", &[0x89, 36, 0], Some(at)).unwrap();
    assert!(off(120.) && !off(0.));
}

/// The clock out that begins late begins at the beat the sequence has reached.
#[test]
fn a_clock_out_can_begin_and_end_in_the_middle() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["alone", "toggle"]);
    advance(&mut engine, 60000.);
    assert_eq!(press(&mut engine, "send"), Verdict::Accepted);
    let sent = |engine: &CoreEngine, byte, at| engine.sent_midi("synth", &[byte], at).unwrap();
    assert!(sent(&engine, 0xfa, Some(60000.)));
    for tick in 0..50 {
        assert!(sent(&engine, 0xf8, Some(60000. + 20. * f64::from(tick))));
    }
    advance(&mut engine, 100.);
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
    assert!(sent(&engine, 0xf8, Some(60140.)) && !sent(&engine, 0xf8, Some(60160.)));
    assert!(sent(&engine, 0xfc, Some(60140.)));
    assert_eq!(state(&engine, "playing"), "false");
}

/// The position is published again only when it is off by half a tick or half a beat a minute.
#[test]
fn a_steady_clock_publishes_one_position() {
    let (_dir, app) = compile(1., 0., BEAT);
    let mut engine = open(&app, &["toggle"]);
    clock(&mut engine, 125., 500.);
    hear(&mut engine, &[0xfa]);
    let position = |engine: &CoreEngine| engine.screen().unwrap().remove(2);
    let anchor = position(&engine);
    assert_eq!(anchor, "125 520");
    for tick in 1..=48 {
        let jitter = [-1., 0.][tick % 2];
        advance(&mut engine, 20.);
        let packet = (jitter, vec![0xf8]);
        engine.deliver_midi("clk", &[packet]).unwrap();
    }
    assert_eq!(position(&engine), anchor);
    clock(&mut engine, 100., 1000.);
    assert_ne!(position(&engine), anchor);
}
