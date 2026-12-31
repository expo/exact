use super::{anim_op, op_stop};
use exact_scene::motion::{encode_base64_addressed, WireAnim};

pub(super) fn wires() -> Vec<String> {
    let row = |key, enter: &[WireAnim], exit: &[WireAnim]| {
        encode_base64_addressed(enter, exit, None, Some(&[0, key])).unwrap()
    };
    let mut fade = anim_op("leave", 2000., 0., 1., 0, 3, false, 1., 0.);
    fade.stops.remove(0);
    let mut slide = fade.clone();
    slide.stops[0].translate = Some([100., 0., 0., 0.]);
    slide.stops[0].scale = Some([0.5, 0.5]);
    slide.stops[0].rotate = Some(30.);
    let mut movement = slide.clone();
    movement.name = "move".into();
    movement.duration_ms = 500.;
    movement.stops[0].opacity = None;

    let appear = anim_op("appear", 300., 0., 1., 0, 3, false, 0., 1.);
    let mut delayed = anim_op("appear", 300., 100., 1., 0, 0, false, 0., 1.);
    let mut duplicate = delayed.clone();
    duplicate.delay_ms = 0.;
    duplicate.stops.insert(1, op_stop(0., 0.2));
    delayed.stops.remove(0);

    let mut tint = anim_op("tint", 2000., 0., 1., 0, 3, false, 0., 0.);
    for (stop, color) in tint.stops.iter_mut().zip([0xff0000ff, 0x0000ffff]) {
        stop.opacity = None;
        stop.background = Some([color; 2]);
    }
    let together = &[slide];
    vec![
        row(1, &[], together),
        row(2, &[], together),
        row(2, &[appear], together),
        row(1, &[delayed], together),
        row(1, &[duplicate], together),
        row(1, &[], &[tint]),
        row(1, &[], &[fade, movement]),
    ]
}
