use super::*;

#[test]
fn quiet_idle_relief_debounces_bursts_and_rearms() {
    let session = Arc::<Session>::default();
    let relief = &mut session.0.lock().unwrap().idle_relief;
    relief.activity(&session, false);
    assert_eq!(relief.deadline, None);
    relief.activity(&session, true);
    let first = relief.deadline.unwrap();
    relief.deadline = Some(first - Duration::from_secs(1));
    relief.activity(&session, false);
    let due = relief.deadline.unwrap();
    assert!(due >= first);
    relief.activity(&session, true);
    assert_eq!(Arc::weak_count(&session), 1);
    let due = relief.deadline.unwrap();
    let early = Duration::from_millis(1);
    assert_eq!(relief.remaining(due - early), Some(early));
    assert_eq!(relief.remaining(due), Some(Duration::ZERO));
    relief.activity(&session, false);
    assert_eq!(relief.remaining(due + QUIET), None);
    relief.activity(&session, true);
    assert!(relief.deadline.is_some());
}

#[test]
fn quiet_scroll_reports_cannot_trigger_relief_during_a_gesture() {
    let session = Arc::<Session>::default();
    let relief = &mut session.0.lock().unwrap().idle_relief;
    relief.activity(&session, true);
    relief.scroll(&session, true);
    relief.scroll(&session, true);
    let due = relief.deadline.unwrap();
    assert_eq!(relief.remaining(due), None);
    relief.scroll(&session, false);
    relief.activity(&session, true);
    assert_eq!(relief.deadline, None);
    relief.scroll(&session, false);
    let resumed = relief.deadline.unwrap();
    assert!(resumed >= due);
    assert_eq!(relief.remaining(resumed), Some(Duration::ZERO));
}

#[test]
fn a_pending_callback_cannot_keep_a_session_alive() {
    let session = Arc::<Session>::default();
    let weak = Arc::downgrade(&session);
    session
        .0
        .lock()
        .unwrap()
        .idle_relief
        .activity(&session, true);
    drop(session);
    assert!(weak.upgrade().is_none());
}

#[test]
fn malloc_relief_borrows_the_task_port() {
    extern "C" {
        fn mach_port_get_refs(task: u32, name: u32, right: u32, refs: *mut u32) -> i32;
    }
    fn send_rights() -> u32 {
        let task = unsafe { mach_task_self_ };
        let mut refs = 0;
        assert_eq!(unsafe { mach_port_get_refs(task, task, 0, &mut refs) }, 0);
        refs
    }

    let blocks: Vec<_> = (1..=8).map(|i| vec![i as u8; 256 * 1024]).collect();
    drop(std::hint::black_box(blocks));
    let before = send_rights();
    for _ in 0..8 {
        release_malloc_pages();
    }
    assert_eq!(send_rights(), before);
}
