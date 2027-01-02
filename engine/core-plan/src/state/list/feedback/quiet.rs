//! How far a list can scroll before it needs a report: its mounted rows still cover the viewport,
//! and no handler has to hear of the movement.
use super::*;
use crate::lists::QUIET_MARGIN;

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// Record host travel without refilling a measured window. The next
    /// mutation or restore still anchors at the last displayed position.
    #[cfg(any(test, not(exact_core_no_std)))]
    pub fn move_quiet_window(&mut self, id: SlotId, offset: f64) -> bool {
        let within = |(lo, hi)| (lo..hi).contains(&offset);
        if self.handler(id, EventKind::Scrollend).is_some()
            || !self.window_quiet_interval(id).is_some_and(within)
        {
            return false;
        }
        let (list, _) = self.window_mut(id).expect("quiet window");
        if list.remeasure || list.options.follow_end {
            return false;
        }
        list.quiet_origin.get_or_insert(list.offset);
        list.offset = offset - list.index.borrow().leading();
        list.observed_offset = offset;
        true
    }

    /// An earlier refill for slow UIKit samples inside the ordinary quiet interval.
    /// Edge retention can keep the same mounted rows through the next refill.
    pub fn window_coast_interval(&self, id: SlotId) -> Option<(f64, f64)> {
        let list = self.list(id)?;
        let (height, _, _) = list.port?;
        let [above, below] = list.lead_mult;
        if above == below
            || above.min(below) != 1.
            || list.retain_rows
            || list.options.estimate > height - height * QUIET_MARGIN
            || !self.state.as_ref()?.region.as_ref()?.uikit
        {
            return None;
        }
        let index = list.index.borrow();
        let at = list.quiet_origin.unwrap_or(list.offset) + index.leading();
        let travel = height * crate::lists::quiet_fling_travel(above.max(below));
        let mut rows = list.window_rows();
        if above > below && rows.next()? > 0 {
            Some((at - travel, f64::INFINITY))
        } else if below > above && rows.next_back()? + 1 < index.len() {
            Some((f64::NEG_INFINITY, at + travel))
        } else {
            None
        }
    }

    /// Scroll offset interval along the main axis over which the currently mounted,
    /// measured window keeps its buffer and crosses no active end-edge threshold.
    pub fn window_quiet_interval(&self, id: SlotId) -> Option<(f64, f64)> {
        let list = self.list(id)?;
        let margin = match list.jump_buffer {
            None => QUIET_MARGIN,
            // Reserve the smaller side of the compact window for a reversal.
            Some(JumpBuffer::Reveal) => 0.25,
            Some(_) => return None,
        };
        // A report inside the usual buffer can still retire a deferred anchor.
        if self.handler(id, EventKind::Scroll).is_some() || list.deferred_offset().is_some() {
            return None;
        }
        let port = self.list_port(id)?;
        let height = f64::from(port.height);
        let (last_h, last_w, last_body) = list.port?;
        let index = list.index.borrow();
        if height <= 0.
            || (last_h - height).abs() > 0.5
            || list.options.percentage_height && last_h != height
            || last_w != row_width(&port)
            || last_body != self.core.body_font()
            || !self.spacing_stands(list, &index, id, &port)
        {
            return None;
        }
        let (mut first, mut last) = list.contiguous_rows()?;
        if list.remeasure {
            // A paint change invalidates the height tokens too. Only skip reports
            // if every live wrapper still matches its indexed extent. The next
            // report must measure normally and record the current readers.
            for m in list.mounted.iter() {
                if let Child::Row(i) = m.child {
                    if f64::from(self.core.reader_frame(m.slot?)?[list.options.size_edge()])
                        != index.height(i)?
                    {
                        return None;
                    }
                }
            }
        } else if !list.rows_measured(&index, first..(last + 1)) {
            return None;
        }
        // A change of the rows takes a waiting row away. It lends no quiet distance.
        if let Some(row) = list.passed.filter(|_| tall::ROWS) {
            if row == first {
                first += 1;
            } else if row == last {
                last -= 1;
            }
        }
        // Keep the normal refill threshold. Counting a retained row as
        // extra lead can delay the refill and enlarge the next batch.
        if list.retain_rows && !cfg!(exact_host_appkit) {
            let [above, below] = list.lead_mult.map(|n| n * height);
            let start = list.quiet_origin.unwrap_or(list.offset).max(0.);
            let band = index.band((start - above).max(0.), start + height + below);
            first = first.max(band.start);
            last = last.min(band.end.checked_sub(1)?);
        }
        // Keep the opening reserve available for a large first movement.
        // Counting it as quiet space delays the refill during acceleration.
        let mut guard = height * margin;
        if cfg!(exact_host_appkit) {
            if let Some(side) = list.opening_side(&index, height) {
                let extra = list.lead_mult[side] - 1.;
                guard += height * extra.clamp(0., APPKIT_OPENING_RESERVE);
            }
        }
        let mut lo = if first == 0 {
            f64::NEG_INFINITY
        } else {
            index.prefix(first)? + guard
        };
        let mut hi = if last + 1 >= index.len() {
            f64::INFINITY
        } else {
            index.prefix(last + 1)? - height - guard
        };
        for [top, bottom] in list.unbuilt(&index) {
            if bottom <= list.offset {
                lo = lo.max(bottom + guard);
            } else if top >= list.offset + height {
                hi = hi.min(top - height - guard);
            } else {
                return None;
            }
        }
        if tall::ROWS && self.state.as_ref()?.region.as_ref()?.uikit {
            // Past a tall outer row a slow scroll could stay quiet for a viewport, and its
            // next report would look like a fling. Count only the ordinary lead.
            let at = list.quiet_origin.unwrap_or(list.offset);
            if first > 0 && tall::row(&index, first, height) {
                lo = lo.max(at - height * tall::SHARE);
            }
            if last + 1 < index.len() && tall::row(&index, last, height) {
                hi = hi.min(at + height * tall::SHARE);
            }
        }
        if list.options.follow_end {
            let bottom_edge = index.max_offset(height) - 2.0;
            hi = hi.min(bottom_edge);
        }
        if self.handler(id, EventKind::Reachstart).is_some() {
            if list.start_edge == StartEdge::Fired {
                return None;
            }
            let band = list.options.margin.resolve(height)[0] + height * 2.0;
            let first_bottom = index.prefix(1).unwrap_or(0.0);
            lo = lo.max(first_bottom + band + 1.0);
        }
        if self.handler(id, EventKind::Reachend).is_some() {
            if !list.edge_armed {
                return None;
            }
            let band = list.options.margin.resolve(height)[1] + height * 2.0;
            let last_top = index.prefix(index.len().saturating_sub(1)).unwrap_or(0.0);
            hi = hi.min(last_top - height - band - 1.0);
        }
        let quiet = (lo + index.leading(), hi + index.leading());
        (lo < hi)
            .then_some(quiet)
            .and_then(|quiet| self.visible_quiet(id, quiet))
    }
}
