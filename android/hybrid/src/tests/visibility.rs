use super::*;

#[test]
fn bound_visibility_covers_the_panel_without_reflow() {
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    for word in ["hidden", "collapse"] {
        let plan = contract::compile(&format!(
            r#"component Drawer:
  state open = true
  action toggle:
    open = !open
  view:
    column:
      button "Menu" press=toggle
      column height=80 visibility=(open ? "visible" : "{word}"):
        button "Settings" press=toggle
"#,
        ))
        .unwrap()
        .encode();
        let mut session =
            Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure).unwrap();
        for (now, hidden) in [(10, false), (20, true), (30, false)] {
            assert!(!session.take_and_acknowledge_delta().unwrap().is_empty());
            let scene = session.snapshot();
            let root = scene.item(session.roots()[0]).unwrap();
            let panel = scene.item(root.children[1]).unwrap();
            let (geom, _, _) = session.node_sent_geom(root.children[1], &panel.node, None);
            assert_eq!(geom.h_bits, 80f32.to_bits());
            assert_eq!(geom.wire_flags & FLAG_COVERED != 0, hidden);
            let revision = scene.header.revision;
            let id = panel.children[0];
            let generation = scene.item(id).unwrap().node.generation;
            let menu = root.children[0];
            let menu_generation = scene.item(menu).unwrap().node.generation;
            assert_eq!(scene.inert(id), hidden);
            if hidden {
                assert!(!session.press(revision, id, generation, now - 1));
            }
            assert!(session.press(revision, menu, menu_generation, now));
            if now == 10 {
                // A second tap on the old frame must not reopen the panel.
                session.press(revision, id, generation, now + 1);
            }
        }
    }
}

#[test]
fn dynamic_visibility_refuses_independent_and_native_children() {
    let drawer = r#"component Drawer:
  state open = true
  view:
    column visibility=(open ? "visible" : "hidden"):
      text "Settings" visibility="visible"
"#;
    let fade = r#"keyframes hide:
  from visibility="visible"
  to visibility="hidden"
component App:
  view:
    column animation="hide 600ms both":
      input aria-label="Name"
"#;
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    for (source, repair) in [(drawer, "unset"), (fade, "Move the input")] {
        let plan = contract::compile(source).unwrap().encode();
        let error = Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure)
            .err()
            .unwrap();
        assert!(error.contains(repair), "{error}");
    }
}

#[test]
#[cfg(all(exact_native, exact_transforms))]
fn visibility_keeps_the_slide_and_cancels_a_pending_hide() {
    use exact_scene::Transform;
    let task = r#"  state hidden = false
  task closing when !open:
    after(600, hide)
  action hide:
    hidden = true
  action toggle:
    open = !open
    hidden = false"#;
    let toggle = r#"  action toggle:
    open = !open"#;
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    let cases = [
        (task, r#""translate 600ms, visibility 0s""#, None),
        (
            task,
            r#""translate 600ms, visibility 600ms, visibility 0s""#,
            Some(400),
        ),
        #[cfg(exact_android_canvas)]
        (toggle, r#""all 600ms""#, None),
        #[cfg(exact_android_canvas)]
        (
            toggle,
            r#"(open ? "NONE" : "translate 600ms, visibility 0s 600ms")"#,
            Some(400),
        ),
        #[cfg(exact_android_canvas)]
        (toggle, r#""translate 600ms, visibility 600ms""#, None),
    ];
    let closing = r#"(open ? "translate 600ms" : "translate 600ms, visibility 0s 600ms")"#;
    let drawer = [None, Some(400), Some(699)].map(|at| (toggle, closing, at));
    for (actions, list, reverse) in cases
        .into_iter()
        .chain(drawer.into_iter().filter(|_| cfg!(exact_android_canvas)))
    {
        let show = if actions == task { "!hidden" } else { "open" };
        let plan = contract::compile(&format!(r#"component Drawer:
  state open = true
{actions}
  view:
    column gap=12:
      button "Menu" press=toggle
      column(width="15rem", visibility=({show} ? "visible" : "hidden"), translate=(open ? "0 0" : "100px 0"), transition={list}):
        button "Settings" press=toggle
"#)).unwrap().encode();
        let mut session =
            Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure).unwrap();
        session.set_test_clock_ms(100.);
        session.take_and_acknowledge_delta().unwrap();
        let scene = session.snapshot();
        let root = scene.item(session.roots()[0]).unwrap();
        let menu = root.children[0];
        let panel = root.children[1];
        let settings = scene.item(panel).unwrap().children[0];
        assert!(session.press(
            scene.header.revision,
            menu,
            scene.item(menu).unwrap().node.generation,
            100
        ));
        session.take_and_acknowledge_delta().unwrap();
        let due = session.next_deadline().unwrap();
        assert_eq!(due.at_ms, 700.);
        let scene = session.snapshot();
        let (transform, _) = scene.row::<Transform>(panel).unwrap();
        assert_eq!(transform.translate_timing.duration, 0.6);
        if let Some(at) = reverse {
            session.set_test_clock_ms(at as f64);
            let scene = session.snapshot();
            assert!(session.press(
                scene.header.revision,
                settings,
                scene.item(settings).unwrap().node.generation,
                at
            ));
            session.take_and_acknowledge_delta().unwrap();
            assert!(session.next_deadline().is_none());
        }
        for now in [699, 700] {
            session.set_test_clock_ms(now as f64);
            let hidden = now == 700 && reverse.is_none();
            let outcome = session.wake_deadline(due.token, now);
            assert_eq!(
                outcome,
                if hidden {
                    WakeOutcome::Ran
                } else {
                    WakeOutcome::Ignored
                }
            );
            if hidden {
                assert!(!session.take_and_acknowledge_delta().unwrap().is_empty());
            }
            let scene = session.snapshot();
            let (geom, _, _) =
                session.node_sent_geom(panel, &scene.item(panel).unwrap().node, None);
            assert_eq!(geom.wire_flags & FLAG_COVERED != 0, hidden);
            assert_eq!(scene.inert(settings), hidden);
            if now == 700 {
                assert_eq!(
                    session.press(
                        scene.header.revision,
                        settings,
                        scene.item(settings).unwrap().node.generation,
                        now
                    ),
                    !hidden
                );
            }
        }
    }
}

#[test]
#[cfg(all(exact_native, exact_android_canvas, exact_transforms))]
fn reduced_motion_finishes_a_drawer_hide() {
    let plan = contract::compile(r#"component Drawer:
  state open = true
  action toggle:
    open = !open
  view:
    column:
      button "Menu" press=toggle
      column visibility=(open ? "visible" : "hidden") translate=(open ? "0 0" : "100px 0") transition="translate 600ms, visibility 0s 600ms":
        button "Settings" press=toggle
"#).unwrap().encode();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    for pending in [false, true] {
        let mut session = Session::boot_with_inputs(
            &plan,
            1,
            viewport,
            Default::default(),
            FixedMeasure,
            crate::BootInputs {
                reduced_motion: !pending,
                ..Default::default()
            },
        )
        .unwrap();
        session.set_test_clock_ms(100.);
        session.take_and_acknowledge_delta().unwrap();
        let scene = session.snapshot();
        let root = scene.item(session.roots()[0]).unwrap();
        let menu = root.children[0];
        let panel = root.children[1];
        let settings = scene.item(panel).unwrap().children[0];
        assert!(session.press(
            scene.header.revision,
            menu,
            scene.item(menu).unwrap().node.generation,
            100
        ));
        if pending {
            session.take_and_acknowledge_delta().unwrap();
            assert_eq!(session.next_deadline().unwrap().at_ms, 700.);
            session.set_test_clock_ms(400.);
            assert!(session.set_reduced_motion(true, 400));
        }
        session.take_and_acknowledge_delta().unwrap();
        assert!(session.next_deadline().is_none(), "pending={pending}");
        let scene = session.snapshot();
        let (geom, _, _) = session.node_sent_geom(panel, &scene.item(panel).unwrap().node, None);
        assert_ne!(geom.wire_flags & FLAG_COVERED, 0);
        assert!(scene.inert(settings));
    }
}

#[test]
#[cfg(all(exact_native, exact_android_canvas, exact_transforms))]
fn visibility_keyframes_cover_the_panel_at_the_end_of_the_fade() {
    let plan = contract::compile(
        r#"keyframes fadeAway:
  from opacity=1 visibility="visible"
  to opacity=0 visibility="hidden"
keyframes hide:
  from visibility="visible"
  to visibility="hidden"

component App:
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    column:
      column animation="fadeAway 600ms both":
        button "Tooltip" press=tap
      button "Later" animation="hide 600ms 100ms both" press=tap
      text taps
"#,
    )
    .unwrap()
    .encode();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    for reduced in [false, true] {
        let mut session = Session::boot_with_inputs(
            &plan,
            1,
            viewport,
            Default::default(),
            FixedMeasure,
            crate::BootInputs {
                reduced_motion: reduced,
                ..Default::default()
            },
        )
        .unwrap();
        session.set_test_clock_ms(0.);
        session.take_and_acknowledge_delta().unwrap();
        let scene = session.snapshot();
        let root = scene.item(session.roots()[0]).unwrap();
        let panel = root.children[0];
        let tip = scene.item(panel).unwrap().children[0];
        let later = root.children[1];
        for now in [0, 99, 100, 101, 599, 600, 699, 700] {
            session.set_test_clock_ms(now as f64);
            session.run_due(now);
            let delta = session.take_and_acknowledge_delta();
            assert_eq!(delta.is_some(), !reduced && matches!(now, 600 | 700));
            for (owner, button, end) in [(panel, tip, 600), (later, later, 700)] {
                let scene = session.snapshot();
                let visible = !reduced && now < end;
                let (geom, _, _) =
                    session.node_sent_geom(owner, &scene.item(owner).unwrap().node, None);
                assert_eq!(geom.wire_flags & FLAG_COVERED == 0, visible, "{now}");
                assert_eq!(scene.inert(button), !visible, "{now}");
                if now + 1 == end || now == end {
                    let revision = scene.header.revision;
                    let generation = scene.item(button).unwrap().node.generation;
                    assert_eq!(
                        session.press(revision, button, generation, now),
                        visible,
                        "{now}"
                    );
                    assert_eq!(session.take_and_acknowledge_delta().is_some(), visible);
                }
            }
        }
        assert!(session.next_deadline().is_none());
    }
}

#[test]
#[cfg(all(exact_native, exact_android_canvas, exact_transforms))]
fn visibility_keyframes_restart_on_remount_and_finish_on_reduced_motion() {
    let plan = contract::compile(
        r#"keyframes fadeAway:
  from opacity=1 visibility="visible"
  to opacity=0 visibility="hidden"

component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle
      if shown:
        button "Tooltip" press=toggle animation="fadeAway 600ms both"
"#,
    )
    .unwrap()
    .encode();
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    for reduce in [false, true] {
        let mut session =
            Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure).unwrap();
        session.set_test_clock_ms(0.);
        session.take_and_acknowledge_delta().unwrap();
        let root = session.roots()[0];
        let toggle = session.snapshot().item(root).unwrap().children[0];
        let old = session.next_deadline().unwrap();
        assert_eq!(old.at_ms, 600.);
        session.set_test_clock_ms(599.);
        for mounted in [false, true] {
            let scene = session.snapshot();
            let generation = scene.item(toggle).unwrap().node.generation;
            assert!(session.press(scene.header.revision, toggle, generation, 599));
            session.take_and_acknowledge_delta().unwrap();
            assert_eq!(
                session.next_deadline().map(|d| d.at_ms),
                mounted.then_some(1199.)
            );
        }
        let tip = session.snapshot().item(root).unwrap().children[1];
        session.set_test_clock_ms(600.);
        assert_eq!(session.wake_deadline(old.token, 600), WakeOutcome::Ignored);
        assert!(!session.snapshot().inert(tip));
        if reduce {
            session.set_test_clock_ms(899.);
            assert!(session.set_reduced_motion(true, 899));
        } else {
            session.set_test_clock_ms(1198.);
            session.run_due(1198);
            assert!(!session.snapshot().inert(tip));
            session.set_test_clock_ms(1199.);
            session.run_due(1199);
        }
        session.take_and_acknowledge_delta().unwrap();
        assert!(session.snapshot().inert(tip));
        assert!(session.next_deadline().is_none());
    }
}

#[test]
#[cfg(all(exact_native, exact_android_canvas, exact_transforms))]
fn visibility_stops_match_chrome_in_each_direction() {
    let viewport = Viewport {
        width: 390.,
        height: 844.,
        font: 16.,
    };
    let times = [
        0, 249, 250, 251, 499, 500, 501, 749, 750, 999, 1000, 1001, 1249, 1250, 1251, 1500, 1501,
        1750, 2000, 2001, 2249, 2250,
    ];
    for (play, samples) in [
        ("normal both", "hhhhhhvvvvhvvvvvvvvvvv"),
        ("reverse forwards", "vvvvvhvvvvhhhhhhhhhhhh"),
        ("2 alternate backwards", "hhhhhhvvvvhvvvvhvvhhhv"),
        ("2 alternate-reverse none", "vvvvvhvvvvhhhhhhvvhvvv"),
    ] {
        let plan = contract::compile(&format!(
            r#"keyframes blink:
  from visibility="hidden"
  25% visibility="hidden"
  50% visibility="visible"
  75% visibility="hidden"
  to visibility="visible"
component App:
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    column:
      button "Label" press=tap animation="blink 1s linear 250ms {play}"
      text taps
"#
        ))
        .unwrap()
        .encode();
        let mut session =
            Session::boot(&plan, 1, viewport, SafeAreaInsets::default(), FixedMeasure).unwrap();
        session.set_test_clock_ms(0.);
        session.take_and_acknowledge_delta().unwrap();
        let id = session
            .snapshot()
            .item(session.roots()[0])
            .unwrap()
            .children[0];
        assert_eq!(times.len(), samples.len());
        for (now, sample) in times.into_iter().zip(samples.bytes()) {
            session.set_test_clock_ms(now as f64);
            session.run_due(now);
            session.take_and_acknowledge_delta();
            let scene = session.snapshot();
            let node = &scene.item(id).unwrap().node;
            let (geom, _, _) = session.node_sent_geom(id, node, None);
            let visible = sample == b'v';
            assert_eq!(
                geom.wire_flags & FLAG_COVERED == 0,
                visible,
                "{play} at {now}"
            );
            assert_eq!(scene.inert(id), !visible, "{play} at {now}");
            let revision = scene.header.revision;
            let generation = node.generation;
            assert_eq!(
                session.press(revision, id, generation, now),
                visible,
                "{play} at {now}"
            );
            session.take_and_acknowledge_delta();
        }
        assert!(session.next_deadline().is_none());
    }
}
