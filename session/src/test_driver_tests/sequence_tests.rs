use super::*;

#[test]
fn an_authored_clock_needs_a_literal_grant_and_a_connected_input() {
    let dir = Dir::fresh().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.0.join(file), text).unwrap();
    write(
        "app.contract",
        r#"type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
type Position = { state: string, reason: string, bpm: number, anchorAt: number }
component App:
  state playing = false
  state tracks: Track[] = []
  resource position = exactTransport() as shape Position
  action start:
    playing = true
  sequence click when playing:
    play(tracks, bpm=120, clock="keys")
  view:
    column:
      text position.state testId="phase"
      button "Start" press=start testId="start"
"#,
    );
    write(
        "app.test.contract",
        r#"test "clock"
  prefer midi.state granted midi.inputs "keys"
  tap "start"
  expect text "phase" == "waiting"
  tap midi "keys" clock 100 500
  expect state position.bpm == 100
  tap midi "keys" fa
  expect state position.anchorAt == 525
  tap midi "keys" fc
  expect state position.reason == "clock"
"#,
    );
    let run = || exact_test(&dir.0, "app.test.contract");
    let refused = run();
    assert!(
        failures(&refused)
            .iter()
            .any(|(_, errors)| errors.iter().any(|e| e.contains("device.midi"))),
        "{refused:?}"
    );
    std::fs::create_dir(dir.0.join("strings")).unwrap();
    write("strings/en.json", r#"{"purpose.midi":"Play with a clock"}"#);
    write(
        "app.ts",
        r#"export const grants = "device.midi purpose.midi";"#,
    );
    let passed = run();
    assert_eq!(passed.text, "1 tests, 0 failed", "{passed:?}");
    write(
        "app.test.contract",
        r#"test "not connected"
  prefer midi.state granted midi.inputs "other"
  tap "start"
"#,
    );
    let missing = run();
    assert!(
        failures(&missing)
            .iter()
            .any(|(_, errors)| !errors.is_empty()),
        "{missing:?}"
    );
}

const NOTES: &str = r#"type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
component App:
  state playing = false
  derive tracks = [Track(beats=4, loops=0, offset=0, output="synth", steps=[Step(beat=0, src="", gain=1, group="", note=60, velocity=100, channel=0, duration=0.5, haptic="")])]
  action toggle:
    playing = !playing
  sequence notes when playing:
    play(tracks, bpm=120)
  view:
    button "Play" press=toggle testId="toggle"
"#;

/// `app`, whose view is one button, with a collection that its session reads.
fn beside_a_collection(app: &str) -> String {
    let (head, button) = app.split_once("  view:\n").unwrap();
    format!(
        "type Note = {{ id: string }}\ncollection notes: Note key id origin:\n  order (id)\n{head}  view:\n    column:\n  {button}      list virtualized=true height=200 estimated-item-height=40:\n        for note in notes:\n          text note.id\n"
    )
}

fn midi_app(app: &str) -> Dir {
    let dir = Dir::fresh().unwrap();
    std::fs::create_dir(dir.0.join("strings")).unwrap();
    for (file, text) in [
        ("app.contract", app),
        (
            "app.json",
            r#"{"app":{"id":"dev.exact.midi","name":"MIDI"}}"#,
        ),
        ("strings/en.json", r#"{"purpose.midi":"Play a synth"}"#),
        (
            "app.ts",
            r#"export const grants = "device.midi purpose.midi";"#,
        ),
    ] {
        std::fs::write(dir.0.join(file), text).unwrap();
    }
    dir
}

#[test]
fn midi_assertions_compare_the_output_bytes_and_time_and_let_the_case_go_on() {
    for app in [NOTES, &beside_a_collection(NOTES)] {
        let dir = midi_app(app);
        std::fs::write(
            dir.0.join("app.test.contract"),
            r#"test "sent"
  prefer midi.state granted midi.outputs "synth"
  expect midi missing "synth" 90 3c 64
  tap "toggle"
  expect midi sent "synth" 90 3c 64 at 0
  expect midi sent "synth" 80 3c 00 at 250
  reload
  expect midi missing "synth" 90 3c 64
  tap "toggle"
  expect midi sent "synth" 90 3c 64
test "wrong"
  prefer midi.state granted midi.outputs "synth, other"
  tap "toggle"
  expect midi sent "synth" 90 3c 65 at 0
  expect midi sent "synth" 80 3c 00 at 251
  expect midi sent "other" 90 3c 64
  expect midi missing "synth" 90 3c 64 at 0
test "denied"
  prefer midi.state denied midi.outputs "synth"
  tap "toggle"
"#,
        )
        .unwrap();
        let outcome = exact_test(&dir.0, "app.test.contract");
        let cases = failures(&outcome);
        assert_eq!(cases.len(), 3, "{outcome:?}");
        assert!(cases[0].1.is_empty(), "{cases:?}");
        let expected = [
            "expected midi sent \"synth\" 90 3c 65 at 0",
            "expected midi sent \"synth\" 80 3c 00 at 251",
            "expected midi sent \"other\" 90 3c 64",
            "expected midi missing \"synth\" 90 3c 64 at 0",
        ];
        assert_eq!(cases[1].1.len(), expected.len(), "{cases:?}");
        for (failure, expected) in cases[1].1.iter().zip(expected) {
            assert!(failure.contains(expected), "{failure}");
        }
        assert!(!cases[2].1.is_empty(), "{cases:?}");
    }
}

#[test]
fn a_clock_step_sends_the_tick_at_its_end() {
    let clock = r#"type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
type Position = { anchorAt: number }
component App:
  state playing = false
  state tracks: Track[] = []
  resource position = exactTransport() as shape Position
  derive late = position.anchorAt > 510
  derive later = position.anchorAt > 6260
  action start:
    playing = true
  sequence click when playing:
    play(tracks, bpm=120, clock="keys")
  view:
    button "Start" press=start testId="start"
"#;
    for app in [clock, &beside_a_collection(clock)] {
        let dir = midi_app(app);
        // In binary floating point the last tick of each step comes after its end: thirty periods
        // that are added up, and 323 * 2500 / 129.2.
        std::fs::write(
            dir.0.join("app.test.contract"),
            r#"test "whole periods"
  prefer midi.state granted midi.inputs "keys"
  tap "start"
  tap midi "keys" clock 150 500
  tap midi "keys" fa
  expect state late == true
test "whole periods of a decimal tempo"
  prefer midi.state granted midi.inputs "keys"
  tap "start"
  tap midi "keys" clock 129.2 6250
  tap midi "keys" fa
  expect state later == true
test "too fast"
  prefer midi.state granted midi.inputs "keys"
  tap "start"
  tap midi "keys" clock 2501 500
"#,
        )
        .unwrap();
        let outcome = exact_test(&dir.0, "app.test.contract");
        let cases = failures(&outcome);
        assert_eq!(cases.len(), 3, "{outcome:?}");
        assert!(cases[0].1.is_empty(), "{cases:?}");
        assert!(cases[1].1.is_empty(), "{cases:?}");
        assert!(
            cases[2]
                .1
                .iter()
                .any(|f| f.contains("tempo from 1 to 2500")),
            "{cases:?}"
        );
    }
}

/// A page that plays as it opens needs its ports by then.
#[test]
fn a_reload_connects_the_ports_before_the_page_opens() {
    let dir = midi_app(&NOTES.replace("state playing = false", "state playing = false persist"));
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "plays on"
  prefer midi.state granted
  prefer midi.outputs "synth"
  tap "toggle"
  reload
  expect state playing == true
  expect midi sent "synth" 90 3c 64
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(
        outcome.text,
        "1 tests, 0 failed",
        "{:?}",
        failures(&outcome)
    );
}

/// A handler that runs as the page opens reads the ports, too.
#[test]
fn a_reload_shows_the_ports_to_a_handler_of_the_opening_page() {
    let app = NOTES
        .replace(
            "component App:",
            "type Port = { id: string }\ntype Ports = { state: string, outputs: Port[] }\ncomponent App:\n  resource midi = exactMIDI() as shape Ports\n  state seen = \"\"\n  action look(width: number, height: number):\n    if seen == \"\":\n      seen = `${midi.state} ${midi.outputs.length}`",
        )
        .replace("  view:\n", "  view:\n    column resize=look:\n  ");
    let dir = midi_app(&app);
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "opens with its ports"
  prefer midi.state granted midi.outputs "synth"
  reload
  expect state seen == "granted 1"
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(outcome.text, "1 tests, 0 failed", "{outcome:?}");
}

#[test]
fn a_clock_step_of_no_length_needs_its_input() {
    let dir = midi_app(NOTES);
    std::fs::write(
        dir.0.join("app.test.contract"),
        "test \"no input\"\n  tap midi \"keys\" clock 100 0\n",
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    let cases = failures(&outcome);
    assert!(
        cases[0].1.iter().any(|f| f.contains("not connected")),
        "{cases:?}"
    );
}

#[test]
fn a_sequence_publishes_its_anchor_and_retracts_pending_hits() {
    let dir = Dir::fresh().unwrap();
    let assets = dir.0.join("assets");
    std::fs::create_dir(&assets).unwrap();
    std::fs::write(
        assets.join("beat.wav"),
        b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0",
    ).unwrap();
    std::fs::write(dir.0.join("app.contract"), r#"sound "assets/beat.wav"
type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
type Position = { state: string, reason: string, bpm: number, anchorBeat: number }
fn hit(level: number) -> Step = Step(beat=0, src="assets/beat.wav", gain=level, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="impact-light")
component App:
  state playing = false
  state level = 1
  state external = ""
  resource position = exactTransport() as shape Position
  derive tracks = [Track(beats=1, loops=0, offset=0, output="", steps=[hit(level)])]
  action toggle:
    playing = !playing
  action soften:
    level = 0.5
  action follow:
    external = "input"
  sequence click when playing:
    play(tracks, bpm=120, from=-1, countIn=[hit(1)], clock=external)
  view:
    column:
      text position.state testId="phase"
      button "Start" press=toggle testId="toggle"
      button "Soft" press=soften testId="soft"
      button "Follow" press=follow testId="follow"
"#).unwrap();
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "readout"
  expect text "phase" == "stopped"
  tap "toggle"
  expect text "phase" == "countin"
  expect state position.anchorBeat == -1
  clock +2250
  expect text "phase" == "playing"
  expect sound has "assets/beat.wav" at 1500 gain 1 ends 1500.25
  tap "soft"
  expect sound has "assets/beat.wav" at 2500 gain 1 by edit ends 2500
  expect sound has "assets/beat.wav" at 2500 gain 0.5 by end
  tap "toggle"
  expect sound has "assets/beat.wav" at 2500 gain 0.5 by cancelled
  expect sound missing "assets/beat.wav" at 2500 by end
  expect state position.reason == "gate"
test "new session"
  expect sound missing "assets/beat.wav"
  expect state position.bpm == 0
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(
        outcome.text,
        "2 tests, 0 failed",
        "{:?}",
        failures(&outcome)
    );
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "bad gain"
  tap "toggle"
  expect sound has "assets/beat.wav" at 0 gain 0.125
test "cannot silently replace external time"
  tap "follow"
  tap "toggle"
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    let cases = failures(&outcome);
    assert_eq!(cases.len(), 2, "{outcome:?}");
    assert!(
        cases[0].1.iter().any(|f| f.contains("gain 0.125")),
        "{cases:?}"
    );
    assert!(!cases[1].1.is_empty(), "{cases:?}");
}

/// Commands beside a sequence keep the reason and end that a person would hear.
#[test]
fn a_sound_assertion_tells_stops_and_group_cuts_from_edits() {
    let dir = Dir::fresh().unwrap();
    let assets = dir.0.join("assets");
    std::fs::create_dir(&assets).unwrap();
    // 100 ms of 16-bit mono silence at 8 kHz.
    let mut wav = b"RIFF\x64\x06\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x40\x06\0\0".to_vec();
    wav.resize(44 + 1600, 0);
    for name in ["beat", "hat", "pad"] {
        std::fs::write(assets.join(format!("{name}.wav")), &wav).unwrap();
    }
    std::fs::write(
        dir.0.join("app.contract"),
        r#"sound "assets/beat.wav"
sound "assets/hat.wav"
sound "assets/pad.wav"
type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
component App:
  state playing = false
  derive tracks = [Track(beats=4, loops=0, offset=0, output="", steps=[Step(beat=1, src="assets/beat.wav", gain=1, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="")])]
  action toggle:
    playing = !playing
  action hats:
    playSound("assets/hat.wav", group="hat")
    playSound("assets/hat.wav", at=performanceNow() + 40, group="hat")
    playSound("assets/hat.wav", at=performanceNow() + 500, group="hat")
  action pad:
    playSound("assets/pad.wav", group="pad", loop=true)
  action hush:
    stopSounds(group="hat")
    playSound("assets/hat.wav", gain=0.5, group="hat")
  action hushPad:
    stopSounds(group="pad")
  action swap:
    playSound("assets/beat.wav", at=performanceNow() + 200, playbackRate=2, pan=-0.5, group="swap")
    playSound("assets/beat.wav", at=performanceNow() + 200, gain=0.25, group="swap")
  action takeBack:
    playSound("assets/pad.wav", group="back")
    playSound("assets/hat.wav", at=performanceNow() + 40, group="back")
    stopSounds(group="back")
  action takeOver:
    playSound("assets/hat.wav", at=performanceNow() + 40, group="pad")
    stopSounds(group="pad")
  sequence click when playing:
    play(tracks, bpm=120)
  view:
    column:
      button "Start" press=toggle testId="toggle"
      button "Hats" press=hats testId="hats"
      button "Pad" press=pad testId="pad"
      button "Hush" press=hush testId="hush"
      button "Hush pad" press=hushPad testId="hushPad"
      button "Swap" press=swap testId="swap"
      button "Take back" press=takeBack testId="takeBack"
      button "Take over" press=takeOver testId="takeOver"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "reasons"
  tap "toggle"
  tap "hats"
  expect sound has "assets/hat.wav" at 0 by group ends 40
  expect sound has "assets/hat.wav" at 40 by end ends 140
  expect sound has "assets/hat.wav" at 500 by end ends 600
  tap "pad"
  expect sound missing "assets/pad.wav" ends 100
  expect sound has "assets/pad.wav" at 0
  expect sound missing "assets/pad.wav" by end
  clock +60
  tap "hush"
  expect sound has "assets/hat.wav" at 40 by stop ends 60
  expect sound has "assets/hat.wav" at 500 by cancelled ends 500
  expect sound has "assets/hat.wav" at 60 gain 0.5 by end ends 160
  tap "hushPad"
  expect sound has "assets/pad.wav" at 0 by stop ends 60
  expect sound missing "assets/hat.wav" by edit
  expect sound missing "assets/pad.wav" by edit
  tap "swap"
  expect sound has "assets/beat.wav" at 260 playbackRate 2 pan -0.5 by cut ends 260
  expect sound has "assets/beat.wav" at 260 gain 0.25 playbackRate 1 pan 0 by end ends 360
  expect sound missing "assets/beat.wav" at 260 gain 0.25 playbackRate 2
  expect sound missing "assets/beat.wav" at 260 gain 0.25 pan -0.5
  reload
  expect sound missing "assets/hat.wav"
test "a stop after a group cut in one action"
  tap "toggle"
  tap "takeBack"
  expect sound has "assets/pad.wav" at 0 by cancelled ends 0
  expect sound has "assets/hat.wav" at 40 by cancelled ends 40
  tap "pad"
  clock +60
  tap "takeOver"
  expect sound has "assets/pad.wav" at 0 by stop ends 60
  expect sound has "assets/hat.wav" at 100 by cancelled ends 100
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(
        outcome.text,
        "2 tests, 0 failed",
        "{:?}",
        failures(&outcome)
    );
}

#[test]
fn a_sound_assertion_without_a_sequence_says_what_it_needs() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        "component App:\n  view:\n    text \"Quiet\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.test.contract"),
        "test \"quiet\"\n  expect sound missing \"assets/beat.wav\"\n",
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert!(
        format!("{outcome:?}").contains("needs an app with a `sequence`"),
        "{outcome:?}"
    );
}
