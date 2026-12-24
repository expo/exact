use super::*;
use exact_core::layout_seam::{LayoutDelta, LayoutDriver, TextSource};

/// A native bar that shows a header takes it out of its column, and a refused turn puts it back.
#[test]
fn a_covered_box_leaves_no_distance() {
    let mut driver = crate::driver_all_without_inline();
    let [column, header, button] = [1, 2, 3].map(SlotId::initial);
    let flush = |driver: &mut Box<dyn LayoutDriver>, tops: &mut BTreeMap<SlotId, i32>| {
        let mut emit = |delta: LayoutDelta| {
            tops.insert(delta.id, delta.rect.y);
            Ok(())
        };
        driver
            .flush_sync(&TextSource::default(), &mut emit)
            .unwrap();
    };
    let space = Constraints::new(300 * 64, 400 * 64);
    let spaced = ComputedStyle {
        display: exact_core::style_ir::Display::Flex,
        flex_direction: FlexDirection::Column,
        gap: [StyleValue::SYSTEM_GAP; 2],
        ..Default::default()
    };
    let fixed = ComputedStyle {
        height: StyleValue::Length(20 * 64),
        ..Default::default()
    };
    let mut tops = BTreeMap::new();
    driver.begin();
    for (id, parent, kind, style, space) in [
        (column, None, LayoutKind::Container, &spaced, Some(space)),
        (
            header,
            Some(column),
            LayoutKind::Text,
            &Default::default(),
            None,
        ),
        (button, Some(column), LayoutKind::Container, &fixed, None),
    ] {
        driver.mount(id, parent, kind, style, "", space).unwrap();
    }
    flush(&mut driver, &mut tops);
    while !driver.commit() {}
    let below = tops[&button];
    assert!(below > 0);
    for refused in [true, false] {
        driver.begin();
        driver.set_covered(header, true).unwrap();
        flush(&mut driver, &mut tops);
        assert_eq!(tops[&button], 0);
        if refused {
            while driver.rollback().is_none() {}
        } else {
            while !driver.commit() {}
        }
    }
    driver.begin();
    driver.set_covered(header, false).unwrap();
    flush(&mut driver, &mut tops);
    while !driver.commit() {}
    assert_eq!(tops[&button], below);
}
