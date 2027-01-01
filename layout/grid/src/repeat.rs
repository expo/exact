use super::*;
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use core::ops::Range;

/// Count complete copies for resolving named placement against a known grid
/// constraint. Empty auto-fit tracks still have both of their lines.
pub fn auto_repeat_count(
    style: &BoxStyle,
    axis: usize,
    kind: &QuestionKind,
    calc: &CalcTable,
) -> Result<usize, LayoutRefusal> {
    let repeat = style
        .grid_container
        .auto_repeat
        .get(axis)
        .and_then(Option::as_ref)
        .ok_or(LayoutRefusal::UnsupportedSpace)?;
    let geometry = BoxGeometry::new(style, kind, calc).map_err(LayoutRefusal::InvalidLength)?;
    let mut plan = RepeatPlan::default();
    while !plan.step(style, axis, &geometry, calc)? {}
    Ok(plan.expanded / repeat.tracks.len())
}

#[derive(Default)]
pub(crate) struct RepeatPlan {
    index: usize,
    explicit_size: i64,
    repeat_size: i64,
    expanded: usize,
}

impl RepeatPlan {
    pub fn step(
        &mut self,
        style: &BoxStyle,
        axis: usize,
        geometry: &BoxGeometry,
        calc: &CalcTable,
    ) -> Result<bool, LayoutRefusal> {
        let Some(repeat) = &style.grid_container.auto_repeat[axis] else {
            return Ok(true);
        };
        let fixed = [&style.grid.columns, &style.grid.rows][axis];
        if repeat.at > fixed.len() || repeat.tracks.is_empty() {
            return Err(LayoutRefusal::UnsupportedSpace);
        }
        let room = MAX_GRID_TRACKS
            .checked_sub(fixed.len())
            .ok_or_else(placement::track_limit)?;
        if repeat.tracks.len() > room {
            return Err(placement::track_limit());
        }
        let [min, max] = geometry.repeat_limits[axis];
        let ceiling = geometry.basis[axis].or((max != LayoutUnit::MAX).then_some(max));
        let limit = ceiling.or((min != LayoutUnit::ZERO).then_some(min));
        // A maximum is no basis for a percentage. Chromium takes a minimum as one for tracks,
        // where Firefox has none, and neither takes it for gaps (CSS Align 3 §8.3).
        let basis = Some(geometry.basis[axis].unwrap_or(min));
        let gap = used_gap(style.gap[axis], geometry.basis[axis], calc)
            .map_err(LayoutRefusal::InvalidLength)?;
        let Some(limit) = limit else {
            self.expanded = repeat.tracks.len();
            return Ok(true);
        };
        let gap = i64::from(gap.raw());
        if let Some(track) = fixed.get(self.index) {
            self.explicit_size += tracks::counting_breadth(track, basis, calc)
                .map_err(LayoutRefusal::InvalidLength)?
                + gap;
        } else if let Some(track) = repeat.tracks.get(self.index - fixed.len()) {
            let pixels = tracks::counting_breadth(track, basis, calc)
                .map_err(LayoutRefusal::InvalidLength)?;
            self.repeat_size += pixels.max(64) + gap;
        } else {
            let free = i64::from(limit.raw()) + gap - self.explicit_size;
            let repetitions = if ceiling.is_some() {
                free / self.repeat_size
            } else {
                // Chromium counts copies in units of 1/64, and rounds a smaller remainder
                // off.
                let copies = free.saturating_mul(64) / self.repeat_size;
                (copies + 63) / 64
            };
            // Copies past the limit are left out (CSS Grid 2 §5.4).
            let most = room / repeat.tracks.len();
            let repetitions = (repetitions.max(1) as usize).min(most);
            self.expanded = repetitions * repeat.tracks.len();
            return Ok(true);
        }
        self.index += 1;
        Ok(false)
    }

    pub fn count(&self, fixed: usize) -> usize {
        fixed + self.expanded
    }

    pub fn fit_range(&self, repeat: Option<&GridAutoRepeat>) -> Option<Range<i64>> {
        let repeat = repeat.filter(|r| r.fit)?;
        Some(repeat.at as i64..(repeat.at + self.expanded) as i64)
    }

    pub fn track<'a>(
        &self,
        index: i64,
        fixed: &'a [GridTrackSize],
        repeat: Option<&'a GridAutoRepeat>,
    ) -> Option<&'a GridTrackSize> {
        let index = usize::try_from(index).ok()?;
        if let Some(repeat) = repeat.filter(|r| index >= r.at) {
            let repeated = index - repeat.at;
            if repeated < self.expanded {
                return repeat.tracks.get(repeated % repeat.tracks.len());
            }
            fixed.get(index - self.expanded)
        } else {
            fixed.get(index)
        }
    }
}

/// The columns of a grid in row flow. Without a template its items share one implicit
/// column, which `grid-auto-columns` sizes (CSS Grid 2 §7.6).
pub(crate) fn grid_columns(s: &BoxStyle) -> &[GridTrackSize] {
    const AUTO: &[GridTrackSize] = &[GridTrackSize::Auto];
    match (&s.grid.columns[..], &s.grid_container.auto_tracks[0][..]) {
        ([], []) => AUTO,
        ([], [first, ..]) => core::slice::from_ref(first),
        (columns, _) => columns,
    }
}

/// Whether a grid has a template for its columns.
pub(crate) fn has_columns(s: &BoxStyle) -> bool {
    !s.grid.columns.is_empty() || s.grid_container.auto_repeat[0].is_some()
}

/// The columns of a grid of a given width. `filled` holds those that `auto-fill` repeats. `None` if
/// there are too many of them, and for `auto-fit`, whose columns without an item have no width.
#[inline]
pub(crate) fn columns_in<'a>(
    s: &'a BoxStyle,
    geom: &BoxGeometry,
    calc: &CalcTable,
    filled: &'a mut Vec<GridTrackSize>,
) -> Option<&'a [GridTrackSize]> {
    if s.grid_container.auto_repeat[0].is_none() {
        return Some(grid_columns(s));
    }
    *filled = filled_columns(s, geom, calc)?;
    Some(filled)
}

#[cold]
#[inline(never)]
fn filled_columns(
    s: &BoxStyle,
    geom: &BoxGeometry,
    calc: &CalcTable,
) -> Option<Vec<GridTrackSize>> {
    let repeat = s.grid_container.auto_repeat[0].as_ref();
    let repeat = repeat.filter(|repeat| !repeat.fit)?;
    let mut plan = RepeatPlan::default();
    while !plan.step(s, 0, geom, calc).ok()? {}
    let columns = &s.grid.columns;
    let count = plan.count(columns.len());
    let column = |at| plan.track(at as i64, columns, Some(repeat)).cloned();
    (count <= crate::simple_inline::MAX_SIMPLE_COLS).then(|| (0..count).map_while(column).collect())
}
