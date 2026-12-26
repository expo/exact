use super::*;
use crate::gestures::HybridGestureSession;
use exact_scene::motion::encode_base64_wire;

const BOX: u64 = 1 << 32 | 3;

fn stop(offset: f32, opacity: f32, scale: [f32; 2]) -> WireStop {
    WireStop {
        offset,
        easing: None,
        opacity: Some(opacity),
        translate: Some([100. * offset, 0., 50. * offset, 0.]),
        scale: Some(scale),
        rotate: Some(360. * offset),
        background: Some([u32::MAX; 2]),
    }
}

fn enter() -> WireAnim {
    WireAnim {
        name: "enter".into(),
        duration_ms: 200.,
        delay_ms: 100.,
        iterations: 1.,
        infinite: false,
        paused: false,
        direction: 0,
        fill_mode: 0,
        easing: WireEasing::Linear,
        stops: vec![stop(0., 0., [0.5, 1.]), stop(1., 1., [1., 1.])],
    }
}

/// A box at rest at 80 % opacity, 10 dp to the right.
fn rested() -> HybridGestureSession {
    let mut session = HybridGestureSession::new(8.);
    for (property, value) in [
        (Property::Scale, [1., 1., 0., 0.]),
        (Property::Opacity, [0.8, 0., 0., 0.]),
        (Property::Translate, [10., 0., 0., 0.]),
        (Property::Rotate, [0.; 4]),
    ] {
        assert!(session.set_style(BOX, property, value, (0., 0.), -1, 0., 0., [0.; 4], 0.));
    }
    session
}

fn play(session: &mut HybridGestureSession, list: &[WireAnim], now: f64, still: bool) {
    let wire = encode_base64_wire(list, &[]).unwrap();
    assert!(session.play_keyframes(BOX, &wire, now, still));
}

/// `[tx, tx_pct, scale, scale_y, turn, opacity]` at `now`, and whether the clock must go on.
fn shown(session: &mut HybridGestureSession, now: f64) -> ([f64; 6], bool) {
    let (at, active) = session.sample_transform(BOX, now);
    let values = [at[0], at[6], at[2], at[8], at[3], at[4]];
    (values.map(|v| (v * 1e4).round() / 1e4), active)
}

const REST: [f64; 6] = [10., 0., 1., 1., 0., 0.8];

#[test]
fn keyframes_wait_play_and_return_to_the_resting_styles() {
    let mut session = rested();
    play(&mut session, &[enter()], 0., false);
    assert_eq!(shown(&mut session, 0.05), (REST, true));
    let half = [50., 25., 0.75, 1., 180., 0.5];
    assert_eq!(shown(&mut session, 0.2), (half, true));
    assert_eq!(shown(&mut session, 0.4), (REST, false));
    // The same list again, as after another change of the box, starts nothing.
    play(&mut session, &[enter()], 0.5, false);
    assert_eq!(shown(&mut session, 0.6), (REST, false));
    // A list without the name forgets it, so it plays when it comes back.
    assert!(session.play_keyframes(BOX, "", 0.7, false));
    play(&mut session, &[enter()], 1., false);
    assert_eq!(shown(&mut session, 1.2), (half, true));
}

#[test]
fn fill_pause_and_an_endless_list_follow_css() {
    let end = [100., 50., 1., 1., 360., 1.];
    let mut session = rested();
    let both = WireAnim {
        fill_mode: 3,
        ..enter()
    };
    play(&mut session, std::slice::from_ref(&both), 0., false);
    assert_eq!(shown(&mut session, 0.).0, [0., 0., 0.5, 1., 0., 0.]);
    assert_eq!(shown(&mut session, 5.), (end, false));

    let mut session = rested();
    let endless = WireAnim {
        infinite: true,
        ..enter()
    };
    play(&mut session, std::slice::from_ref(&endless), 0., false);
    let quarter = shown(&mut session, 100.15);
    assert!(
        quarter.1 && (quarter.0[5] - 0.25).abs() < 1e-3,
        "{quarter:?}"
    );
    let paused = WireAnim {
        paused: true,
        ..endless.clone()
    };
    play(&mut session, &[paused], 100.15, false);
    assert_eq!(shown(&mut session, 200.), (quarter.0, false));

    // With system animations off, the ending list shows its last frame and the endless one nothing.
    let mut session = rested();
    play(&mut session, std::slice::from_ref(&both), 0., true);
    assert_eq!(shown(&mut session, 0.), (end, false));
    // Back on, the one that ended does not play again.
    play(&mut session, &[both], 5., false);
    assert_eq!(shown(&mut session, 5.), (end, false));
    play(&mut session, std::slice::from_ref(&endless), 5., true);
    assert_eq!(shown(&mut session, 5.), (REST, false));
    play(&mut session, &[endless], 9., false);
    assert_eq!(shown(&mut session, 9.2).0[5], 0.5);
}

#[test]
fn a_missing_end_takes_both_resting_factors() {
    let grow = || {
        let mut wire = enter();
        wire.delay_ms = 0.;
        wire.stops.remove(0);
        wire
    };
    let mut session = rested();
    let rest = [0.4, 0., 0., 0.];
    assert!(session.set_style(
        BOX,
        Property::Scale,
        rest,
        (0., 0.),
        -1,
        0.,
        0.,
        [0.; 4],
        0.
    ));
    play(&mut session, &[grow()], 0., false);
    assert_eq!(shown(&mut session, 0.).0[2..4], [0.4, 0.]);
    assert_eq!(shown(&mut session, 0.1).0[2..4], [0.7, 0.5]);
    // A box that never had a scale is at its natural size on both axes.
    let mut session = HybridGestureSession::new(8.);
    play(&mut session, &[grow()], 0., false);
    assert_eq!(shown(&mut session, 0.1).0[2..4], [1., 1.]);
}

#[test]
fn a_running_transition_shows_over_the_keyframes() {
    let mut session = rested();
    play(
        &mut session,
        &[WireAnim {
            infinite: true,
            delay_ms: 0.,
            ..enter()
        }],
        0.,
        false,
    );
    let fade = [0., 0., 0., 0.];
    assert!(session.set_style(
        BOX,
        Property::Opacity,
        fade,
        (0., 0.),
        0,
        0.1,
        0.,
        [0.; 4],
        0.
    ));
    assert_eq!(shown(&mut session, 0.05).0[5], 0.4);
    assert_eq!(shown(&mut session, 0.15).0[5], 0.75);
}

#[test]
fn a_broken_row_is_refused() {
    assert!(!rested().play_keyframes(BOX, "AAAA", 0., false));
}

#[cfg(all(exact_native, exact_android_canvas, exact_android_keyframes))]
#[test]
fn the_canvas_gets_the_keyframes_with_the_resting_styles_and_then_without() {
    use exact_engine_api::{SafeAreaInsets, Viewport};
    let plan = contract::compile(
        r#"keyframes enter:
  from opacity=0 translate="0px 24px"
  to opacity=1 translate="0px 0px"
component App:
  state on = true
  action stop:
    on = false
  view:
    column:
      button "Stop" press=stop
      column opacity=0.5 translate="4px 0px" animation=(on ? "enter 300ms ease-out both" : "none") width=80 height=40
      column animation="enter 1s" width=80 height=40
"#,
    )
    .unwrap()
    .encode();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    let insets = SafeAreaInsets::default();
    let mut session =
        crate::Session::boot(&plan, 1, viewport, insets, crate::FixedMeasure).unwrap();
    let rows = |bytes: &[u8]| {
        let mut at = bytes.windows(4).position(|w| w == b"MOTN").unwrap() + 4;
        let mut take = |n: usize| {
            at += n;
            &bytes[at - n..at]
        };
        let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
        let count = word(take(4));
        let rows = (0..count).map(|_| {
            take(16);
            let tx = f32::from_bits(word(take(4)));
            take(12);
            let flags = word(take(4));
            // The slot of the scale timing, the percentages and the angle.
            take(24 + 8 + 4);
            assert_eq!(flags & !128, 16 | 32 | 256);
            let wire = (flags & 128 != 0).then(|| {
                let len = word(take(4)) as usize;
                let motion = exact_scene::motion::decode_base64_wire(
                    std::str::from_utf8(take(len)).unwrap(),
                )
                .unwrap();
                (motion.enter[0].duration_ms, motion.enter[0].stops.len())
            });
            (tx, wire)
        });
        rows.collect::<Vec<_>>()
    };
    let first = rows(&session.take_and_acknowledge_delta().unwrap());
    assert_eq!(first, [(4., Some((300., 2))), (0., Some((1000., 2)))]);

    let snap = session.snapshot();
    let button = (snap.all_reading_order().into_iter())
        .map(|key| snap.item(key).unwrap().node)
        .find(|node| node.flags & exact_scene::flag::PRESSABLE != 0)
        .unwrap();
    assert!(session.press(snap.header.revision, button.node, button.generation, 100));
    let bytes = session.take_and_acknowledge_delta().unwrap();
    let start = bytes.windows(4).position(|w| w == b"MOTN").unwrap();
    let word = |i| u32::from_le_bytes(bytes[start + i..start + i + 4].try_into().unwrap());
    // One row, with the static translation and no keyframes.
    assert_eq!((word(4), f32::from_bits(word(24)), word(40)), (1, 4., 0));
}

#[cfg(all(exact_native, exact_android_canvas, exact_android_keyframes))]
#[test]
fn keyframes_that_start_as_a_box_moves_reach_the_canvas() {
    use exact_engine_api::{SafeAreaInsets, Viewport};
    let plan = contract::compile(
        r#"keyframes enter:
  from opacity=0
  to opacity=1
component App:
  state step = 0
  action next:
    step = step + 1
  view:
    column width=390 height=800 position="relative":
      button "Next" press=next width=80 height=40
      column position="absolute" left=(step * 10) top=80 width=80 height=40 background-color="red" animation=(step > 2 ? "enter 1s" : "none")
"#,
    )
    .unwrap()
    .encode();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    let insets = SafeAreaInsets::default();
    let mut session =
        crate::Session::boot(&plan, 1, viewport, insets, crate::FixedMeasure).unwrap();
    session.take_and_acknowledge_delta().unwrap();
    let mut tags = Vec::new();
    let mut last = Vec::new();
    for at in [100, 200, 300] {
        let snap = session.snapshot();
        let button = (snap.all_reading_order().into_iter())
            .map(|key| snap.item(key).unwrap().node)
            .find(|node| node.flags & exact_scene::flag::PRESSABLE != 0)
            .unwrap();
        assert!(session.press(snap.header.revision, button.node, button.generation, at));
        last = session.take_and_acknowledge_delta().unwrap();
        tags.push(last[12]);
    }
    // The second move is a packed frame of positions, which has no room for a motion row.
    assert_eq!(tags, [0, 2, 0]);
    assert!(last.windows(4).any(|w| w == b"MOTN"));
}
