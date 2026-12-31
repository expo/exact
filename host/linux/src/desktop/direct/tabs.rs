//! The order of Tab, and where it goes on after the focused control has gone (LLP 1231.000 D3).

use super::places::Place;
use super::*;

/// The controls of a frame in the order of the element tree. A frame has them in the order of
/// painting.
pub(super) struct Order<'a> {
    controls: Vec<&'a Control>,
    by_target: HashMap<Target, &'a Control>,
}

impl<'a> Order<'a> {
    pub(super) fn read(frame: &'a Frame) -> Self {
        let named = frame.controls.iter().map(|c| (c.target.node, c));
        let named: HashMap<_, _> = named.collect();
        let controls = frame.order.iter().filter_map(|id| named.get(id).copied());
        Self {
            controls: controls.collect(),
            by_target: frame.controls.iter().map(|c| (c.target, c)).collect(),
        }
    }

    fn nodes(&self) -> Vec<groups::Node> {
        self.controls.iter().map(|c| node(c.target)).collect()
    }

    /// Whether one control is inside another, by their positions in the order.
    fn within(&self, inner: usize, outer: usize) -> bool {
        let up = |t: &Target| self.by_target.get(t)?.parent;
        let mut around = std::iter::successors(self.controls[inner].parent, up);
        around.any(|t| t == self.controls[outer].target)
    }

    /// The same place once the page shows `controls`.
    pub(super) fn follow(&self, place: Place, controls: &[Control]) -> Place {
        let stays = |at| controls.iter().any(|c| node(c.target) == at);
        place.follow(&self.nodes(), stays, |a, b| self.within(a, b))
    }
}

impl Model {
    /// Move the focus to the next control of the page, or to the one before it. The Back button
    /// comes after the last.
    pub(super) fn step_in_page(&mut self, reverse: bool) {
        let passed = self.passed();
        let order = Order::read(&self.frame);
        let placed = self
            .placed
            .iter()
            .map(|p| self.frame.controls[p.index].target);
        let placed: std::collections::HashSet<_> = placed.collect();
        let stops = order.controls.iter().enumerate().filter(|(_, c)| {
            c.enabled && !c.passive && c.interactive() && !passed.contains(&c.target)
        });
        let stops = stops.filter(|(_, c)| placed.contains(&c.target));
        let mut stops: Vec<_> = stops.map(|(i, c)| (i, Hit::Control(c.target))).collect();
        stops.extend(self.back_button().map(|back| (order.controls.len(), back)));
        let start = self.start.filter(|_| self.focused.is_none());
        let [before, after] = match stops.iter().position(|(_, hit)| Some(*hit) == self.focused) {
            Some(at) => [at, at + 1],
            None => start.map_or([stops.len(), 0], |place| {
                let cut = place.cut(&order.nodes(), |a, b| order.within(a, b));
                cut.map(|cut| stops.partition_point(|&(i, _)| i < cut))
            }),
        };
        let next = match reverse {
            true => stops[..before].last().or(stops.last()),
            false => stops[after..].first().or(stops.first()),
        };
        let Some(&(_, next)) = next else { return };
        self.focus(Some(next));
        if let Hit::Control(target) = next {
            self.reveal(target);
        }
    }
}
