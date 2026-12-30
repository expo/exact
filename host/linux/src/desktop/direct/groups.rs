//! One Tab stop and arrow keys in each toolbar and grid (LLP 1172.011 E6).

use super::interaction::{END, HOME};
use super::*;
use std::collections::HashSet;

impl Model {
    /// Before a frame leaves, remember a neighbour of each last member of a group that goes.
    pub(super) fn keep_stops(&mut self, old: &[Control]) {
        let controls = &self.frame.controls;
        let at = |controls: &[Control], n| controls.iter().position(|c| node(c.target) == n);
        self.stops.retain(|group, stop| {
            if at(controls, *group).is_none() {
                return false;
            }
            if at(controls, *stop).is_some_and(|i| controls[i].enabled && !controls[i].hidden) {
                return true;
            }
            let gone = at(old, *stop).map(|i| old[i].target);
            let next = gone.and_then(|t| recovery::direct(old, t, controls));
            if let Some(next) = next {
                *stop = node(next);
            }
            true
        });
    }

    /// The members of toolbars and grids that Tab passes over.
    pub(super) fn passed(&self) -> HashSet<Target> {
        let controls = &self.frame.controls;
        let mut passed = HashSet::new();
        for owner in controls.iter().filter(|c| c.keys.is_some()) {
            let group = recovery::read_direct(controls, owner);
            let focused = |t: &Target| self.focused == Some(Hit::Control(*t));
            let last = self.stops.get(&node(owner.target));
            let last = |t: &Target| Some(&node(*t)) == last;
            let stop = (group.stops.iter().position(focused))
                .or(group.selected)
                .or_else(|| group.stops.iter().position(last))
                .unwrap_or(0);
            let others = group.stops.iter().enumerate().filter(|(i, _)| *i != stop);
            passed.extend(others.map(|(_, t)| t).chain(&group.hidden));
        }
        passed
    }

    /// Whether the focused control is in a toolbar or a grid that has the arrow keys.
    pub(super) fn in_group(&self) -> bool {
        let Some(Hit::Control(focused)) = self.focused else {
            return false;
        };
        recovery::owner(&self.frame.controls, focused).is_some_and(|owner| owner.keys.is_some())
    }

    /// Move the focus within its toolbar or grid. False leaves the key to the focused control.
    pub(super) fn move_in_group(&mut self, symbol: u32, control: bool) -> bool {
        use exact_core_engine::recovery::{key_order, Step};
        let step = match symbol {
            HOME => Step::Home,
            0xff51 => Step::Left,
            0xff52 => Step::Up,
            0xff53 => Step::Right,
            0xff54 => Step::Down,
            END => Step::End,
            _ => return false,
        };
        let Some(Hit::Control(focused)) = self.focused else {
            return false;
        };
        let controls = &self.frame.controls;
        let moved = recovery::owner(controls, focused).and_then(|owner| {
            let group = recovery::read_direct(controls, owner);
            let at = group.stops.iter().position(|&t| t == focused)?;
            let order = key_order(&group.cells, at, owner.keys?, step, control, owner.rtl)?;
            Some(order.first().map(|&i| group.stops[i]))
        });
        let Some(next) = moved else { return false };
        self.dirty |= !self.keyboard_focus;
        self.keyboard_focus = true;
        if let Some(target) = next {
            self.focus(Some(Hit::Control(target)));
            self.reveal(target);
        }
        true
    }
}

/// What survives a change of page.
pub(super) fn node(t: Target) -> (u32, u32) {
    (t.node, t.generation)
}
