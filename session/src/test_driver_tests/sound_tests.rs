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
  action drift:
    setSounds(pan=0.5, playbackRate=2, ramp=40)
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
      button "Drift" press=drift testId="drift"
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
test "a clip that runs out during its glide":
  tap "later"
  clock +125
  tap "drift"
  expect sound has "assets/kick.wav" at 50 gain 1 pan 0.5 playbackRate 2 ends 145 by end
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
    assert_eq!(out.text, "9 tests, 0 failed", "{:#?}", out.findings);
}

#[test]
fn a_sound_check_fails_for_another_sound_and_refuses_an_unknown_path() {
    let out = run(r#"test "another gain":
  tap "hit"
  expect sound has "assets/kick.wav" gain 1
test "a wrong path":
  expect sound missing "assets/kik.wav"
"#);
    assert_eq!(out.text, "2 tests, 2 failed");
    let told: Vec<_> = out.findings.iter().map(|f| f.message.as_str()).collect();
    assert!(
        told[0].contains(r#"expected sound has "assets/kick.wav" gain 1"#),
        "{told:?}"
    );
    assert!(
        told[1].contains(r#"the app does not declare the sound "assets/kik.wav""#),
        "{told:?}"
    );
}

/// A player drops a sound beyond its limit, and the app goes on.
#[test]
fn a_dropped_sound_does_not_fail_the_step_that_plays_it() {
    let calls = "    playSound(\"assets/kick.wav\")\n".repeat(33);
    let app = format!(
        "sound \"assets/kick.wav\"\ncomponent App:\n  action hits:\n{calls}  view:\n    button \"Hits\" press=hits testId=\"hits\"\n"
    );
    let out = run_app(
        &app,
        "test \"hits\":\n  tap \"hits\"\n  expect sound has \"assets/kick.wav\" at 0\n",
    );
    assert_eq!(out.text, "1 tests, 0 failed", "{:#?}", out.findings);
}

/// Only an app with a sequence is refused `share`.
#[test]
fn an_app_that_plays_a_sound_can_share_in_a_test() {
    let app = r#"sound "assets/kick.wav"
component App:
  action both:
    playSound("assets/kick.wav")
    share(text="beat")
  view:
    button "Both" press=both testId="both"
"#;
    let out = run_app(
        app,
        "test \"both\":\n  tap \"both\"\n  expect sound has \"assets/kick.wav\" at 0\n",
    );
    assert_eq!(out.text, "1 tests, 0 failed", "{:#?}", out.findings);
}

/// The record reads a voice after the turn, when later commands have changed it too.
#[test]
fn a_change_and_an_end_in_one_turn_keep_the_reason_of_the_end() {
    let app = r#"sound "assets/kick.wav"
component App:
  action hit:
    playSound("assets/kick.wav", group="drums")
  action hum:
    playSound("assets/kick.wav", loop=true)
  action later:
    playSound("assets/kick.wav", at=performanceNow() + 50, group="drums")
  action softenThenCut:
    setSounds(gain=0.5)
    playSound("assets/kick.wav", at=performanceNow() + 50, group="drums")
  action fastThenCut:
    setSounds(playbackRate=4, ramp=0)
    playSound("assets/kick.wav", at=performanceNow() + 50, group="drums")
  action cutThenFast:
    playSound("assets/kick.wav", at=performanceNow() + 50, group="drums")
    setSounds(playbackRate=4, ramp=0)
  action slowThenStop:
    setSounds(playbackRate=0.5, ramp=0)
    stopSounds()
  action slow:
    setSounds(playbackRate=0.5, ramp=0)
  view:
    column:
      button "Hit" press=hit testId="hit"
      button "Hum" press=hum testId="hum"
      button "Later" press=later testId="later"
      button "Soften" press=softenThenCut testId="soften-cut"
      button "Fast" press=fastThenCut testId="fast-cut"
      button "Cut" press=cutThenFast testId="cut-fast"
      button "Stop" press=slowThenStop testId="slow-stop"
      button "Slow" press=slow testId="slow"
"#;
    let out = run_app(
        app,
        r#"test "a cut after a change":
  tap "hit"
  tap "soften-cut"
  expect sound has "assets/kick.wav" at 0 gain 0.5 ends 50 by group
test "a cut at the start of a waiting sound":
  tap "later"
  tap "soften-cut"
  expect sound has "assets/kick.wav" at 50 gain 0.5 ends 50 by cut
test "a sound that runs out before the cut":
  tap "hit"
  tap "fast-cut"
  expect sound has "assets/kick.wav" at 0 ends 25 by end
  expect sound has "assets/kick.wav" at 50 playbackRate 1 ends 150 by end
test "a change after the cut":
  tap "hit"
  tap "cut-fast"
  expect sound has "assets/kick.wav" at 0 ends 25 by end
  expect sound has "assets/kick.wav" at 50 playbackRate 4 ends 75 by end
test "a stop after a change":
  tap "hit"
  clock +20
  tap "slow-stop"
  expect sound has "assets/kick.wav" at 0 ends 20 by stop
test "a slower sound is still cut":
  tap "hit"
  tap "later"
  tap "slow"
  expect sound has "assets/kick.wav" at 0 ends 50 by group
  expect sound has "assets/kick.wav" at 50 ends 250 by end
test "a slower loop":
  tap "hum"
  tap "slow"
  expect sound has "assets/kick.wav" at 0 playbackRate 0.5
  expect sound missing "assets/kick.wav" by end
"#,
    );
    assert_eq!(out.text, "7 tests, 0 failed", "{:#?}", out.findings);
}
