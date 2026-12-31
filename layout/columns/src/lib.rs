//! Multi-column formatting (LLP 1186): block flow lays the content out once
//! at the column width, unbroken; each column is cut from that layout.
#![forbid(unsafe_code)]

mod balance;
mod cut;
mod intrinsic;
mod positioned_flow;
mod record;
mod scope;

use cut::Resume;
use exact_layout::*;
use exact_layout_block::BlockMetrics;

type U = LayoutUnit;
const ZERO: U = U::ZERO;
const PIXEL: U = U::from_raw(U::SCALE);

fn refuse_step(reason: &'static str) -> FrameStep {
    FrameStep::Refuse(LayoutRefusal::UnsupportedFragmentation(reason))
}

fn fixed_static_block(style: &BoxStyle) -> bool {
    style.display == Display::Block
        && !style.is_scroll_container()
        && !style.establishes_columns()
        && style.size.iter().all(|s| matches!(s, LengthValue::Px(_)))
}

pub fn register_columns(registry: &mut SolverRegistry) {
    registry.columns = columns_factory;
}

pub fn columns_factory(
    _: NodeKey,
    kind: &QuestionKind,
) -> Result<Box<dyn SolverFrame>, LayoutRefusal> {
    let space = match kind {
        QuestionKind::Layout(space) | QuestionKind::Measure(space) => space,
        QuestionKind::Intrinsic(input) => {
            return Ok(Box::new(intrinsic::Intrinsic::new(*input)));
        }
    };
    Ok(Box::new(Columns::new(
        space.clone(),
        matches!(kind, QuestionKind::Measure(_)),
    )))
}

struct Tracks {
    width: U,
    count: i64,
    advance: i64,
}

impl Tracks {
    fn new(
        inline: U,
        gaps: impl Fn(i64) -> i64,
        style: ColumnStyle,
    ) -> Result<Self, LayoutRefusal> {
        let gap = gaps(1);
        let inline = i64::from(inline.raw());
        let preferred = style.width.map(|width| i64::from(width.raw()));
        let authored_count = style.count.map(|count| i64::from(count.get()));
        let count = match (preferred, authored_count) {
            (Some(width), count) if width >= 0 => {
                let fit = ((inline + gap) / (width.max(64) + gap)).max(1);
                count.map_or(fit, |n| n.min(fit))
            }
            (None, Some(count)) => count,
            _ => return Err(LayoutRefusal::UnsupportedSpace),
        };
        let remaining = (inline - gaps(count - 1)).max(0);
        Ok(Self {
            width: unit(remaining / count),
            count,
            advance: remaining + gaps(count),
        })
    }

    fn offset(&self, index: u32) -> U {
        let numerator = i128::from(self.advance) * i128::from(index);
        let count = i128::from(self.count);
        unit(i64::try_from((numerator + count / 2) / count).unwrap_or(i64::MAX))
    }
}

fn unit(raw: i64) -> U {
    LayoutSum::from_raw(raw).saturate_to_unit()
}

/// The font size in whole pixels, halves up, as Chromium takes a `normal` gap.
fn whole_pixels(font: f32) -> Result<U, LayoutRefusal> {
    let size = U::saturating_from_f64(f64::from(font), Rounding::Trunc)
        .map_err(LayoutRefusal::InvalidLength)?;
    Ok(U::from_raw(size.raw().saturating_add(32) & !63))
}

/// One column gap as its terms against the inline size, not yet summed: the sum of
/// several gaps is resolved before it is truncated (LLP 1186 §1.2, column track width).
/// A percentage and its `calc()` spelling are one gap; a negative gap is none.
#[derive(Clone, Copy)]
pub(crate) struct Gap(CalcExpression, U);

impl Gap {
    pub(crate) fn new(
        value: LengthValue,
        font: f32,
        inline: U,
        calc: &CalcTable,
    ) -> Result<Self, LayoutRefusal> {
        let mut terms = match value {
            LengthValue::Auto => CalcExpression::pixels(whole_pixels(font)?.to_f64()),
            LengthValue::Keyword(k) => return Err(LayoutRefusal::UnlinkedSolver(k.name())),
            // A comparison entry resolves through the shared resolver.
            LengthValue::Calc(id) if calc.get(id).fraction.is_infinite() => CalcExpression::pixels(
                exact_layout::resolve_length(value, Some(inline), calc)
                    .map_err(LayoutRefusal::InvalidLength)?
                    .map_or(f64::NAN, |v| v.to_f64()),
            ),
            _ => value.sum(calc).unwrap_or_default(),
        };
        let px = terms.at(inline);
        if !px.is_finite() {
            return Err(LayoutRefusal::InvalidLength(UnitDiagnostic::NanInput));
        }
        if px < 0. {
            terms = CalcExpression::default();
        }
        Ok(Self(terms, inline))
    }

    /// The raw units of `count` gaps: their sum, toward zero, held to the unit's
    /// range. The authored percentage is multiplied by the count before its one
    /// division, and the whole units of each term are added as integers, so no
    /// product of an already rounded gap decides the last unit.
    pub(crate) fn sum(self, count: i64) -> i64 {
        let Self(terms, inline) = self;
        let (whole, part) = terms.percent.sum_against(inline, count);
        let n = count as f64;
        let rest = terms.px * 64. * n + terms.fraction * (f64::from(inline.raw()) * n);
        let low = rest.floor();
        let carry = if rest == low {
            0.
        } else {
            (rest - low + part).floor()
        };
        let sum = whole
            .saturating_add(low as i128)
            .saturating_add(carry as i128);
        sum.clamp(0, i128::from(U::MAX.raw())) as i64
    }
}

fn spans(style: &BoxStyle) -> bool {
    style.column_style().spans_all
        && !exact_layout_block::positioned(style)
        && style.float == FloatSide::None
        && matches!(
            style.display,
            Display::Block | Display::Flex | Display::Grid
        )
}

// Every row before a spanner balances, even with column-fill: auto.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    BeforeSpanner,
    Final(ColumnFill),
}

impl RowKind {
    fn new(style: &BoxStyle, before_spanner: bool) -> Self {
        if before_spanner {
            Self::BeforeSpanner
        } else {
            Self::Final(style.column_style().fill)
        }
    }

    fn balances(self) -> bool {
        self != Self::Final(ColumnFill::Auto)
    }

    fn moves_edge_float(self) -> bool {
        self != Self::Final(ColumnFill::Balance)
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Start,
    Measure,
    Balance,
    Column,
    Flow(Box<positioned_flow::Placement>),
    Spanner,
    Position(U),
    Release,
}

struct PreviousRow {
    origin: U,
    height: U,
    last: u32,
    first: bool,
}

#[derive(Default)]
struct Columns {
    space: ConstraintSpace,
    measure: bool,
    metrics: BlockMetrics,
    tracks: Option<Tracks>,
    phase: Phase,
    size: LayoutSize,
    available_block: U,
    row_height: U,
    sequential_extent: Option<U>,
    /// The unbroken column content every column is cut from.
    content: Option<FragmentId>,
    /// The runs of top-level children between column spanners; the
    /// spanner after a run is the child at its end.
    segments: Vec<std::ops::Range<usize>>,
    segment: usize,
    /// Where the current row of columns starts, below the content edge.
    row: U,
    previous_row: Option<PreviousRow>,
    resume: Resume,
    column: u32,
    /// The columns of the container's last cut this layout may take back,
    /// and the record of this cut, a column at a time.
    retained: Option<record::Retained>,
    balancer: Option<balance::Balancer>,
    row_block: Option<cut::ConstrainedBlock>,
    /// Absolutely positioned boxes the content holds: placed here against
    /// this container's padding box once its size is known, or passed on.
    positioned: std::collections::VecDeque<OutOfFlow>,
    position: Option<exact_layout_block::positioned::PositionedBox>,
    exported: Vec<OutOfFlow>,
    record: Vec<RecordedColumn>,
    forced: bool,
    children: Vec<PlacedChild>,
    flow_containers: positioned_flow::FlowContainers,
    placed_containers: Vec<(usize, u32)>,
    static_anchors: std::collections::HashMap<NodeKey, (usize, LayoutPoint)>,
    soft_edges: positioned_flow::SoftEdges,
    refs: Vec<FragmentId>,
    arena: Option<FragmentArena>,
    scroll: ScrollContent,
    /// The final scrollport determines which child rectangles are reachable.
    scrolled: std::collections::VecDeque<(LayoutRect, LayoutPoint)>,
    baselines: Baselines,
    root: Option<FragmentId>,
}

/// `bounds` with the overflow of `child` at `offset`. An empty rectangle adds nothing (CSS Overflow 3
/// §2.2), such as that of a space that hangs at the end of a line.
fn include_overflow(
    bounds: LayoutRect,
    child: &Fragment,
    style: &BoxStyle,
    offset: LayoutPoint,
) -> LayoutRect {
    let mut rect = child.overflow_for_parent(style);
    if !has_scrollable_area(rect) {
        return bounds;
    }
    rect.x = rect.x + offset.x;
    rect.y = rect.y + offset.y;
    cut::union(bounds, rect)
}

fn include_baselines(group: &mut Baselines, child: &Fragment, style: &BoxStyle, y: U) {
    if style.float == FloatSide::None && !exact_layout_block::positioned(style) {
        if group.first.is_none() {
            group.first = child.baselines.first.map(|b| y + b);
        }
        if let Some(last) = child.baselines.last {
            group.last = Some(y + last);
        }
    }
}

fn alignment_divisor(style: &BoxStyle) -> i32 {
    // Columns never move past the start edge, so `safe` and `unsafe` change nothing.
    match style.align_content.split_safe().0.split_unsafe().0 {
        AlignContent::End | AlignContent::FlexEnd => 1,
        AlignContent::Center | AlignContent::SpaceAround | AlignContent::SpaceEvenly => 2,
        _ => 0,
    }
}

impl Columns {
    fn new(space: ConstraintSpace, measure: bool) -> Self {
        let mut this = Self::default();
        this.space = space;
        this.measure = measure;
        this
    }

    /// The unbroken column content: block flow at the column width with an
    /// unbounded column offer.
    fn ask_content(&self, ctx: &StepContext<'_>) -> FrameStep {
        let width = self.tracks.as_ref().unwrap().width;
        let space = ConstraintSpace {
            available: [Available::Definite(width), Available::MaxContent],
            percent_basis: [
                Some(width),
                self.metrics.inner(1).filter(|_| self.metrics.definite[1]),
            ],
            fragmentainer: Some(Fragmentainer {
                available_block: U::MAX,
                break_rules: BreakRules::COLUMN_CONTENT,
            }),
            writing: self.space.writing,
            env: self.space.env,
            ..ConstraintSpace::default()
        };
        FrameStep::Ask(Question {
            solver: Solver::Block,
            node: ctx.node,
            kind: if self.measure {
                QuestionKind::Measure(space)
            } else {
                QuestionKind::Layout(space)
            },
        })
    }

    fn start(&mut self, ctx: &StepContext<'_>) -> Result<FrameStep, LayoutRefusal> {
        let style = ctx.tree.style(ctx.node);
        scope::column_item(ctx.tree, ctx.node)?;
        if self.space.fragmentainer.is_some() {
            return Err(LayoutRefusal::UnsupportedFragmentation(
                "nested column offer",
            ));
        }
        if alignment_divisor(style) != 0
            && ctx
                .tree
                .children(ctx.node)
                .iter()
                .any(|&child| ctx.tree.style(child).size[1].is_percentage())
        {
            return Err(LayoutRefusal::UnsupportedFragmentation(
                "aligned columns with percentage block sizes",
            ));
        }
        let calc = ctx.tree.calc_table();
        if style.size_containment().is_some()
            && self.space.fixed[0].is_none()
            && self.space.needs_intrinsic_inline(style)
        {
            let Some(answer) = ctx.child else {
                return Ok(FrameStep::Ask(Question {
                    node: ctx.node,
                    solver: Solver::Columns,
                    kind: QuestionKind::Intrinsic(IntrinsicInput {
                        ignore_preferred_inline_size: true,
                        ignore_inline_bounds: true,
                        ..self
                            .space
                            .intrinsic_input(ctx.tree.epoch(ctx.node), HeightKnown::First)
                    }),
                }));
            };
            let FrameAnswer::Intrinsic(sizes) = answer? else {
                return Err(LayoutRefusal::UnsupportedSpace);
            };
            let metrics = BlockMetrics::new(style, &self.space, calc)?;
            let (width, definite) = metrics.fit_inline(style, &self.space, calc, sizes)?;
            self.space.fixed[0] = Some((width, Definite(definite)));
        }
        self.metrics = BlockMetrics::new(style, &self.space, calc)?;
        let inline = self
            .metrics
            .inner(0)
            .ok_or(LayoutRefusal::UnsupportedFragmentation(
                "indefinite column width",
            ))?;
        self.size.width = self.metrics.used(0, ZERO);
        let gap = Gap::new(
            style.column_style().gap,
            ctx.tree.text_style(ctx.node).font.size,
            inline,
            calc,
        )?;
        self.tracks = Some(Tracks::new(
            inline,
            |count| gap.sum(count),
            *style.column_style(),
        )?);
        self.arena = Some(ctx.arena.clone());
        self.phase = Phase::Measure;
        Ok(self.ask_content(ctx))
    }

    fn balances_row(&self, style: &BoxStyle) -> bool {
        RowKind::new(style, self.segment + 1 < self.segments.len()).balances()
    }

    /// Returns the row height or starts a search for it in `self.balancer`.
    fn row_block_size(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        segment: &std::ops::Range<usize>,
        start: &Resume,
    ) -> Result<Option<U>, LayoutRefusal> {
        let style = ctx.tree.style(ctx.node);
        self.row_block = None;
        self.flow_containers.clear();
        let overflow = balance::RowOverflow {
            visible: style.column_style().fill == ColumnFill::Auto
                && self.metrics.inner(1).is_none(),
        };
        let end = content
            .children
            .iter()
            .enumerate()
            .filter(|(i, _)| segment.contains(i))
            .filter_map(|(_, c)| {
                let f = ctx.arena.borrow(c.fragment);
                let child_style = ctx.tree.style(f.node);
                let (height, container) = overflow.height(ctx, *c, &f, child_style);
                if let Some(container) = container {
                    self.flow_containers.insert(f.node, container);
                }
                (!exact_layout_block::positioned(child_style)).then(|| c.offset.y + height)
            })
            .max();
        let Some(end) = end else {
            return Ok(Some(ZERO));
        };
        let natural = (end - start.start()).max(ZERO);
        let cap = self.metrics.clamp(1, U::MAX) - self.metrics.edges[1] - self.row;
        let remaining = self.metrics.inner(1).map(|inner| inner - self.row);
        // A sequentially filled last row with an automatic height is as
        // tall as its content, under a pixel as well; a definite height
        // gets columns of at least a pixel, so content always advances.
        if !self.balances_row(style) {
            self.sequential_extent =
                (remaining.is_none() || alignment_divisor(style) != 0).then_some(ZERO);
            return Ok(Some(match remaining {
                Some(remaining) => remaining.max(PIXEL),
                None if natural < PIXEL => natural,
                None => natural.min(cap).max(PIXEL),
            }));
        }
        let maximum = remaining.unwrap_or(cap).max(PIXEL);
        self.row_block = cut::ConstrainedBlock::new(ctx, content, segment, start.start(), maximum)?;
        let end = self
            .row_block
            .as_ref()
            .map_or(end, |block| block.unbroken.max(end));
        self.balancer = Some(balance::Balancer::new(
            segment.clone(),
            start.clone(),
            end,
            maximum,
            self.tracks.as_ref().unwrap().count,
            overflow,
        ));
        Ok(None)
    }

    /// Starts the current row: its first continuation and block size.
    fn start_row(&mut self, ctx: &StepContext<'_>) -> FrameStep {
        let content = ctx.arena.borrow(self.content.unwrap());
        let segment = self.segments[self.segment].clone();
        let start = match self.segment {
            0 => Resume::default(),
            _ => match Resume::segment(ctx, &content, segment.start) {
                Ok(start) => start,
                Err(reason) => return FrameStep::Refuse(reason),
            },
        };
        let sized = self.row_block_size(ctx, &content, &segment, &start);
        drop(content);
        match sized {
            Ok(Some(block)) => self.begin_columns(ctx, block, start),
            Ok(None) => {
                self.phase = Phase::Balance;
                FrameStep::Continue
            }
            Err(reason) => FrameStep::Refuse(reason),
        }
    }

    /// One step of the balancing search: one cut.
    fn balance_step(&mut self, ctx: &StepContext<'_>, budget: &mut Budget) -> FrameStep {
        let content = ctx.arena.get(self.content.unwrap());
        let balancer = self.balancer.as_mut().unwrap();
        #[cfg(debug_assertions)]
        {
            budget.layout_work.column_answers += 1;
        }
        let _ = &budget;
        match balancer.step(
            ctx,
            &content,
            self.row_block.as_ref(),
            &mut self.flow_containers,
        ) {
            Ok(None) => FrameStep::Continue,
            Ok(Some(block)) => {
                let start = self.balancer.take().unwrap().start();
                self.begin_columns(ctx, block, start)
            }
            Err(reason) => FrameStep::Refuse(reason),
        }
    }

    fn placement(&self, style: &BoxStyle) -> ColumnPlacement {
        if self.balances_row(style) {
            let count = self.tracks.as_ref().unwrap().count;
            if count > 1 {
                ColumnPlacement::BalancedTracks { pair: count == 2 }
            } else {
                ColumnPlacement::Standard
            }
        } else if self.metrics.inner(1).is_none() {
            ColumnPlacement::NaturalSequential
        } else if self.metrics.definite[1] {
            ColumnPlacement::DefiniteSequential
        } else {
            ColumnPlacement::Standard
        }
    }

    fn cut_context(&self, ctx: &StepContext<'_>) -> ColumnCutContext {
        ColumnCutContext {
            style_epoch: ctx.tree.style_epoch(ctx.node),
            placement: self.placement(ctx.tree.style(ctx.node)),
            parent_display: ctx.tree.parent(ctx.node).map(|p| ctx.tree.style(p).display),
            parallel_row: cut::parallel_row(ctx.tree, ctx.node),
            constrained_maximum: self.row_block.as_ref().map(|b| b.maximum),
        }
    }

    /// The row's block size is known: its columns are cut from `start`.
    fn begin_columns(&mut self, ctx: &StepContext<'_>, block: U, start: Resume) -> FrameStep {
        if self.segments.len() != 1 && alignment_divisor(ctx.tree.style(ctx.node)) != 0 {
            return refuse_step("alignment across column spanners");
        }
        self.row_height = block;
        let block = if block > ZERO && self.balances_row(ctx.tree.style(ctx.node)) {
            block.max(PIXEL)
        } else {
            block
        };
        self.available_block = block;
        self.resume = start;
        self.column = 0;
        self.phase = Phase::Column;
        if self.segments.len() == 1 {
            let content = ctx.arena.borrow(self.content.unwrap());
            let width = self.tracks.as_ref().unwrap().width;
            self.retained =
                record::Retained::new(ctx, &content, width, block, self.cut_context(ctx));
        }
        FrameStep::Continue
    }

    /// Ends the current row and asks for the spanner after it, if any.
    fn end_row(&mut self, ctx: &StepContext<'_>, _budget: &mut Budget) -> FrameStep {
        let style = ctx.tree.style(ctx.node);
        let divisor = alignment_divisor(style);
        let used = self
            .sequential_extent
            .take()
            .filter(|_| {
                if self.metrics.inner(1).is_some() {
                    self.column == 0
                } else {
                    self.column > 0 || divisor != 0
                }
            })
            .map_or(self.row_height, |extent| extent.min(self.row_height));
        let shift = if divisor == 0 {
            ZERO
        } else {
            let space = self.metrics.used(1, used) - self.metrics.edges[1];
            U::from_raw((space - used).max(ZERO).raw() / divisor)
        };
        let starts = self.static_starts(ctx);
        if !self.placed_containers.is_empty() {
            self.phase = Phase::Flow(Box::new(positioned_flow::Placement::new(
                starts, used, shift,
            )));
            return FrameStep::Continue;
        }
        self.finish_row(ctx, shift, used, &starts, _budget)
    }

    fn finish_row(
        &mut self,
        ctx: &StepContext<'_>,
        shift: U,
        used: U,
        starts: &positioned_flow::StaticStarts,
        _budget: &mut Budget,
    ) -> FrameStep {
        let style = ctx.tree.style(ctx.node);
        if shift != ZERO {
            for placed in &mut self.children {
                placed.offset.y = placed.offset.y + shift;
            }
            self.baselines.first = self.baselines.first.map(|b| b + shift);
            self.baselines.last = self.baselines.last.map(|b| b + shift);
            self.scroll.shift_block(shift);
            self.row = self.row + shift;
        }
        let tracks = self.tracks.as_ref().unwrap();
        if self.metrics.definite[1] && i64::from(self.column) >= tracks.count && tracks.width > ZERO
        {
            let origin = self.position(style);
            #[cfg(debug_assertions)]
            let before = self.scroll.visits();
            self.scroll.include(
                LayoutRect {
                    width: tracks.width,
                    height: self.available_block,
                    ..Default::default()
                },
                origin,
            );
            #[cfg(debug_assertions)]
            {
                _budget.layout_work.column_overflow_tracks += self.scroll.visits() - before;
            }
        }
        if (self.column > 0 || self.segments.len() > 1) && style.is_scroll_container() {
            // End padding follows the last anonymous column. A box wider
            // than its track contributes only its visible overflow.
            self.scroll.include_flow(
                self.position(style),
                LayoutSize {
                    width: tracks.width,
                    height: if self.segments.len() > 1 {
                        self.metrics
                            .inner(1)
                            .map_or(self.available_block, |extent| {
                                self.available_block.min((extent - self.row).max(ZERO))
                            })
                    } else {
                        used
                    },
                },
                LayoutSides::default(),
                self.metrics.padding,
                style.writing.reversed_physical_axes(),
            );
        }
        let row_origin = self.row;
        self.row = self.row + used;
        let segment = self.segments[self.segment].clone();
        let content = ctx.arena.borrow(self.content.unwrap());
        let Some(spanner) = content.children.get(segment.end) else {
            return self.start_positioning(ctx, &content, row_origin, shift, starts, _budget);
        };
        // Even an empty row has a one-pixel column for positioned
        // children. Consecutive spanners have no column between them.
        if self.segment == 0 || !segment.is_empty() {
            self.previous_row = Some(PreviousRow {
                origin: row_origin,
                height: used.max(PIXEL),
                last: self.column,
                first: self.segment == 0,
            });
        }
        let node = ctx.arena.borrow(spanner.fragment).node;
        let style = ctx.tree.style(node);
        if !matches!(
            style.display,
            Display::Block | Display::Flex | Display::Grid
        ) {
            return refuse_step("a column spanner that is not a block, flex or grid container");
        }
        let inline = self.metrics.inner(0).unwrap();
        let space = ConstraintSpace {
            available: [Available::Definite(inline), Available::MaxContent],
            percent_basis: [Some(inline), None],
            new_formatting_context: true,
            writing: style.writing,
            env: self.space.env,
            ..ConstraintSpace::default()
        };
        self.phase = Phase::Spanner;
        FrameStep::Ask(Question {
            solver: exact_layout_block::solver(style),
            node,
            kind: if self.measure {
                QuestionKind::Measure(space)
            } else {
                QuestionKind::Layout(space)
            },
        })
    }

    /// Places a spanner across the full content width below its row, and
    /// starts the row after it.
    fn place_spanner(&mut self, ctx: &StepContext<'_>, budget: &mut Budget) -> FrameStep {
        let Some(Ok(FrameAnswer::Layout(id))) = ctx.child else {
            unreachable!()
        };
        let fragment = ctx.arena.borrow(id);
        let spanner = ctx.tree.style(fragment.node);
        let inline = self.metrics.inner(0).unwrap();
        let margin =
            match exact_layout_block::sides(spanner.margin, Some(inline), ctx.tree.calc_table()) {
                Ok(margin) => margin,
                Err(error) => return error.into(),
            };
        let x = match ctx.tree.style(ctx.node).writing.direction {
            Direction::Ltr => margin.left,
            Direction::Rtl => inline - fragment.size.width - margin.right,
        };
        let height = fragment.size.height;
        drop(fragment);
        let origin = LayoutPoint {
            x: self.metrics.start.x + x,
            y: self.metrics.start.y + self.row + margin.top,
        };
        let placed = PlacedChild {
            offset: LayoutPoint::default(),
            fragment: id,
        };
        self.place(ctx, origin, placed, budget);
        self.row = self.row + margin.top + height + margin.bottom;
        self.segment += 1;
        self.start_row(ctx)
    }

    fn position(&self, style: &BoxStyle) -> LayoutPoint {
        let tracks = self.tracks.as_ref().unwrap();
        let advance = tracks.offset(self.column);
        let x = match style.writing.direction {
            Direction::Ltr => advance,
            Direction::Rtl => self.metrics.inner(0).unwrap() - tracks.width - advance,
        };
        LayoutPoint {
            x: x + self.metrics.start.x,
            y: self.metrics.start.y + self.row,
        }
    }

    fn place(
        &mut self,
        ctx: &StepContext<'_>,
        offset: LayoutPoint,
        child: PlacedChild,
        _budget: &mut Budget,
    ) {
        ctx.arena.retain(child.fragment);
        let fragment = ctx.arena.borrow(child.fragment);
        if let Some(height) = &mut self.sequential_extent {
            *height = (*height).max(child.offset.y + fragment.size.height);
        }
        let child_style = ctx.tree.style(fragment.node);
        let rect = fragment.overflow_for_parent(child_style);
        let offset = LayoutPoint {
            x: offset.x + child.offset.x,
            y: offset.y + child.offset.y,
        };
        include_baselines(&mut self.baselines, &fragment, child_style, offset.y);
        self.refs.push(child.fragment);
        self.children.push(PlacedChild { offset, ..child });
        if fragment.index == 0 && child_style.display == Display::Block {
            for entry in fragment.out_of_flow.iter() {
                if cut::box_parent(ctx.tree, entry.node) == Some(fragment.node)
                    && entry.containing_block.is_none()
                    && (fragment.size.height == ZERO
                        || entry.static_position.y == ZERO
                            && fixed_static_block(ctx.tree.style(entry.node)))
                {
                    #[cfg(debug_assertions)]
                    {
                        _budget.layout_work.column_static_anchors += 1;
                    }
                    self.static_anchors
                        .insert(entry.node, (self.children.len() - 1, entry.static_position));
                }
            }
        }
        if child_style.position == Position::Relative
            && self.record_flow_piece(ctx, &fragment, child_style, child.offset.y)
        {
            return;
        }
        self.include_overflow(ctx, rect, offset);
    }

    fn include_overflow(&mut self, ctx: &StepContext<'_>, rect: LayoutRect, offset: LayoutPoint) {
        if ctx.tree.style(ctx.node).is_scroll_container() {
            self.scrolled.push_back((rect, offset));
        } else {
            self.scroll.include(rect, offset);
        }
    }

    /// The rows are done: the size is final, so the positioned boxes the
    /// content holds can be placed.
    fn start_positioning(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        row_origin: U,
        shift: U,
        starts: &positioned_flow::StaticStarts,
        _budget: &mut Budget,
    ) -> FrameStep {
        self.size.height = self.metrics.used(1, self.row);
        let tracks = self.tracks.as_ref().unwrap();
        let style = ctx.tree.style(ctx.node);
        let origin = self.metrics.start;
        let direct_edges =
            Self::direct_positions(ctx, content, std::mem::take(&mut self.soft_edges));
        for e in content.out_of_flow.iter() {
            let tree = ctx.tree;
            let positioned = tree.style(e.node);
            let inset = positioned.inset;
            let auto =
                |a: usize, b: usize| inset[a] == LengthValue::Auto && inset[b] == LengthValue::Auto;
            if self.segments.len() != 1 && (auto(0, 2) || auto(1, 3)) {
                return refuse_step("static position across column spanners");
            }
            let mut e = e.clone();
            let y = e.static_position.y;
            let anchor = (auto(0, 2)
                && auto(1, 3)
                && e.containing_block.is_none()
                && ((tree.children(e.node).is_empty() && tree.text(e.node).is_empty())
                    || fixed_static_block(positioned))
                && !positioned.establishes_columns()
                && !positioned.size.iter().any(|v| v.is_percentage())
                && tree
                    .parent(e.node)
                    .is_none_or(|p| !tree.style(p).establishes_columns()))
            .then(|| self.static_anchors.get(&e.node))
            .flatten();
            if let Some(&(index, local)) = anchor {
                #[cfg(debug_assertions)]
                {
                    _budget.layout_work.column_static_anchors += 1;
                }
                let anchor = self.children[index].offset;
                e.static_position = LayoutPoint {
                    x: anchor.x + local.x,
                    y: anchor.y + local.y,
                };
            } else if auto(0, 2) || auto(1, 3) {
                // An unanchored static position at an unforced break
                // belongs to the preceding column.
                let direct = cut::box_parent(tree, e.node) == Some(ctx.node);
                let plain =
                    direct && tree.children(e.node).is_empty() && tree.text(e.node).is_empty();
                if positioned.establishes_columns()
                    && positioned.size[1] == LengthValue::Auto
                    && auto(0, 2)
                    && auto(1, 3)
                {
                    if !tree.children(e.node).is_empty() && style.size[1] == LengthValue::Auto {
                        return refuse_step(
                            "automatic static position of an intrinsically balanced column container",
                        );
                    }
                    if scope::nested_positioned_height(tree, e.node) {
                        return refuse_step(
                            "static column position with a nested position-dependent track height",
                        );
                    }
                }
                let block_static = fixed_static_block(positioned)
                    && style.column_style().fill == ColumnFill::Auto
                    && auto(0, 2)
                    && auto(1, 3)
                    && e.containing_block.is_none()
                    && cut::box_parent(tree, e.node)
                        .is_some_and(|p| tree.style(p).display == Display::Block);
                let anchor = starts.get(&e.node);
                let after = !direct
                    && auto(0, 2)
                    && matches!(anchor, Some(positioned_flow::StaticStart::After(_)));
                let (column, local) = if self.forced || after {
                    let Some(anchor) = anchor else {
                        return refuse_step(
                            "static position inside a block split by a forced break",
                        );
                    };
                    anchor.resolve(&self.record, y)
                } else if let Some(&(column, delta)) =
                    direct_edges.get(&e.node).filter(|_| plain && auto(0, 2))
                {
                    (column, y + delta)
                } else {
                    let in_first =
                        auto(0, 2) && matches!(anchor, Some(positioned_flow::StaticStart::In(0)));
                    let i = self
                        .record
                        .partition_point(|r| {
                            #[cfg(debug_assertions)]
                            {
                                _budget.layout_work.column_static_probes += 1;
                            }
                            r.start < y || (r.start == y && !plain && !block_static && !in_first)
                        })
                        .saturating_sub(1);
                    (i as u32, y - self.record.get(i).map_or(ZERO, |r| r.start))
                };
                if column > 0 && !plain && !block_static {
                    return refuse_step(
                        "static position of a nested box or subtree past the first column",
                    );
                }
                let step = tracks.offset(column);
                let x = match style.writing.direction {
                    Direction::Ltr => step,
                    Direction::Rtl => self.metrics.inner(0).unwrap() - tracks.width - step,
                };
                e.static_position.x = e.static_position.x + origin.x + x;
                e.static_position.y = origin.y + row_origin + local;
            }
            if let Some(cb) = &mut e.containing_block {
                cb.padding_box.x = cb.padding_box.x + origin.x;
                cb.padding_box.y = cb.padding_box.y + origin.y;
            }
            self.positioned.push_back(e);
        }
        self.phase = Phase::Position(shift);
        FrameStep::Continue
    }

    fn position_step(&mut self, ctx: &StepContext<'_>, budget: &mut Budget) -> FrameStep {
        use exact_layout_block::positioned::{PositionedBox, PositionedStep};
        if self.position.is_none() {
            let Some(e) = self.positioned.pop_front() else {
                return self.publish(ctx);
            };
            let style = ctx.tree.style(ctx.node);
            let child = ctx.tree.style(e.node);
            let contains = e.containing_block.is_some()
                || self.space.layout_root
                || ctx.tree.parent(ctx.node).is_none()
                || style.contains_positioned(child.position);
            if !contains {
                self.exported.push(e);
                return FrameStep::Continue;
            }
            let b = style.padding_edge_inset();
            let cb = PositioningContainer {
                padding_box: LayoutRect {
                    x: b.left,
                    y: b.top,
                    width: self.size.width - b.left - b.right,
                    height: self.size.height - b.top - b.bottom,
                },
                writing: style.writing,
                scrolls: style.scrolls_to_low_edge(),
            };
            let solver = exact_layout_block::solver(child);
            match PositionedBox::new(e, solver, cb, self.space.env, ctx.tree) {
                Ok(position) => self.position = Some(position),
                Err(error) => return error.into(),
            }
        }
        match self.position.as_mut().unwrap().step(ctx) {
            PositionedStep::Ask(question) => FrameStep::Ask(question),
            PositionedStep::Place(id, offset) => {
                self.position = None;
                let placed = PlacedChild {
                    offset: LayoutPoint::default(),
                    fragment: id,
                };
                self.place(ctx, offset, placed, budget);
                FrameStep::Continue
            }
        }
    }

    fn publish(&mut self, ctx: &StepContext<'_>) -> FrameStep {
        let style = ctx.tree.style(ctx.node);
        if let Err(reason) = scope::column_baseline(ctx, &self.record) {
            return FrameStep::Refuse(reason);
        }
        let width = self.tracks.as_ref().unwrap().width;
        if width == ZERO && self.column != 0 {
            let last = self.position(style);
            let first = self.metrics.start.x
                + match style.writing.direction {
                    Direction::Ltr => ZERO,
                    Direction::Rtl => self.metrics.inner(0).unwrap(),
                };
            let x = first.min(last.x);
            self.scroll.include(
                LayoutRect {
                    width: first.max(last.x) - x,
                    height: self.available_block,
                    ..LayoutRect::default()
                },
                LayoutPoint {
                    x,
                    y: last.y - self.available_block,
                },
            );
        }
        let axes = style.writing.reversed_physical_axes();
        let (scroll, overflow) = self.scroll.finish_box(style, self.size, axes);
        let id = ctx.arena.insert(Fragment {
            node: ctx.node,
            key: ctx.key.unwrap(),
            size: self.size,
            baselines: self.baselines,
            children: std::mem::take(&mut self.children).into(),
            padding: self.metrics.padding,
            border: style.border,
            scroll,
            overflow,
            proof: if self.metrics.definite[1] {
                HeightProof::Definite
            } else {
                HeightProof::Measured
            },
            provisional: ctx.provisional,
            out_of_flow: std::mem::take(&mut self.exported).into(),
            ..Fragment::default()
        });
        self.root = Some(id);
        self.phase = Phase::Release;
        let record = (self.segments.len() == 1).then(|| ColumnRecord {
            node: ctx.node,
            content: self.content.unwrap(),
            column_width: self.tracks.as_ref().unwrap().width,
            block_size: self.available_block,
            context: self.cut_context(ctx),
            columns: std::mem::take(&mut self.record),
        });
        // The record is this frame's own and names only fragments it holds.
        let _ = ctx.arena.set_column_record(ctx.node, record);
        FrameStep::Continue
    }

    /// Places a column taken back from the record, if the record holds the
    /// current one.
    fn take_back(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        budget: &mut Budget,
    ) -> Option<FrameStep> {
        let retained = self.retained.as_mut()?;
        let (column, next) = match retained.tail {
            Some(m) => {
                retained.tail = Some(m + 1);
                retained.column(m, self.column, ctx.node)?
            }
            None if !retained.prefix_done => {
                retained.prefix_column(ctx, content, self.column as usize, &self.resume)?
            }
            None => return None,
        };
        #[cfg(debug_assertions)]
        {
            let mut pieces = column.pieces.iter();
            assert!(
                pieces.all(|piece| ctx.arena.contains(piece.fragment)),
                "a column record dropped before the layout that reads it is finished"
            );
            budget.layout_work.column_retained += column.pieces.len() as u32;
        }
        let _ = &budget;
        let position = self.position(ctx.tree.style(ctx.node));
        for child in &column.pieces {
            self.place(ctx, position, *child, budget);
        }
        self.record_column(ctx, content, column);
        Some(match next {
            Some(next) => {
                self.column = self.column.checked_add(1).expect("column ordinal overflow");
                self.resume = next;
                FrameStep::Continue
            }
            None => self.end_row(ctx, budget),
        })
    }
}

impl SolverFrame for Columns {
    fn step(&mut self, ctx: &mut StepContext<'_>, budget: &mut Budget) -> FrameStep {
        if !budget.charge(1) {
            return FrameStep::Continue;
        }
        let style = ctx.tree.style(ctx.node);
        match self.phase {
            Phase::Start => self.start(ctx).unwrap_or_else(FrameStep::Refuse),
            Phase::Measure => {
                let Some(Ok(FrameAnswer::Layout(id))) = ctx.child else {
                    unreachable!()
                };
                ctx.arena.retain(id);
                self.refs.push(id);
                self.content = Some(id);
                let content = ctx.arena.borrow(id);
                if content.lines.is_some() {
                    return refuse_step("the multi-column container's own text");
                }
                let mut first = 0;
                for (i, child) in content.children.iter().enumerate() {
                    let style = ctx.tree.style(ctx.arena.borrow(child.fragment).node);
                    if spans(style) {
                        self.segments.push(first..i);
                        first = i + 1;
                    }
                }
                self.segments.push(first..content.children.len());
                drop(content);
                self.start_row(ctx)
            }
            Phase::Balance => self.balance_step(ctx, budget),
            Phase::Column => {
                let content = ctx.arena.get(self.content.unwrap());
                let segment = self.segments[self.segment].clone();
                if segment.is_empty() {
                    return self.end_row(ctx, budget);
                }
                self.forced |= self.resume.forced();
                if let Some(step) = self.take_back(ctx, &content, budget) {
                    return step;
                }
                if let Some(retained) = &mut self.retained {
                    retained.prefix_done = true;
                }
                let column = cut::column_in(
                    ctx,
                    &content,
                    &self.resume,
                    self.available_block,
                    segment,
                    self.row_block.as_ref(),
                    cut::CutPurpose::Place(self.placement(style)),
                );
                let column = match column {
                    Ok(column) => column,
                    Err(reason) => return FrameStep::Refuse(reason),
                };
                #[cfg(debug_assertions)]
                {
                    budget.layout_work.column_answers += 1;
                    budget.layout_work.column_placements += column.children.len() as u32;
                }
                let position = self.position(style);
                for child in &column.children {
                    self.place(ctx, position, *child, budget);
                }
                let next = column.next.clone();
                self.record_column(
                    ctx,
                    &content,
                    RecordedColumn {
                        pieces: column.children.clone(),
                        next: next.as_ref().map(Resume::to_bytes),
                        start: self.resume.start(),
                        reach: column.reach,
                    },
                );
                column.release(&ctx.arena);
                if let (Some(retained), Some(next)) = (&mut self.retained, &next) {
                    retained.tail = retained.converge(ctx, &content, next);
                }
                match next {
                    Some(next) => {
                        self.column = self.column.checked_add(1).expect("column ordinal overflow");
                        self.resume = next;
                        FrameStep::Continue
                    }
                    None => self.end_row(ctx, budget),
                }
            }
            Phase::Flow(_) => self.place_flow_child(ctx, budget),
            Phase::Spanner => self.place_spanner(ctx, budget),
            Phase::Position(shift) => {
                if let Some((rect, mut offset)) = self.scrolled.pop_front() {
                    offset.y = offset.y + shift;
                    self.scroll.include_reachable(
                        rect,
                        offset,
                        style.scrollport(self.size),
                        style.writing.reversed_physical_axes(),
                    );
                    return FrameStep::Continue;
                }
                // Boxes positioned against the final scrollport already
                // include the row alignment in their static positions.
                self.phase = Phase::Position(ZERO);
                self.position_step(ctx, budget)
            }
            Phase::Release => {
                if let Some(id) = self.refs.pop() {
                    ctx.arena.release(id);
                    FrameStep::Continue
                } else {
                    FrameStep::Finish(FrameAnswer::Layout(self.root.take().unwrap()))
                }
            }
        }
    }
}

impl Drop for Columns {
    fn drop(&mut self) {
        if let Some(arena) = &self.arena {
            for id in self.refs.drain(..).chain(self.root.take()) {
                arena.release(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculated_infinite_gaps_reach_the_same_limits_as_box_lengths() {
        use exact_layout::{CalcOperator, CalcValue};
        let mut calc = CalcTable::default();
        for (px, expected) in [(10., U::MAX), (-10., U::ZERO), (0., U::ZERO)] {
            let length = CalcExpression {
                px,
                ..Default::default()
            };
            let quotient =
                CalcValue::binary(CalcOperator::Divide, length.into(), CalcValue::Number(0.))
                    .unwrap();
            let gap = LengthValue::Calc(calc.insert_length(quotient).unwrap());
            assert_eq!(
                Gap::new(gap, 16., U::ZERO, &calc).unwrap().sum(1),
                i64::from(expected.raw())
            );
        }
    }

    /// Chromium's `normal` gaps. 17.4999px is nearest to 17.5px in units of 1/64, and gives 17px.
    #[test]
    fn a_normal_gap_is_the_font_size_in_whole_pixels() {
        let calc = CalcTable::default();
        for (font, px) in [
            (0.4, 0),
            (0.5, 1),
            (1.5, 2),
            (10.499, 10),
            (10.5, 11),
            (13.33, 13),
            (17.4999, 17),
            (100.5, 101),
        ] {
            let gap = Gap::new(LengthValue::Auto, font, U::ZERO, &calc).unwrap();
            assert_eq!(gap.sum(1), px * 64, "{font}");
        }
    }

    /// `count` gaps of a decimal percentage sum to the exact product, toward zero, in
    /// each spelling, with and without a pixel term. The seeded defect is the product
    /// of one resolved gap: 25 gaps of 3.5% in 58 px are 3,248 units, and it gives 3,247.
    #[test]
    fn a_percentage_gap_sum_is_exact_for_every_count() {
        let cases = [
            ("3.5", 35, 1000),
            ("9", 9, 100),
            ("0.1", 1, 1000),
            ("33.333", 33_333, 100_000),
            ("12.5", 125, 1000),
            ("99.99", 9999, 10_000),
            ("0.07", 7, 10_000),
            ("150", 150, 100),
        ];
        let mut calc = CalcTable::default();
        let resolved_first = |gap: Gap, count: i64| {
            let px = gap.0.at(gap.1) * count as f64;
            i64::from(U::saturating_from_f64(px, Rounding::Trunc).unwrap().raw())
        };
        let (mut sums, mut short) = (0, 0);
        for (text, numerator, denominator) in cases {
            let percent: AuthoredPercentage = text.parse().unwrap();
            let term = |px| CalcExpression {
                px,
                percent,
                ..Default::default()
            };
            let spellings = [
                (LengthValue::AuthoredPercent(percent), 0),
                (LengthValue::Calc(calc.insert(term(0.))), 0),
                (LengthValue::Calc(calc.insert(term(2.))), 128),
            ];
            for raw in (64..=12_800).step_by(37) {
                for count in 0..=40 {
                    let exact = i64::from(raw) * numerator * count / denominator;
                    for (value, px) in spellings {
                        let gap = Gap::new(value, 16., U::from_raw(raw), &calc).unwrap();
                        assert_eq!(gap.sum(count), exact + px * count, "{text}% of {raw}");
                        sums += 1;
                        short += usize::from(px == 0 && resolved_first(gap, count) != exact);
                    }
                }
            }
        }
        let authored = LengthValue::AuthoredPercent("3.5".parse().unwrap());
        let witness = Gap::new(authored, 16., U::from_raw(58 * 64), &calc).unwrap();
        assert_eq!((witness.sum(25), resolved_first(witness, 25)), (3248, 3247));
        assert!(short > 0);
        println!("GAP {sums} sums exact; the product of a resolved gap is wrong in {short}");
    }
}
