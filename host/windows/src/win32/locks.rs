use crate::Held;

/// Add the locks whose toggle bit is set to the keys that are down.
pub(super) fn with_locks(held: Held, caps: u8, num: u8, scroll: u8) -> Held {
    let toggle = |state: u8, flag| if state & 1 != 0 { flag } else { 0 };
    let locks = toggle(caps, exact_core_plan::CAPS_LOCK)
        | toggle(num, exact_core_plan::NUM_LOCK)
        | toggle(scroll, exact_core_plan::POINTER_SCROLL_LOCK);
    Held { locks, ..held }
}

#[test]
fn a_lock_uses_the_toggle_bit_even_while_the_key_is_down() {
    let shift = Held {
        shift: true,
        ..Held::NONE
    };
    let down = 0x80;
    let locks = with_locks(shift, down | 1, down, down);
    assert!(locks.shift);
    assert_eq!(locks.locks, exact_core_plan::CAPS_LOCK);
    assert_eq!(
        with_locks(shift, 0, 1, down | 1).locks,
        exact_core_plan::NUM_LOCK | exact_core_plan::POINTER_SCROLL_LOCK
    );
}
