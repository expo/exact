use super::spin_to;

/// The value that an app which steps by `step` between 0 and 200 has after a request, and the
/// number of keys that it got.
fn ask(mut now: f64, step: f64, to: f64) -> (f64, usize) {
    let mut keys = 0;
    spin_to(to, |key| {
        if let Some(key) = key {
            keys += 1;
            now += if key == "ArrowUp" { step } else { -step };
            now = now.clamp(0., 200.);
        }
        Ok(Some(now))
    })
    .unwrap();
    (now, keys)
}

#[test]
fn the_arrow_keys_stop_at_the_value_or_past_it() {
    assert_eq!(ask(2., 1., 2.), (2., 0));
    assert_eq!(ask(2., 1., 5.), (5., 3));
    assert_eq!(ask(5., 1., 2.), (2., 3));
    // An assistive technology that knows no step asks for one more.
    assert_eq!(ask(10., 5., 11.), (15., 1));
    assert_eq!(ask(10., 5., 9.), (5., 1));
    assert_eq!(ask(198., 1., 300.), (200., 3), "the app has a limit");
    assert_eq!(ask(1., -1., 9.), (0., 1), "the app goes the other way");
    assert_eq!(ask(0., 1., 200.), (100., 100), "a request far away");
}

#[test]
fn an_element_that_leaves_gets_no_more_keys() {
    let mut keys = 0;
    spin_to(9., |key| {
        keys += usize::from(key.is_some());
        Ok((keys == 0).then_some(1.))
    })
    .unwrap();
    assert_eq!(keys, 1);
}
