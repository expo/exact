//! Floats among the text of a paragraph (CSS 2 §9.5.1). One that fits beside what stands before
//! it on its line is placed there, and the line is broken again in the room left. Any other is
//! placed below the line. The pinned browser sets what counts as the line's room.
use super::*;
use exact_text::lines::{FloatPlace, Line};

/// A float with content before it, which waits for the line that holds it.
pub(super) struct Deferred {
    node: NodeKey,
    place: FloatPlace,
    /// The closing edges right after it, which count as if they stood before it.
    closing: U,
    /// An inline box opens between the last content and the float, so a break after that
    /// content leaves the float to the next line.
    opened: bool,
    /// A positioned box stands between the last content and the float.
    follows_place: bool,
    /// One stands right after it.
    precedes_place: bool,
    size: Option<(FragmentId, [U; 2])>,
}

/// The floats of a paragraph that wait for their lines, in the order of the source.
#[derive(Default)]
pub(super) struct Floats {
    waiting: alloc::collections::VecDeque<Deferred>,
    /// The widths of the edges of inline boxes read so far.
    edges: U,
    /// Where the last inline box opened.
    opened: Option<usize>,
    /// Where the last positioned box stands.
    place: Option<usize>,
    /// How many of the last floats have nothing but closing edges after them.
    last: usize,
    line: Option<Trial>,
    /// The line in hand while a float on it is measured.
    held: Option<Line>,
    /// How many of the next floats stand below the last line.
    below: usize,
}

/// A line that is broken with floats beside it before they are placed.
struct Trial {
    block: U,
    gap: (U, U),
    /// No earlier float narrows the line, so it has no better place to move to.
    full: bool,
    moved: bool,
    /// How many of the waiting floats stand beside the line.
    count: usize,
    /// What they take from either side.
    insets: [U; 2],
    /// The line in hand was broken before the last of them took its part.
    stale: bool,
    /// Where the line ends because a float fits there only without the spaces before it.
    /// Every float at that place is judged alike.
    ends: Option<usize>,
    /// The line takes no break from this one on: a float beyond it did not stay on the line.
    until: Option<usize>,
    /// The floats beside the line are placed.
    placed: bool,
}

/// What a line with floats needs next.
pub(super) enum Next {
    /// The line is broken again.
    Again,
    /// The float leads the line, which then finds its room.
    Lead {
        node: NodeKey,
        follows_place: bool,
    },
    Measure(NodeKey),
    /// The floats beside the line are placed.
    Place,
}

/// Where a line with floats was broken.
pub(super) struct LineAt {
    pub gap: (U, U),
    pub indent: U,
    /// Its top in the frame.
    pub top: U,
    pub breaks: usize,
    pub moved: bool,
}

impl Floats {
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
    pub fn add_edge(&mut self, width: U, opens_at: Option<usize>) {
        self.edges = self.edges + width;
        if opens_at.is_some() {
            self.opened = opens_at;
            self.last = 0;
        } else {
            let from = self.waiting.len() - self.last;
            for float in self.waiting.iter_mut().skip(from) {
                float.closing = float.closing + width;
            }
        }
    }
    pub fn add_content(&mut self) {
        self.last = 0;
    }
    pub fn add_place(&mut self, source: usize) {
        self.place = Some(source);
        if let Some(float) = self.waiting.back_mut() {
            float.precedes_place = float.place.source == source;
        }
    }
    pub fn has_place(&self) -> bool {
        self.place.is_some()
    }
    /// Whether a float here has nothing before it in the paragraph.
    pub fn leads(&self, source: usize) -> bool {
        source == 0 && self.edges == Z && self.waiting.is_empty()
    }
    pub fn push(&mut self, node: NodeKey, source: usize) {
        self.waiting.push_back(Deferred {
            node,
            place: FloatPlace {
                source,
                edges: self.edges,
            },
            closing: Z,
            opened: self.opened == Some(source),
            follows_place: self.place == Some(source),
            precedes_place: false,
            size: None,
        });
        self.last += 1;
    }
    pub fn held(&mut self) -> Option<Line> {
        self.held.take()
    }
    pub fn has_below(&self) -> bool {
        self.below > 0
    }
    /// The gaps of a line from `top` beside the floats that it is tried with.
    pub fn narrow(&self, top: U, mut gaps: Vec<(U, U)>) -> Vec<(U, U)> {
        if let Some([left, right]) = self.insets(top) {
            for gap in &mut gaps {
                *gap = (gap.0 + left, gap.1 - right);
            }
        }
        gaps
    }
    pub fn narrows(&self, top: U) -> bool {
        self.insets(top).is_some()
    }
    fn insets(&self, top: U) -> Option<[U; 2]> {
        let line = self.line.as_ref()?;
        (!line.placed && line.block == top && line.insets != [Z; 2]).then_some(line.insets)
    }
    /// Takes a float that stands below the last line, or follows it.
    pub fn take_next(&mut self) -> Option<NodeKey> {
        self.below = self.below.saturating_sub(1);
        self.waiting.pop_front().map(|float| float.node)
    }
    /// Keeps the size of the float that the line in hand asked for.
    pub fn measured(&mut self, child: &Child) {
        let next = self.line.as_ref().unwrap().count;
        self.waiting[next].size = child.size();
    }
}

impl Trial {
    /// Counts the next float among those beside the line.
    fn count_in(&mut self, [width, height]: [U; 2], side: usize) {
        // A float without height takes nothing from a line.
        if height > Z {
            self.insets[side] = self.insets[side] + width;
            self.stale = true;
        }
        self.count += 1;
    }
}

impl Floats {
    /// Decides the floats of a line. None once the line stands.
    pub fn decide(
        &mut self,
        f: &MeasuredBlockFrame,
        ctx: &StepContext<'_>,
        p: &Prepared,
        line: &Line,
        at: LineAt,
    ) -> Option<Next> {
        let end = p.flow.index(line.bytes.end);
        let stands_on = |float: &Deferred, ends: bool| {
            let source = float.place.source;
            // What stands between the last content and the float can still be on the line.
            let closes = || {
                let at_float = |&i: &usize| p.flow.source_start(i) >= source;
                end == p.flow.cells.len()
                    || (0..end)
                        .rev()
                        .take_while(at_float)
                        .any(|i| !float.follows_place || p.flow.cells[i].is_place())
            };
            source < line.source.end
                || source == line.source.end
                    && !line.forced
                    && (!(float.opened || float.follows_place) || ends || closes())
        };
        if self.line.as_ref().is_none_or(|it| it.block != line.block) {
            self.line = None;
            if !self.waiting.front().is_some_and(|it| stands_on(it, false)) {
                return None;
            }
            self.line = Some(Trial {
                block: line.block,
                gap: at.gap,
                full: at.gap.1 - at.gap.0 >= p.settings.width,
                moved: at.moved,
                count: 0,
                insets: [Z; 2],
                stale: false,
                ends: None,
                until: None,
                placed: false,
            });
        }
        let trial = self.line.as_mut().unwrap();
        let dir = ctx.tree.style(ctx.node).writing.direction;
        let side = |float: &Deferred| usize::from(!left(ctx.tree.style(float.node).float, dir));
        if !trial.placed {
            // Text that wrapped to the next line takes its floats along.
            let kept = (0..trial.count)
                .take_while(|&i| {
                    let float = &self.waiting[i];
                    stands_on(float, trial.ends == Some(float.place.source))
                })
                .count();
            if kept < trial.count {
                (trial.count, trial.insets, trial.ends) = (0, [Z; 2], None);
                trial.until = Some(at.breaks);
                for float in self.waiting.iter().take(kept) {
                    trial.count_in(float.size.unwrap().1, side(float));
                }
                trial.stale = false;
                return Some(Next::Again);
            }
            while let Some(float) = self.waiting.get(trial.count) {
                let source = float.place.source;
                let ended = trial.ends.is_some_and(|end| end != source);
                if trial.until.is_some() || ended || !stands_on(float, trial.ends.is_some()) {
                    break;
                }
                let used =
                    p.width_before_float(line.bytes.start, float.place, trial.gap, at.indent);
                // A line of removed spaces and positioned boxes has no height. A float after
                // the spaces stands at its top, and beside it only if it fits.
                let bare = float.place.source > line.source.start && p.is_bare(line);
                let used = used.or(bare.then_some([Z; 2]));
                let Some([whole, trimmed]) = used else {
                    self.line = None;
                    return self.waiting.pop_front().map(|float| Next::Lead {
                        node: float.node,
                        follows_place: float.follows_place,
                    });
                };
                let Some((_, [width, height])) = float.size else {
                    return Some(Next::Measure(float.node));
                };
                let clear = ctx.tree.style(float.node).clear;
                let clears = [true, false].map(|on_left| clears(clear, on_left, dir));
                // It stands no higher than an earlier float, and below those it clears.
                let lower = f.extras.as_deref().is_some_and(|ex| {
                    let edge = Some(f.origin().y + at.top);
                    ex.float_top > Some(at.top)
                        || (0..2).any(|i| clears[i] && ex.clear_bottom[i] > edge)
                }) || self.waiting.iter().take(trial.count).any(|it| {
                    it.size.is_some_and(|(_, [_, height])| height > Z) && clears[side(it)]
                });
                let room = (trial.gap.1 - trial.gap.0).max(Z)
                    - trial.insets[0]
                    - trial.insets[1]
                    - width
                    - float.closing;
                if lower || trimmed > room {
                    break;
                }
                trial.ends = trial.ends.or((whole > room).then_some(source));
                trial.count_in([width, height], side(float));
            }
            if core::mem::take(&mut trial.stale) {
                return Some(Next::Again);
            }
        }
        // A line that can end at a float leaves the positioned box after it to the next one.
        let ends_at = |float: &Deferred| {
            float.precedes_place && !line.forced && line.source.end == float.place.source
        };
        let place = end < p.flow.cells.len() && p.flow.cells[end - 1].is_place();
        let until = at
            .breaks
            .saturating_sub(usize::from(place && self.waiting.iter().any(ends_at)));
        let sooner = trial.until.is_none_or(|last| until < last) && until < at.breaks;
        let beside = !trial.placed && trial.count > 0;
        if beside || sooner {
            (trial.placed, trial.until) = (true, Some(until));
            return Some(if beside { Next::Place } else { Next::Again });
        }
        // The floats still on the line stand below it.
        self.line = None;
        let on = |it: &&Deferred| stands_on(it, false);
        self.below = self.waiting.iter().take_while(on).count();
        None
    }
}

impl Paragraph {
    /// Does what the floats of the line in hand need next.
    pub(super) fn follow(
        &mut self,
        f: &mut MeasuredBlockFrame,
        ctx: &StepContext<'_>,
        next: Next,
        line: Line,
        moved: bool,
    ) -> InlineStep {
        let placing = match next {
            Next::Again => {
                self.break_again(f);
                Ok(())
            }
            Next::Lead {
                node,
                follows_place,
            } => Child::new(f, ctx, node).map(|child| {
                self.line_start = self.line_start.keep_places(follows_place);
                self.placing = Some((child, AfterFloat::LineAgain));
            }),
            Next::Measure(node) => {
                self.moved = moved;
                self.floats.held = Some(line);
                Child::measured(f, ctx, node)
                    .map(|child| self.placing = Some((child, AfterFloat::LineGoesOn)))
            }
            Next::Place => self.place_beside(f, ctx),
        };
        match placing {
            Ok(()) => InlineStep::Work(FrameStep::Continue),
            Err(error) => InlineStep::Work(error.into()),
        }
    }

    /// Places the next float below the last line.
    pub(super) fn place_next(
        &mut self,
        f: &mut MeasuredBlockFrame,
        ctx: &StepContext<'_>,
    ) -> InlineStep {
        let node = self.floats.take_next().unwrap();
        match Child::new(f, ctx, node) {
            Ok(child) => self.placing = Some((child, AfterFloat::NextLine)),
            Err(error) => return InlineStep::Work(error.into()),
        }
        InlineStep::Work(FrameStep::Continue)
    }

    /// Places the next float beside the line in hand, or breaks the line beside them all.
    pub(super) fn place_beside(
        &mut self,
        f: &mut MeasuredBlockFrame,
        ctx: &StepContext<'_>,
    ) -> Result<(), UnitDiagnostic> {
        let trial = self.floats.line.as_mut().unwrap();
        if trial.count == 0 {
            self.break_again(f);
            return Ok(());
        }
        trial.count -= 1;
        let top = Some(self.start.y + trial.block);
        let float = self.floats.waiting.pop_front().unwrap();
        let child = Child::beside(f, ctx, float.node, float.size, top)?;
        self.placing = Some((child, AfterFloat::NextBeside));
        Ok(())
    }

    /// Breaks the line in hand again. The lines before it stay: one without height shares the
    /// top of a float, but was there first.
    pub(super) fn break_again(&mut self, f: &mut MeasuredBlockFrame) {
        self.job = LineJob::from_line(self.line_start);
        if let Some(line) = &self.floats.line {
            self.moved = line.moved;
            self.job = core::mem::take(&mut self.job).at(line.block);
            // A line that has no better place keeps its first word beside its own floats.
            if let Some(until) = line.until.or(line.full.then_some(usize::MAX)) {
                self.job = core::mem::take(&mut self.job).stay(until);
            }
        }
        if let Some(ex) = f.extras.as_deref_mut() {
            ex.dirty_exclusions |= ex.bands_from != self.bands_before;
            ex.bands_from = self.bands_before;
        }
    }
}
