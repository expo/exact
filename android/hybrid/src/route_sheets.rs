//! A modal route that declares sheet heights opens in the window that a dialog sheet uses.
//! The router stays in charge: the sheet follows the entries of the scene, and dismissing it is
//! a navigation that a guard can refuse (LLP 1212 D3).

use crate::dialogs::{DialogHostState, DialogTailRow};
use exact_engine_api::Verdict;
use exact_scene::{Covered, Entry, Presentation, Snapshot};
use std::collections::BTreeSet;

/// Only a plan with such a route links the rest.
const ENABLED: bool = cfg!(any(exact_route_sheets, not(exact_core_product)));

/// One modal group in its own window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RouteSheet {
    /// The visit that opened the group.
    visit: u64,
    /// The group outlives a push, which changes only the page that the window shows.
    group: u32,
    page: u32,
    generation: u32,
    stops: String,
}

/// The sheets from the lowest to the topmost. A modal group without heights fills the main
/// window, so the sheets under it are not shown until it is dismissed.
fn sheets(plan: &exact_plan::Plan, snapshot: &Snapshot) -> Vec<RouteSheet> {
    let rows = snapshot.entries();
    let tabbed = rows.iter().any(|(e, _)| e.stack().is_some());
    let mut stack: Vec<&Entry> = rows
        .iter()
        .map(|(e, _)| e)
        .filter(|e| e.node != 0 && e.modal_group != 0 && (!tabbed || e.stack().is_some()))
        .collect();
    stack.sort_unstable_by_key(|e| (e.stack_order(), e.visit));
    let mut sheets: Vec<RouteSheet> = Vec::new();
    let mut group = 0;
    for entry in stack {
        let Some(item) = snapshot.item(entry.node) else {
            continue;
        };
        if entry.modal_group != group {
            group = entry.modal_group;
            let route = entry.route.checked_sub(1);
            let stops = route
                .and_then(|i| plan.routes.get(i as usize))
                .filter(|_| entry.presentation == Presentation::Sheet as u32)
                .map(|route| plan.sheet_stops(route).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            if stops.is_empty() {
                sheets.clear();
                continue;
            }
            sheets.push(RouteSheet {
                visit: entry.visit,
                group,
                page: entry.node,
                generation: item.node.generation,
                stops,
            });
        } else if let Some(sheet) = sheets.last_mut().filter(|s| s.group == group) {
            sheet.page = entry.node;
            sheet.generation = item.node.generation;
        }
    }
    sheets
}

impl DialogHostState {
    /// Follow the entries of `snapshot` and return the pages whose window changed.
    pub(crate) fn update_route_sheets(
        &mut self,
        plan: &exact_plan::Plan,
        snapshot: &Snapshot,
    ) -> Vec<u32> {
        if !ENABLED {
            return Vec::new();
        }
        let next = sheets(plan, snapshot);
        let pages: BTreeSet<u32> = snapshot
            .entries()
            .iter()
            .filter(|(e, _)| e.node != 0 && next.iter().any(|s| s.group == e.modal_group))
            .map(|(e, _)| e.node)
            .collect();
        self.projection_dirty |= next != self.routes;
        self.routes = next;
        let moved = pages.symmetric_difference(&self.route_pages).copied();
        let moved = moved.collect();
        self.route_pages = pages;
        moved
    }

    /// A sheet leaves the page under it in view, and shows only the last page of its own group.
    pub(crate) fn uncover_presenters(&self, snapshot: &Snapshot, covered: &mut BTreeSet<u32>) {
        if !ENABLED || self.routes.is_empty() {
            return;
        }
        let entries = snapshot.entries();
        let below = entries.iter().map(|&(e, _)| e);
        let below =
            Snapshot::covered_entry_roots(below.filter(|e| !self.route_pages.contains(&e.node)));
        for (entry, _) in entries {
            let shown = if self.route_pages.contains(&entry.node) {
                self.routes.iter().any(|s| s.page == entry.node)
            } else {
                !below.contains(&entry.node)
            };
            let authored = snapshot.row::<Covered>(entry.node);
            if shown && authored.is_none_or(|(row, _)| row.whole == 0) {
                covered.remove(&entry.node);
            }
        }
    }

    /// The sheets stand under every dialog: a dialog that was open when the route was pushed is
    /// inert and has closed.
    pub(crate) fn add_route_rows(&self, rows: &mut Vec<DialogTailRow>, open: &mut Vec<u32>) {
        for (i, sheet) in self.routes.iter().enumerate().filter(|_| ENABLED) {
            open.insert(i, sheet.page);
            rows.push(DialogTailRow {
                node: sheet.page,
                generation: sheet.generation,
                kind: 1,
                commanded: true,
                closedby: 2,
                open: true,
                #[cfg(any(exact_popovers, not(exact_core_product)))]
                popover: false,
                grabber: 0,
                group: sheet.group,
                title: String::new(),
                detents: sheet.stops.clone(),
                message: String::new(),
                actions: Vec::new(),
            });
        }
    }
}

impl crate::Session {
    fn route_sheet(&self, page: u32, generation: u32) -> Option<&RouteSheet> {
        if !ENABLED {
            return None;
        }
        let mut sheets = self.dialogs.routes.iter();
        sheets.find(|s| s.page == page && s.generation == generation)
    }

    /// Lay the group out in its window. `None` when `page` is not in a sheet.
    pub(crate) fn resize_route_sheet(
        &mut self,
        page: u32,
        generation: u32,
        (width, height): (f32, f32),
    ) -> Option<bool> {
        let group = self.route_sheet(page, generation)?.group;
        let verdict = self.engine.set_modal_container_bounds(group, width, height);
        Some(verdict == Verdict::Accepted)
    }

    /// A swipe or a tap outside dismisses the whole group. Back leaves only its last page, and a
    /// page that handles Back itself is asked instead of being dismissed.
    /// `None` when `page` is not in a sheet.
    pub(crate) fn leave_route_sheet(
        &mut self,
        page: u32,
        generation: u32,
        whole: bool,
        now_ms: u64,
    ) -> Option<bool> {
        let RouteSheet { visit, group, .. } = *self.route_sheet(page, generation)?;
        if self.dialogs.routes.last().is_none_or(|s| s.page != page) || !self.no_open_dialogs() {
            return Some(false);
        }
        let mut entries = self.snapshot.entries().iter();
        let guarded = self.engine().back_top_is_guarded()
            || entries.any(|(e, _)| e.modal_group == group && e.back_guarded());
        if !whole || guarded {
            return Some(self.back(now_ms));
        }
        let accepted = self.engine_mut().dismiss_modal(visit) == Verdict::Accepted;
        self.pump_loader(now_ms);
        Some(accepted)
    }
}
