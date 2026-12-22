//! One bus of a stream is heard alone by a second mixer that plays the same commands
//! with the sounds of each other bus on a muted bus of its own ([`Mixer`], "One bus
//! alone"): the samples are those the bus adds to the full mix, and each sound starts
//! and ends where it does there. Each `seeded_` test gets one step wrong and requires
//! the check to refuse it.

#[macro_use]
mod common;

use common::*;
use exact_game_audio::*;
use exact_game_core::{CueKey, Tick, Track};
use std::ops::Range;

const TICKS: u64 = 48;
/// When the hum voice leaves the music bus for the effects bus, and when it returns.
const CROSSED: Range<u64> = 30..37;

#[derive(Clone, Copy, PartialEq)]
enum Wrong {
    /// The other buses are left at unity.
    Unmuted,
    /// The other buses are muted as the game's history begins, not before it.
    MutedLate,
    /// Sounds on the master bus stay there.
    MasterStays,
    /// The other buses share one muted bus.
    Shared,
}

/// A charge that loops every 18 ticks, an impact, a filtered hiss, and a low hum,
/// which is `hum` times full scale.
fn bank(hum: f32) -> Audio {
    let wave = |frames: u32, step: f32, peak: f32| {
        let frame = |i| {
            let x = (i as f32 * step).sin() * peak * 32_767.0;
            [x as i16, (x * -0.6) as i16]
        };
        Source::Samples(Samples::stereo(
            RATE,
            (0..frames).flat_map(frame).collect::<Vec<_>>(),
        ))
    };
    let hiss = Noise {
        seconds: 0.2,
        envelope: Envelope::default(),
    };
    Audio::new()
        .bus("music")
        .bus("effects")
        .sound("charge", wave(14_400, 0.041, 0.6))
        .sound("impact", wave(7_000, 0.102, 0.9))
        .sound("hiss", Source::Noise(hiss))
        .filter("hiss", Filter::low_pass(2_000.0))
        .sound("hum", wave(9_600, 0.0065, hum))
}

/// The charge stops where it wraps as the impact starts. The hum's gain falls, and
/// before that ramp is done the hum crosses the master bus to the effects bus. Both
/// buses change gain, and more one-shots start at tick 46 than there are slots, the
/// last of them on the master bus.
fn fight() -> Batch {
    let at = |tick, kind| AudioCommand::at(Tick(tick), kind);
    let voice = |name, bus, gain| VoiceState {
        sound: SoundId::named(name),
        bus,
        gain: Track::constant(gain),
        pitch: Track::constant(1.0),
        place: None,
    };
    let play = |tick, n, name, bus, gain| {
        let (kind, source) = (PLAY.id, None);
        let key = CueKey {
            tick: Tick(tick),
            kind,
            source,
            n,
        };
        let play = Play {
            sound: SoundId::named(name),
            bus,
            gain: Gain::new(gain),
            pitch: Pitch::new(1.13),
            place: None,
        };
        at(tick, AudioKind::Play { key, play })
    };
    let gain = |bus, gain| AudioKind::BusGain {
        bus,
        gain: Gain::new(gain),
    };
    let (charge, hum) = (VoiceKey::Instance(1), VoiceKey::Instance(2));
    let moved = |tick, offset, bus, gain| AudioCommand {
        at: Tick(tick),
        offset,
        kind: AudioKind::Change {
            key: hum,
            voice: voice("hum", bus, gain),
        },
    };
    let start = |key, voice| AudioKind::Start { key, voice };
    let mut commands = vec![
        at(0, start(charge, voice("charge", EFFECTS, 0.8))),
        at(0, start(hum, voice("hum", MUSIC, 0.8))),
        at(5, gain(EFFECTS, 0.5)),
        at(9, gain(MUSIC, 1.5)),
        at(18, AudioKind::Stop { key: charge }),
        play(18, 0, "impact", EFFECTS, 0.7),
        play(20, 0, "hiss", EFFECTS, 0.3),
        play(22, 0, "hum", BusId::MASTER, 0.4),
        moved(CROSSED.start, 0, MUSIC, 0.2),
        moved(CROSSED.start, 300, BusId::MASTER, 0.2),
        moved(CROSSED.start, 500, EFFECTS, 0.2),
        moved(CROSSED.end, 0, MUSIC, 0.8),
    ];
    commands.extend((0..300).map(|n| match n % 3 {
        0 => play(46, n, "impact", EFFECTS, 0.01),
        1 => play(46, n, "hum", MUSIC, 0.01),
        _ => play(46, n, "hum", BusId::MASTER, 0.01),
    }));
    Stream::begin(1, Tick(0), RATE, HZ).batch(commands)
}

/// A mixer that plays `batch` and is heard on `bus` alone.
fn alone(bus: BusId, batch: &Batch, wrong: Option<Wrong>) -> Mixer {
    let bank = bank(0.7);
    let others = bank.buses().filter(|(other, _)| *other != bus);
    let others: Vec<_> = (others.map(|(other, name)| (other, format!("muted {name}")))).collect();
    let with_muted = (others.iter()).fold(bank.clone(), |bank, (_, name)| bank.bus(name));
    let mut mixer = Mixer::new(RATE, &with_muted);
    let gain = match wrong {
        Some(Wrong::Unmuted) => Gain::UNITY,
        _ => Gain::ZERO,
    };
    let mutes = others.iter().map(|(_, name)| {
        let bus = BusId::named(name);
        AudioCommand::at(Tick(0), AudioKind::BusGain { bus, gain })
    });
    let mut before = Stream::begin(0, Tick(0), RATE, HZ);
    let mut only = batch.clone();
    if wrong == Some(Wrong::MutedLate) {
        only.commands.splice(1..1, mutes);
    } else {
        mixer.push(&before.batch(mutes)).unwrap();
        rendered(&mut mixer, 0..1).unwrap();
    }
    for command in &mut only.commands {
        let on = match &mut command.kind {
            AudioKind::Play { play, .. } => &mut play.bus,
            AudioKind::Start { voice, .. } | AudioKind::Change { voice, .. } => &mut voice.bus,
            _ => continue,
        };
        if *on == BusId::MASTER && wrong == Some(Wrong::MasterStays) {
            continue;
        }
        if let Some((_, name)) = others.iter().find(|(other, _)| other == on) {
            *on = match wrong {
                Some(Wrong::Shared) => BusId::named(&others[0].1),
                _ => BusId::named(name),
            };
        }
    }
    mixer.push(&only).unwrap();
    mixer
}

fn unclamped(mixer: &mut Mixer, ticks: Range<u64>) -> Rendered {
    let mut out = Rendered::default();
    let ticks = Tick(ticks.start)..Tick(ticks.end);
    mixer.render_unclamped(ticks, HZ, &mut out).unwrap();
    out
}

fn full(hum: f32, batch: &Batch) -> Rendered {
    let mut mixer = Mixer::new(RATE, &bank(hum));
    mixer.push(batch).unwrap();
    unclamped(&mut mixer, 0..TICKS)
}

fn heard_alone(wrong: Option<Wrong>) -> Check {
    let batch = fight();
    let mix = full(0.7, &batch);
    ensure!(!mix.dropped.is_empty(), "no start was dropped");
    // The mixer meters each bus of the full mix, so its levels say what was heard.
    for bus in [EFFECTS, MUSIC] {
        let one = unclamped(&mut alone(bus, &batch, wrong), 0..TICKS);
        let differs = (one.master().iter().zip(mix.bus(bus))).position(|(a, b)| a != b);
        ensure!(
            differs.is_none(),
            "the levels differ from the bus's at tick {differs:?}"
        );
        let times = |r: &Rendered| -> Vec<_> {
            let time = |s: &Span| (s.key, s.onset - r.first, s.end.map(|end| end - r.first));
            r.sounds.iter().map(time).collect()
        };
        ensure!(times(&one) == times(&mix), "the timelines differ");
        ensure!(one.dropped == mix.dropped, "the drops differ");
    }
    // With a silent hum, all else in the full mix is on the effects bus.
    let one = unclamped(&mut alone(EFFECTS, &batch, wrong), 0..TICKS);
    let control = full(0.0, &batch);
    ensure!(
        one.samples.len() == control.samples.len(),
        "the frame counts differ"
    );
    let pairs = one.samples.iter().zip(&control.samples).enumerate();
    let mut differs = pairs.filter(|(_, (a, b))| a.to_bits() != b.to_bits());
    let differs = differs.find(|(i, _)| !CROSSED.contains(&(*i as u64 / 2 / TICK)));
    ensure!(differs.is_none(), "a sample differs: {differs:?}");
    // Two parts joined where the charge wraps are the whole.
    let mut parts = alone(EFFECTS, &batch, wrong);
    let mut joined = unclamped(&mut parts, 0..18).samples;
    joined.extend(unclamped(&mut parts, 18..TICKS).samples);
    ensure!(joined == one.samples, "the joined parts differ");
    Ok(())
}

#[test]
fn a_bus_is_heard_alone_as_it_is_in_the_mix() {
    heard_alone(None).unwrap();
}

#[test]
fn seeded_other_buses_left_unmuted_are_refused() {
    refused(heard_alone(Some(Wrong::Unmuted)), "at tick Some(0)");
}

#[test]
fn seeded_other_buses_muted_in_the_games_history_are_refused() {
    refused(heard_alone(Some(Wrong::MutedLate)), "at tick Some(0)");
}

#[test]
fn seeded_sounds_left_on_the_master_bus_are_refused() {
    refused(heard_alone(Some(Wrong::MasterStays)), "at tick Some(22)");
}

#[test]
fn seeded_one_muted_bus_for_all_the_others_is_refused() {
    refused(heard_alone(Some(Wrong::Shared)), "at tick Some(30)");
}
