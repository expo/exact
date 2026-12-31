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
    let slower = anim_op("slower", 600., 0., 1., 0, 3, false, 0., 1.);
    let later = anim_op("later", 300., 400., 1., 0, 0, false, 0., 1.);
    let mut arrive = anim_op("arrive", 300., 100., 1., 0, 0, false, 0., 1.);
    arrive.stops[0].translate = Some([24., 0., 0., 0.]);
    arrive.stops[1].translate = Some([0.; 4]);

    let mut collapse = fade.clone();
    collapse.stops[0].opacity = None;
    collapse.stops[0].rotate = Some(30.);
    let mut flat = collapse.clone();
    collapse.stops[0].scale = Some([0.; 2]);
    collapse.stops.insert(0, op_stop(0.4, 0.));
    collapse.stops[0].opacity = None;
    collapse.stops[0].scale = Some([0.; 2]);
    flat.stops[0].rotate = None;
    flat.stops[0].scale = Some([0.5; 2]);

    let mut held = anim_op("held", 2000., 400., 1., 0, 3, false, 0.5, 0.);
    held.stops[1].translate = Some([100., 0., 0., 0.]);

    let fades = &[fade.clone()];
    let together = &[slide];
    vec![
        row(1, &[], together),
        row(2, &[], together),
        row(2, std::slice::from_ref(&appear), together),
        row(1, &[delayed], together),
        row(1, &[duplicate], together),
        row(1, &[], &[tint]),
        row(1, &[], &[fade.clone(), movement]),
        row(1, &[appear.clone(), slower], fades),
        row(1, &[appear, later], fades),
        row(1, &[arrive], fades),
        row(1, &[], &[collapse]),
        row(1, &[], &[flat]),
        row(1, &[], &[held]),
    ]
}
