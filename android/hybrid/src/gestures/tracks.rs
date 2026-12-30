//! What a box plays, for `motion("id", then=action)` (LLP 1172.012 E13).
use super::{HybridGestureSession, STYLE_PROPERTIES};
use std::fmt::Write;

fn ended(over: bool) -> &'static str {
    if over {
        " ended"
    } else {
        ""
    }
}

impl HybridGestureSession {
    /// The motions of `node` at `now` that end by themselves, one to a line: a property and its
    /// target, or the name of an animation. One that has come to its end is there too, with
    /// ` ended` after it. `starting` is the row of keyframes that the box takes up with its next
    /// frame, in place of those that it has.
    pub fn tracks(&mut self, node: u64, now: f64, starting: Option<&str>) -> String {
        if now > self.engine.now() {
            let _ = self.engine.advance(now);
        }
        let mut out = String::new();
        for (i, &property) in STYLE_PROPERTIES.iter().enumerate() {
            let Some(to) = self.engine.target(node, property) else {
                continue;
            };
            let ended = ended(!self.engine.is_active(node, property));
            let _ = writeln!(out, "{i} {} {} {} {}{ended}", to.x, to.y, to.z, to.w);
        }
        self.write_animations(&mut out, node, starting);
        out
    }

    #[cfg(any(test, exact_android_keyframes))]
    fn write_animations(&self, out: &mut String, node: u64, starting: Option<&str>) {
        let now = self.engine.sample_time();
        let plays = self.engine.animation_plays(node);
        // Whether it has ended, unless it cannot end by itself.
        let over = |play: &exact_motion::AnimationPlay| {
            let end = play.end_at(now);
            (play.hold.is_none() && end.is_finite()).then_some(end <= now)
        };
        let Some(wire) = starting else {
            for play in plays {
                if let Some(over) = over(play) {
                    let _ = writeln!(out, "@{}{}", play.animation.name, ended(over));
                }
            }
            return;
        };
        let Ok(motion) = crate::keyframes::wire::decode_base64_wire(wire) else {
            return;
        };
        if motion.timeline.is_some_and(|t| t.consumer != 0) {
            return;
        }
        for animation in motion.enter.iter().map(crate::keyframes::animation) {
            // An animation that the box already has goes on, or has ended.
            let over = match plays.iter().find(|p| p.animation.name == animation.name) {
                Some(play) => over(play),
                None => {
                    let end = animation.end_time();
                    (!animation.paused && end.is_finite()).then_some(end <= 0.)
                }
            };
            if let Some(over) = over {
                let _ = writeln!(out, "@{}{}", animation.name, ended(over));
            }
        }
    }

    #[cfg(not(any(test, exact_android_keyframes)))]
    fn write_animations(&self, _: &mut String, _: u64, _: Option<&str>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframes::wire::{encode_base64_motion, WireAnim, WireEasing, WireStop};
    use exact_motion::Property;

    fn row(names: &[(&str, bool, bool)]) -> String {
        let stop = WireStop {
            offset: 1.,
            easing: None,
            opacity: Some(0.),
            translate: None,
            scale: None,
            rotate: None,
            background: None,
        };
        let enter: Vec<_> = names
            .iter()
            .map(|&(name, infinite, paused)| WireAnim {
                name: name.into(),
                duration_ms: 200.,
                delay_ms: 100.,
                iterations: 1.,
                infinite,
                paused,
                direction: 0,
                fill_mode: 0,
                easing: WireEasing::Linear,
                transforms: Vec::new(),
                transform_stops: 0,
                stops: vec![stop.clone()],
            })
            .collect();
        encode_base64_motion(&enter, &[], None).unwrap()
    }

    #[test]
    fn a_transition_is_a_track_until_it_ends_and_a_new_target_is_another() {
        let mut session = HybridGestureSession::new(8.);
        let mut fade = |session: &mut HybridGestureSession, to: f64, curve: i32, now: f64| {
            let row = [to, 0., 0., 0.];
            let set = session.set_style(
                2,
                Property::Opacity,
                row,
                (0., 0.),
                curve,
                1.,
                0.,
                [0.; 4],
                now,
            );
            assert!(set);
        };
        fade(&mut session, 1., 0, 0.);
        assert_eq!(session.tracks(2, 0., None), "3 1 0 0 0 ended\n");
        fade(&mut session, 0., 0, 1.);
        assert_eq!(session.tracks(2, 1.5, None), "3 0 0 0 0\n");
        assert_eq!(session.tracks(3, 1.5, None), "");
        // Turned around half way.
        fade(&mut session, 1., 0, 1.5);
        assert_eq!(session.tracks(2, 1.6, None), "3 1 0 0 0\n");
        assert_eq!(session.tracks(2, 2.6, None), "3 1 0 0 0 ended\n");
        // Without time it is at its value at once.
        fade(&mut session, 0., -1, 3.);
        assert_eq!(session.tracks(2, 3., None), "3 0 0 0 0 ended\n");
    }

    /// As on Linux, a new value that a finger keeps from showing is not at its end.
    #[test]
    fn a_change_under_a_finger_ends_after_the_finger_lets_go() {
        let mut session = HybridGestureSession::new(8.);
        let mut set = |session: &mut HybridGestureSession, x: f64, now: f64| {
            let row = [x, 0., 0., 0.];
            assert!(session.set_style(
                2,
                Property::Translate,
                row,
                (0., 0.),
                0,
                1.,
                0.,
                [0.; 4],
                now
            ));
        };
        set(&mut session, 0., 0.);
        let hold = (session.engine)
            .begin_hold(2, Property::Translate, 1., None)
            .unwrap()
            .unwrap();
        set(&mut session, 240., 1.1);
        assert_eq!(session.tracks(2, 9., None), "0 240 0 0 0\n");
        assert!(session
            .engine
            .end_hold(hold.token, 9., exact_motion::HoldEnd::Cancel)
            .is_ok());
        assert_eq!(session.tracks(2, 60., None), "0 240 0 0 0 ended\n");
    }

    #[test]
    fn only_an_animation_that_ends_by_itself_is_a_track() {
        let mut session = HybridGestureSession::new(8.);
        let wire = row(&[
            ("enter", false, false),
            ("spin", true, false),
            ("wait", false, true),
        ]);
        // The box starts them with its next frame.
        assert_eq!(session.tracks(2, 0., Some(&wire)), "@enter\n");
        assert!(session.play_keyframes(2, &wire, 0., false).is_some());
        assert_eq!(session.tracks(2, 0.25, None), "@enter\n");
        // The next row keeps one animation, and has one more that is yet to start.
        let next = row(&[("enter", false, false), ("leave", false, false)]);
        assert_eq!(session.tracks(2, 0.25, Some(&next)), "@enter\n@leave\n");
        assert_eq!(session.tracks(2, 0.31, None), "@enter ended\n");
        assert_eq!(
            session.tracks(2, 0.31, Some(&next)),
            "@enter ended\n@leave\n"
        );
        assert_eq!(session.tracks(2, 0.31, Some("")), "");
    }
}
