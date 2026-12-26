//! A worker session follows its window's scene (LLP 1212.003 D3).
use super::*;

#[test]
fn worker_hides_the_page_on_its_own_queue() {
    let bytes = contract::compile(
        "type Page = { visibilityState: string }\ncomponent App:\n  resource page = exactPage() as shape Page\n  view:\n    text page.visibilityState\n",
    )
    .unwrap()
    .encode();
    unsafe {
        let session = grid_worker(&bytes, 105, 17.);
        let wake = attach_wake(session);
        assert_eq!(revision_texts(&wait_revision(session, &wake)), ["visible"]);
        for (hidden, state) in [(true, "hidden"), (false, "visible")] {
            assert_eq!(exact_worker_window_visibility(session, false, hidden), 0);
            assert_eq!(revision_texts(&wait_revision(session, &wake)), [state]);
        }
        exact_worker_free(session);
    }
}
