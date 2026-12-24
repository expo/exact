use super::*;

#[test]
fn seeded_button_notifications_end_with_the_reader() {
    let targets = Targets::default();
    let shortcut = targets.watch_buttons();
    shortcut.shown.lock().unwrap().items.controls = Arc::from([Button {
        id: Id {
            session: 1,
            node: 1,
            generation: 1,
            appeared: 1,
        },
        name: "Add".into(),
        shortcuts: "PrintScreen".into(),
        bounds: Rect::default(),
        enabled: true,
        focused: false,
    }]);
    let current = shortcut.current();
    let reader = targets.watch_buttons().listen(1, true);
    assert!(Arc::ptr_eq(&reader.previous.borrow().controls, &current));
    assert_eq!(shortcut.shown.lock().unwrap().window, 1);
    drop(targets.watch_buttons());
    assert_eq!(shortcut.shown.lock().unwrap().window, 1);
    drop(reader);
    assert_eq!(shortcut.shown.lock().unwrap().window, 0);
    let reader = targets.watch_buttons().listen(2, false);
    assert!(reader.previous.borrow().controls.is_empty());
    reader.disconnect();
    assert_eq!(shortcut.shown.lock().unwrap().window, 0);
}
