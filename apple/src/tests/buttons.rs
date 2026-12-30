//! The nodes of a button on Apple hosts, over the presses of the shared fixture.
use super::*;

#[path = "../../../engine/core-engine/tests/fixtures/button_hierarchy.rs"]
mod button_hierarchy;

#[test]
fn button_core_loading_indicator_hierarchy_parity_on_apple() {
    button_hierarchy::check(&["ios", "macos"], |plan| {
        let mut session =
            Session::boot::<true>(&plan.encode(), 1, 390., 700., 17., Box::new(Measured)).unwrap();
        let mut held = snapshot::Held::default();
        let mut present = |session: &mut Session| {
            let rev = presented(session);
            let raw = (&mut held as *mut snapshot::Held).cast();
            assert!(unsafe { exact_snapshot_apply(raw, (&rev as *const Revision).cast()) });
            button_hierarchy::frame(&held.scene)
        };
        let mut trace = vec![present(&mut session)];
        for name in button_hierarchy::PRESSES {
            assert_eq!(pressed(&mut session, name), Verdict::Accepted, "{name}");
            trace.push(present(&mut session));
        }
        trace
    });
}
