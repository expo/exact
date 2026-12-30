use super::*;

#[path = "midi_tests.rs"]
mod midi;

const WAV: &[u8] = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x04\0\0\0\0\0\0\0";

/// A sequence of one hit a beat, counted in for a beat. `more` extends the component and
/// `view` its column.
fn compile(more: &str, view: &str) -> (tempfile::TempDir, Compiled) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("assets/beat.wav"), WAV).unwrap();
    // A second of silence.
    let mut long = WAV.to_vec();
    long[40..44].copy_from_slice(&16000u32.to_le_bytes());
    long[4..8].copy_from_slice(&16036u32.to_le_bytes());
    long.resize(16044, 0);
    std::fs::write(dir.path().join("assets/long.wav"), long).unwrap();
    let source = format!(
        r#"sound "assets/beat.wav"
sound "assets/long.wav"
type Step = {{
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}}
type Track = {{ beats: number, loops: number, offset: number, output: string, steps: Step[] }}
type Port = {{ id: string, name: string }}
type Ports = {{ state: string, inputs: Port[], outputs: Port[] }}
type Position = {{ state: string, reason: string, bpm: number, anchorAt: number, anchorBeat: number }}
fn hit(level: number) -> Step = Step(beat=0, src="assets/beat.wav", gain=level, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="impact-light")
component App:
  state playing = false
  state tempo = 100
  state external = ""
  resource position = exactTransport() as shape Position
  derive tracks = [Track(beats=1, loops=0, offset=0, output="", steps=[hit(0.5)])]
  action toggle:
    playing = !playing
  action faster:
    tempo = 120
{more}  sequence click when playing:
    play(tracks, bpm=tempo, from=-1, countIn=[hit(1)], clock=external)
  view:
    column:
      text `${{position.state}} ${{position.reason}}`
      text `${{position.bpm}} ${{position.anchorAt}} ${{position.anchorBeat}}`
      button "Start" press=toggle testId="toggle"
      button "Faster" press=faster testId="faster"
{view}"#
    );
    let entry = dir.path().join("app.contract");
    std::fs::write(&entry, source).unwrap();
    let app = Compiled::new(&entry).unwrap();
    (dir, app)
}

fn open(app: &Compiled) -> CoreEngine {
    let mut engine = CoreEngine::compiled_for_test(app, 1, false).unwrap();
    engine.open("/").unwrap();
    engine
}

fn press(engine: &mut CoreEngine, id: &str) -> Verdict {
    let Answered::Node(Some(node)) = engine.sync(Question::Find { test_id: id.into() }).unwrap()
    else {
        panic!("{id} missing");
    };
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    engine.run()
}

fn advance(engine: &mut CoreEngine, ms: f64) {
    let mut step = Some(TestClock::Advance(ms));
    while let Some(next) = step {
        step = engine.test_clock(next).unwrap();
    }
}

/// Why an advance of the clock is refused.
fn refused(engine: &mut CoreEngine, ms: f64) -> String {
    let mut step = TestClock::Advance(ms);
    loop {
        match engine.test_clock(step) {
            Ok(next) => step = next.expect("a refusal"),
            Err(why) => return why,
        }
    }
}

fn state(engine: &CoreEngine, path: &str) -> String {
    engine.state(&[path.into()]).unwrap().remove(0)
}

fn starts(engine: &CoreEngine) -> Vec<f64> {
    let hits = engine.sound_hits().unwrap();
    hits.iter().map(|hit| hit.at).collect()
}

#[test]
fn the_position_follows_the_count_in_an_edit_and_the_gate() {
    let (_dir, app) = compile("", "");
    let mut engine = open(&app);
    let shows = |engine: &CoreEngine| engine.screen().unwrap()[..2].join(" | ");
    assert_eq!(shows(&engine), "stopped  | 0 0 0");
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
    assert_eq!(shows(&engine), "countin  | 100 0 -1");
    advance(&mut engine, 1500.);
    assert_eq!(shows(&engine), "playing  | 100 0 -1");
    assert_eq!(press(&mut engine, "faster"), Verdict::Accepted);
    assert_eq!(shows(&engine), "playing  | 120 1500 1.5");
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
    assert_eq!(shows(&engine), "stopped gate | 120 1500 1.5");

    let hits = engine.sound_hits().unwrap();
    let hits: Vec<_> = hits.iter().map(|h| (h.at, h.gain, h.by)).collect();
    assert_eq!(
        hits,
        [
            (0., 1., "end"),
            (600., 0.5, "end"),
            (1200., 0.5, "end"),
            (1800., 0.5, "edit"),
            (2400., 0.5, "edit"),
            (1750., 0.5, "cancelled"),
            (2250., 0.5, "cancelled"),
        ]
    );
    assert!(engine.sound_hits().unwrap()[0].impact.is_some());
    // Retirement is final. A fresh session starts with nothing played.
    while !engine.retire_step() {}
    assert_eq!(engine.open("/").unwrap_err().detail, "session retired");
    let engine = open(&app);
    assert!(engine.sound_hits().unwrap().is_empty());
    assert_eq!(shows(&engine), "stopped  | 0 0 0");
}

#[test]
fn a_long_advance_plays_every_hit_between_app_timers() {
    let timer = "  state ticks = 0\n  action tick:\n    ticks = ticks + 1\n  task slow when playing:\n    every(3500, tick)\n";
    for more in ["", timer] {
        let (_dir, app) = compile(more, "");
        let mut engine = open(&app);
        press(&mut engine, "toggle");
        advance(&mut engine, 7100.);
        let expected: Vec<_> = (0..14).map(|beat| f64::from(beat) * 600.).collect();
        assert_eq!(starts(&engine)[..12], expected[..12], "{more}");
        if !more.is_empty() {
            assert_eq!(state(&engine, "ticks"), "2");
        }
    }
}

/// An app timer at 700 ms sees the count-in that ended at 600 ms, though no refill is due.
#[test]
fn the_count_in_ends_on_its_beat() {
    let watch = "  state seen = 0\n  action note:\n    seen = performanceNow()\n  task follow when position.state == \"playing\" && seen == 0:\n    every(50, note)\n";
    let (_dir, app) = compile(watch, "");
    let mut engine = open(&app);
    press(&mut engine, "toggle");
    advance(&mut engine, 800.);
    assert_eq!(state(&engine, "seen"), "650");
}

/// What a position mounts is presented in the same turn.
#[test]
fn a_view_that_the_position_mounts_takes_its_focus() {
    let more = "  state focused = false\n  action enter:\n    focused = true\n  state name = \"\"\n  action set(v: string):\n    name = v\n";
    let view = "      if position.state == \"countin\":\n        input value=name input=set focus=enter autofocus=true aria-label=\"Name\"\n";
    let (_dir, app) = compile(more, view);
    let mut engine = open(&app);
    press(&mut engine, "toggle");
    assert_eq!(state(&engine, "focused"), "true");
}

/// A timer that opens the gate within an advance also moves the next stop.
#[test]
fn a_timer_that_starts_the_sequence_keeps_its_hits() {
    let more = "  state ticks = 0\n  action begin:\n    playing = true\n  action tick:\n    ticks = ticks + 1\n  task start when !playing:\n    every(100, begin)\n  task slow when ticks < 9:\n    every(1900, tick)\n";
    let (_dir, app) = compile(more, "");
    let mut engine = open(&app);
    advance(&mut engine, 4000.);
    let expected = [100., 700., 1300., 1900., 2500., 3100., 3700.];
    assert_eq!(starts(&engine)[..7], expected);
    assert_eq!(state(&engine, "ticks"), "2");
}

#[test]
fn a_refusal_names_what_the_silent_session_cannot_do() {
    let more = "  action follow:\n    external = \"input\"\n  action send:\n    playing = !playing\n    share(text=\"beat\")\n  action ask:\n    requestMIDIAccess()\n";
    let view = "      button \"Follow\" press=follow testId=\"follow\"\n      button \"Share\" press=send testId=\"share\"\n      button \"Ask\" press=ask testId=\"ask\"\n";
    let (_dir, app) = compile(more, view);
    for (id, reason, shows) in [
        ("follow", "MIDI", "stopped gate"),
        ("share", "share", "stopped gate"),
        ("ask", "requestMIDIAccess", "countin "),
    ] {
        let mut engine = open(&app);
        assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
        let turn = engine.next_turn_index();
        assert_eq!(press(&mut engine, id), Verdict::AppRefused, "{id}");
        let refusal = engine.detail(turn).and_then(|d| d.refusal.clone());
        assert!(
            refusal.as_deref().is_some_and(|r| r.contains(reason)),
            "{refusal:?}"
        );
        // The position is the one that the refused turn left.
        assert_eq!(engine.screen().unwrap()[0], shows, "{id}");
        // The refused effect does not refuse the turns after it.
        assert_eq!(press(&mut engine, "faster"), Verdict::Accepted, "{id}");
    }
}

#[test]
fn a_silent_preview_leaves_share_for_the_recorder_to_refuse() {
    let (_dir, app) = compile(
        "  action send:\n    share(text=\"beat\")\n",
        "      button \"Share\" press=send testId=\"share\"\n",
    );
    let mut engine = CoreEngine::compiled(&app, 1).unwrap();
    engine.open("/").unwrap();
    let turn = engine.next_turn_index();
    assert_eq!(press(&mut engine, "share"), Verdict::AppRefused);
    let reason = engine.detail(turn).unwrap().refusal.as_deref().unwrap();
    assert!(reason.contains("share"), "{reason}");
}

/// A timer's refusal keeps its reason within an advance.
#[test]
fn an_advance_names_what_a_timer_asked_of_a_device() {
    for (ask, reason) in [
        ("external = \"input\"", "MIDI"),
        ("share(text=\"beat\")", "share"),
        ("requestMIDIAccess()", "requestMIDIAccess"),
    ] {
        let more = format!("  state asked = false\n  action ask:\n    asked = true\n    {ask}\n  task later when playing && !asked:\n    every(100, ask)\n");
        let (_dir, app) = compile(&more, "");
        let mut engine = open(&app);
        press(&mut engine, "toggle");
        let why = refused(&mut engine, 300.);
        assert!(why.contains(reason), "{why}");
    }
}

/// A page that hides stops the sequence for good, unless the app plays in the background.
#[test]
fn a_hidden_page_stops_the_sequence() {
    let (dir, app) = compile("", "");
    let hide = |app: &Compiled| {
        let mut engine = open(app);
        press(&mut engine, "toggle");
        advance(&mut engine, 700.);
        let mut shown = Vec::new();
        for value in ["hidden", "visible"] {
            let verdict = engine.test_preference("visibility-state", value);
            assert_eq!(verdict, Verdict::Accepted);
            shown.push(engine.screen().unwrap().remove(0));
            advance(&mut engine, 1000.);
        }
        let hits = engine.sound_hits().unwrap().iter();
        let cancelled = hits.filter(|hit| hit.by == "cancelled").count();
        (shown, starts(&engine), cancelled, engine)
    };
    let (shown, hits, cancelled, mut engine) = hide(&app);
    assert_eq!(shown, ["stopped background", "stopped background"]);
    assert_eq!((hits, cancelled), (vec![0., 600., 1200.], 1));
    // The gate has to close first.
    press(&mut engine, "toggle");
    press(&mut engine, "toggle");
    assert_eq!(engine.screen().unwrap()[0], "countin ");

    let manifest = r#"{"app":{"id":"org.example.beat","name":"Beat"},"audio_session":"playback","host":{"ios":{"backgroundModes":["audio"]}}}"#;
    std::fs::write(dir.path().join("app.json"), manifest).unwrap();
    let app = Compiled::new(&dir.path().join("app.contract")).unwrap();
    let (shown, hits, cancelled, _) = hide(&app);
    assert_eq!(shown, ["playing ", "playing "]);
    assert_eq!(
        (hits[..5].to_vec(), cancelled),
        (vec![0., 600., 1200., 1800., 2400.], 0)
    );
}

/// A handler that the position's own view runs moves the sequence in the same turn.
#[test]
fn a_focus_that_closes_the_gate_stops_the_sequence_at_once() {
    let field = |shown: &str| {
        format!("      if {shown}:\n        input value=name input=set focus=turn autofocus=true aria-label=\"Name\"\n")
    };
    let more = "  action turn:\n    playing = !playing\n  state name = \"\"\n  action set(v: string):\n    name = v\n";
    let (_dir, app) = compile(more, &field("position.state == \"countin\""));
    let mut engine = open(&app);
    assert_eq!(press(&mut engine, "toggle"), Verdict::Accepted);
    assert_eq!(state(&engine, "playing"), "false");
    assert_eq!(engine.screen().unwrap()[0], "stopped gate");
    let hits = engine.sound_hits().unwrap();
    assert!(hits.iter().all(|hit| hit.by == "cancelled"));

    // Each position undoes the other.
    let (_dir, app) = compile(
        more,
        &(field("position.state == \"countin\"") + &field("position.reason == \"gate\"")),
    );
    let mut engine = open(&app);
    let turn = engine.next_turn_index();
    assert_eq!(press(&mut engine, "toggle"), Verdict::AppRefused);
    let refusal = engine.detail(turn).and_then(|d| d.refusal.clone());
    assert!(refusal.unwrap().contains("did not settle"));
}

/// The viewport is no turn, and it can still open the gate.
#[test]
fn a_viewport_that_opens_the_gate_starts_the_sequence() {
    let (dir, _) = compile("", "");
    let entry = dir.path().join("app.contract");
    let source = std::fs::read_to_string(&entry).unwrap();
    let source = source
        .replace("type Port =", "type Size = { width: number }\ntype Port =")
        .replace(
            "  state tempo",
            "  resource view = exactViewport() as shape Size\n  state tempo",
        )
        .replace("click when playing", "click when view.width > 600");
    std::fs::write(&entry, source).unwrap();
    let app = Compiled::new(&entry).unwrap();
    let mut engine = open(&app);
    advance(&mut engine, 100.);
    assert!(starts(&engine).is_empty());
    let mut size = engine.current_viewport();
    size.width = 800.;
    assert_eq!(engine.resize_recorded(size, None).0, Verdict::Accepted);
    assert_eq!(starts(&engine), [100., 700.]);
}

/// A sequence leaves the choice between the hostless models to the rest of the app.
#[test]
fn an_app_for_ios_keeps_its_model_beside_a_sequence() {
    let midi = "  resource midi = exactMIDI() as shape Ports\n";
    let view = "      text midi.state user-select=\"text\"\n";
    let (_dir, app) = compile(midi, view);
    let mut engine = open(&app);
    let column = engine.admitted.links().style_column;
    assert_eq!(column, Some(exact_core_plan::StyleColumn::Ios));
    press(&mut engine, "toggle");
    let screen = engine.screen().unwrap();
    assert_eq!(
        (screen[0].as_str(), screen.last().unwrap().as_str()),
        ("countin ", "unavailable")
    );
    assert_eq!(starts(&engine), [0., 600.]);
}

/// A preview excuses only the hits that a jump of its clock passed.
#[test]
fn a_preview_refuses_more_voices_than_a_device_plays() {
    let (dir, _) = compile("", "");
    let entry = dir.path().join("app.contract");
    let steps = vec!["hit(1)"; 33].join(", ");
    let source = std::fs::read_to_string(&entry).unwrap();
    std::fs::write(&entry, source.replace("[hit(1)]", &format!("[{steps}]"))).unwrap();
    let app = Compiled::new(&entry).unwrap();
    let mut engine = CoreEngine::compiled(&app, 1).unwrap();
    engine.open("/").unwrap();
    let turn = engine.next_turn_index();
    assert_eq!(press(&mut engine, "toggle"), Verdict::AppRefused);
    let refusal = engine.detail(turn).and_then(|d| d.refusal.clone());
    assert_eq!(refusal.as_deref(), Some("32 voices sounding"));
}

/// A preview has nothing to play a sound of its own with, and says which call needs a device.
#[test]
fn a_preview_refuses_an_app_with_sound_commands() {
    for call in [
        "playSound(\"assets/beat.wav\")",
        "stopSounds()",
        "setSounds(gain=0.5)",
    ] {
        let (_dir, app) = compile(&format!("  action sound:\n    {call}\n"), "");
        let why = CoreEngine::compiled(&app, 1).err().unwrap();
        let name = call.split('(').next().unwrap();
        assert!(why.contains(&format!("`{name}` (app.contract:")), "{why}");
        open(&app);
    }
}

#[test]
fn a_hit_says_what_ended_it() {
    let more = "  action pad:\n    playSound(\"assets/long.wav\", group=\"pad\")\n  action loop:\n    playSound(\"assets/long.wav\", loop=true)\n  action hush:\n    stopSounds()\n";
    let view = "      button \"Pad\" press=pad testId=\"pad\"\n      button \"Loop\" press=loop testId=\"loop\"\n      button \"Hush\" press=hush testId=\"hush\"\n";
    let (_dir, app) = compile(more, view);
    let mut engine = open(&app);
    press(&mut engine, "toggle");
    press(&mut engine, "loop");
    press(&mut engine, "pad");
    advance(&mut engine, 100.);
    press(&mut engine, "pad");
    let ends = |engine: &CoreEngine| {
        let hits = engine.sound_hits().unwrap().iter();
        let hits = hits.filter(|hit| hit.src.contains("long"));
        hits.map(|hit| (hit.ends, hit.by)).collect::<Vec<_>>()
    };
    assert_eq!(
        ends(&engine),
        [(f64::INFINITY, "end"), (100., "group"), (1100., "end")]
    );
    advance(&mut engine, 100.);
    // The sequence still plays, and this is no edit of it.
    press(&mut engine, "hush");
    assert_eq!(
        ends(&engine),
        [(200., "stop"), (100., "group"), (200., "stop")]
    );
    // A step that waits is the sequence's own to end.
    let waiting = &engine.sound_hits().unwrap()[1];
    assert_eq!((waiting.at, waiting.by), (600., "end"));
}

#[test]
fn a_preview_publishes_the_position_and_no_midi() {
    let more = "  resource midi = exactMIDI() as shape Ports\n";
    let view =
        "      text `${midi.state} ${midi.inputs.length} ${midi.outputs.length}` testId=\"midi\"\n";
    let (_dir, app) = compile(more, view);
    let mut engine = CoreEngine::compiled(&app, 1).unwrap();
    engine.open("/").unwrap();
    assert_eq!(engine.screen().unwrap().last().unwrap(), "unavailable 0 0");
    press(&mut engine, "toggle");
    assert_eq!(engine.screen().unwrap()[0], "countin ");
    // One jump past every issued hit loses sounds that nobody hears.
    let clock = Event::Clock { by_ms: Some(2100.) };
    assert_eq!(engine.post(clock), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    assert_eq!(engine.screen().unwrap()[0], "playing ");
    assert!(engine.sound_hits().unwrap().is_empty());
    // A verification reads the plan as a host would, and no host runs a sequence.
    assert!(CoreEngine::compiled_for_verification(&app, 1).is_err());
}
