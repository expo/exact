//! The UIKit consumer of windowed lists' placement requests (LLP 1172.002.001),
//! linked only into a prebuilt host or a product with a windowed list (P9).
use super::*;

pub(super) const WINDOWED: &str = "@MainActor func placesListRows(_ view: SessionView, _ id: UInt32) -> Bool { view.session.map { exact_session_windowed_list($0, id) } ?? false }\n";

/// Concrete overloads that outrank the no-op stubs in the applier and the reports.
pub(super) const HOOKS: &str = "\
@MainActor @inline(__always) func enableListPlacement(_ session: UnsafeMutableRawPointer) { let scale = UITraitCollection.current.displayScale; exact_session_place_lists(session, scale > 0 ? 1 / Double(scale) : 0) }
@MainActor @inline(__always) func captureListPlacementsHook(_ view: SessionView, _ revision: Revision) { for row in revision.scroll_placements { view.captureListRows(row) } }
@MainActor @inline(__always) func noteListPlacementsHook(_ view: SessionView, _ revision: Revision) { view.noteListPlacements(revision.presented) }
@MainActor @inline(__always) func listSizeHook(_ view: SessionView, _ scroll: UIScrollView, _ id: UInt32, _ size: CGSize) -> CGSize { view.listSize(scroll, id, size) }
@MainActor @inline(__always) func stageListPlacementsHook(_ view: SessionView) { view.applyListPlacements(staging: true) }
@MainActor @inline(__always) func applyListPlacementsHook(_ view: SessionView) { view.applyListPlacements() }
@MainActor @inline(__always) func finishListRestHook(_ view: SessionView) { view.applyListPlacements(afterEmptyTake: true) }
@MainActor @inline(__always) func listGestureHook(_ view: SessionView, _ id: UInt32, _ generation: UInt32) -> Bool { view.hasListGesture(id, generation) }
@MainActor @inline(__always) func listCoastHook(_ view: SessionView, _ id: UInt32, _ generation: UInt32, _ offset: Double, _ lead: Double) -> Bool { view.refillCoastingList(id, generation, offset, lead) { exact_session_list_coast($0, $1, &$2, &$3) } }
@MainActor @inline(__always) func listMovementHook(_ view: SessionView, _ scroll: UIScrollView, _ active: Bool, _ ending: Bool) -> Bool { view.listMovement(scroll, active, ending) }
@MainActor @inline(__always) func reportListsHook(_ view: SessionView, above pictures: some Sequence<UInt32>) { view.reportLists(above: pictures) }
@MainActor @inline(__always) func revealListStartHook(_ view: SessionView, _ scroll: UIScrollView) -> Bool { view.revealListStart(scroll) }
@MainActor @inline(__always) func boundListDragHook(_ view: SessionView, _ scroll: UIScrollView) { view.boundListDrag(scroll) }
@MainActor @inline(__always) func beginListGestureHook(_ view: SessionView, _ scroll: UIScrollView) { view.beginListGesture(scroll) }
@MainActor @inline(__always) func resumeListPlacementsHook(_ view: SessionView, _ scroll: UIScrollView) { view.resumeListPlacements(scroll) }
";

pub(super) fn check_unlinked(plan: &exact_plan::Plan) -> crate::Result<()> {
    use exact_apple_stamp::classify;
    let errors = [
        classify::unlinked_list_strip(plan),
        classify::unlinked_list_placement(plan),
    ]
    .into_iter()
    .flatten()
    .map(|(key, message)| format!("{key}: {message}"))
    .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n").into())
    }
}

/// A captured session can answer a placement request.
pub(super) fn select(
    plan: &exact_plan::Plan,
    captured: bool,
    prebuilt: bool,
    sources: &mut Vec<PathBuf>,
) -> crate::Result<bool> {
    if !captured {
        check_unlinked(plan)?;
        return Ok(false);
    }
    // A prebuilt host is linked once, for the lists of every app that it will run.
    let selected = prebuilt || exact_core_plan::lists::places(plan);
    sources.swift(selected, "list-placement/ListPlacement");
    sources.swift(selected, "list-placement/AppliedPlacement");
    Ok(selected)
}

/// The shared session enables placement. Only the publisher can resolve the
/// revision a gesture or placement answer refers to.
pub(super) fn emit(
    inputs: CapturedInputs,
    companion: bool,
    header: &mut String,
    swift: &mut String,
) {
    let prefix = inputs.prefix();
    let publisher = CapturedInputs::publisher(companion);
    *header += &format!(
        "bool {publisher}placed(void *, uint64_t, uint32_t, const ExactSceneTarget *, uint32_t, uint32_t, uint32_t, double, double, bool);\nvoid {prefix}place_lists(void *, double);\nbool {prefix}windowed_list(void *, uint32_t);\nbool {prefix}list_coast(void *, uint32_t, double *, double *);\n"
    );
    *swift += &format!(
        "let exact_session_placed = {publisher}placed\nlet exact_session_place_lists = {prefix}place_lists\nlet exact_session_windowed_list = {prefix}windowed_list\nlet exact_session_list_coast = {prefix}list_coast\n"
    );
    *swift += WINDOWED;
    *swift += HOOKS;
}

#[cfg(test)]
#[path = "list_placement_tests.rs"]
mod tests;
