use super::*;

/// The colour, the opacity and the scale of an element in each of these milliseconds, given what a
/// state makes of it from then on.
fn shown(element: &str, steps: &[(f64, Stated)]) -> Vec<(Option<u32>, Option<f32>, f64)> {
    let source = format!("component App:\n  view:\n    {element} testId=\"it\"\n");
    let plan = contract::compile(&source).unwrap();
    let mut motion = Motion::of(&plan, |_| Ok(())).unwrap();
    let mut host = Host::boot(plan, "/", (), (), (100, 100)).unwrap();
    host.frame().unwrap();
    let node = host.find("it").unwrap();
    let mut show = |&(at, stated): &(f64, Stated)| {
        let motion = motion.as_mut().unwrap();
        motion.stated = HashMap::from([(node, stated)]);
        motion.advance(at).unwrap();
        motion.follow(&host, (1., 1.)).unwrap();
        let effect = motion.effect(node);
        let scale = effect.pose.map_or(1., |pose| pose.matrix()[0]);
        (effect.background, effect.opacity, scale)
    };
    steps.iter().map(&mut show).collect()
}

#[test]
fn what_a_state_sets_is_reached_and_left_in_the_time_of_the_transition() {
    let over = Stated {
        opacity: Some(0.5),
        background: Some(0xff00_00ff),
        scale: Some([2.; 2]),
    };
    let rest = Stated::default();
    let timed = "box width=20 height=20 background-color=\"#0000ff\" transition=\"background-color 100ms linear, opacity 100ms linear, scale 100ms linear\"";
    let steps = [
        (0., rest),
        (10., over),
        (60., over),
        (110., over),
        (200., rest),
        (250., rest),
        (301., rest),
    ];
    let shown = shown(timed, &steps);
    // The page itself shows what the state sets, so its start is said too.
    assert_eq!(
        shown[..2],
        [(None, Some(1.), 1.), (Some(0xffff), Some(1.), 1.)]
    );
    assert_eq!(shown[2], (Some(0x7f00_80ff), Some(0.75), 1.5));
    assert_eq!(shown[3], (Some(0xff00_00ff), Some(0.5), 2.));
    assert_eq!(shown[4], shown[3]);
    assert_eq!(shown[5], (Some(0x8000_7fff), Some(0.75), 1.5));
    assert_eq!(shown[6], shown[0]);
}

#[test]
fn a_box_that_only_a_state_scales_is_scaled_at_once() {
    let scale = |by| Stated {
        scale: Some([by; 2]),
        ..Stated::default()
    };
    let steps = [(0., Stated::default()), (1., scale(0.5)), (2., scale(1.))];
    let shown = shown("box width=20 height=20 transition=\"opacity 1s\"", &steps);
    let scales: Vec<_> = shown.iter().map(|(.., scale)| *scale).collect();
    assert_eq!(scales, [1., 0.5, 1.]);
}

#[test]
fn an_element_without_a_look_of_its_own_has_a_transition_too() {
    let clear = Stated {
        opacity: Some(0.),
        ..Stated::default()
    };
    let steps = [(0., Stated::default()), (0., clear), (50., clear)];
    let shown = shown("text \"a\" transition=\"opacity 100ms linear\"", &steps);
    let opacities: Vec<_> = shown.iter().map(|(_, opacity, _)| *opacity).collect();
    assert_eq!(opacities, [Some(1.), Some(1.), Some(0.5)]);
}
