//! `expect sound` without a player.
use super::*;

/// 100 ms of silence.
fn clip() -> Vec<u8> {
    let data = [0; 1600];
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    wav
}

const APP: &str = r#"sound "assets/kick.wav"
sound "assets/hum.wav"

type Hit = { src: string, at: number, gain: number, group: string }

component App:
  state on = false
  action hit:
    playSound("assets/kick.wav", gain=0.5, group="drums")
  action later:
    playSound("assets/kick.wav", at=performanceNow() + 50, group="drums", pan=-0.5)
  action slower:
    setSounds(gain=0.25, playbackRate=0.5, ramp=0)
  action faster:
    setSounds(playbackRate=2)
  action both:
    playSounds([Hit(src="assets/kick.wav", at=0, gain=1, group="drums"), Hit(src="assets/hum.wav", at=0, gain=1, group="")])
  action hum:
    playSound("assets/hum.wav", loop=true)
  action quiet:
    stopSounds()
  action toggle:
    on = !on
  action beat:
    playSound("assets/hum.wav", playbackRate=2)
  task beats when on:
    every(200, beat)
  view:
    column:
      button "Hit" press=hit testId="hit"
      button "Later" press=later testId="later"
      button "Slower" press=slower testId="slower"
      button "Faster" press=faster testId="faster"
      button "Both" press=both testId="both"
      button "Hum" press=hum testId="hum"
      button "Quiet" press=quiet testId="quiet"
      button "Beats" press=toggle testId="beats"
"#;

fn run(tests: &str) -> exact_op::Outcome {
    run_app(APP, tests)
}

fn run_app(app: &str, tests: &str) -> exact_op::Outcome {
    let dir = Dir::fresh().unwrap();
    std::fs::create_dir(dir.0.join("assets")).unwrap();
    for file in ["kick", "hum"] {
        std::fs::write(dir.0.join(format!("assets/{file}.wav")), clip()).unwrap();
    }
    std::fs::write(dir.0.join("app.contract"), app).unwrap();
    std::fs::write(dir.0.join("app.test.contract"), tests).unwrap();
    exact_test(&dir.0, "app.test.contract")
}

#[test]
fn a_test_hears_the_sounds_that_the_app_plays() {
    let out = run(r#"test "a press":
  expect sound missing "assets/kick.wav"
  tap "hit"
  expect sound has "assets/kick.wav" at 0 gain 0.5 ends 100 playbackRate 1 pan 0 by end
  expect sound missing "assets/kick.wav" gain 1
  expect sound missing "assets/hum.wav"
test "a group":
  tap "hit"
  tap "later"
  expect sound has "assets/kick.wav" at 0 ends 50 by group
  expect sound has "assets/kick.wav" at 50 pan -0.5 ends 150 by end
  tap "hit"
  expect sound has "assets/kick.wav" at 0 ends 0 by cut
test "a stop":
  tap "hit"
  clock +20
  tap "later"
  tap "quiet"
  expect sound has "assets/kick.wav" at 0 ends 20 by stop
  expect sound has "assets/kick.wav" at 70 by cancelled
test "a change":
  tap "hit"
  clock +40
  tap "slower"
  expect sound has "assets/kick.wav" at 0 gain 0.25 playbackRate 0.5 ends 160 by end
test "a glide":
  tap "hit"
  clock +40
  tap "faster"
  expect sound has "assets/kick.wav" at 0 playbackRate 2 ends 75 by end
test "two sounds":
  tap "hit"
  clock +10
  tap "both"
  expect sound has "assets/kick.wav" at 0 ends 10 by group
  expect sound has "assets/hum.wav" at 10
test "a loop":
  tap "hum"
  clock +5000
  expect sound has "assets/hum.wav" at 0
  expect sound missing "assets/hum.wav" by end
  tap "quiet"
  expect sound has "assets/hum.wav" ends 5000 by stop
test "a timer":
  tap "beats"
  clock +450
  expect sound has "assets/hum.wav" at 200 ends 250
  expect sound has "assets/hum.wav" at 400 ends 450
  expect sound missing "assets/hum.wav" at 450
  reload
  expect sound missing "assets/hum.wav"
"#);
    assert_eq!(out.text, "8 tests, 0 failed", "{:#?}", out.findings);
}

#[test]
fn a_failed_sound_check_says_what_played() {
    let out = run(r#"test "another gain":
  tap "hit"
  expect sound has "assets/kick.wav" gain 1
test "silence":
  expect sound has "assets/kick.wav"
test "a sound":
  tap "hum"
  expect sound missing "assets/hum.wav"
test "a wrong path":
  expect sound missing "assets/kik.wav"
"#);
    assert_eq!(out.text, "4 tests, 4 failed");
    let told: Vec<_> = out.findings.iter().map(|f| f.message.as_str()).collect();
    for (told, want) in told.iter().zip([
        r#"expected a matching sound "assets/kick.wav", and the app played it at 0 gain 0.5 playbackRate 1 pan 0 ends 100 by end"#,
        r#"expected a matching sound "assets/kick.wav", and the app did not play it"#,
        r#"expected no matching sound "assets/hum.wav", and the app played it at 0 gain 1 playbackRate 1 pan 0 without an end"#,
        r#"the app does not declare the sound "assets/kik.wav". It declares assets/kick.wav, assets/hum.wav"#,
    ]) {
        assert!(told.ends_with(want), "{told}");
    }
}

#[test]
fn a_test_refuses_to_judge_the_sounds_of_a_sequence() {
    let app = r#"sound "assets/kick.wav"
type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
component App:
  state playing = false
  derive tracks = [Track(beats=1, loops=0, offset=0, output="", steps=[Step(beat=0, src="assets/kick.wav", gain=1, group="", note=76, velocity=127, channel=9, duration=0.1, haptic="")])]
  action toggle:
    playing = !playing
  sequence click when playing:
    play(tracks, bpm=120, from=0, countIn=[])
  view:
    button "Start" press=toggle testId="start"
"#;
    let tests = r#"test "beats":
  tap "start"
  expect sound missing "assets/kick.wav"
"#;
    let out = run_app(app, tests);
    let told = &out.findings[0].message;
    assert!(told.contains("a test plays no `sequence`"), "{told}");
}
