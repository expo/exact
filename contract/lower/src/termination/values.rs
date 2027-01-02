use super::origin::Origin;
use super::{Assumptions, Bound, Input, Site, SiteBound, LIST_STEP_LIMIT};
use exact_plan::{DerivesId, Opcode, Plan, StrId, TypeKind, TypesId};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) type Quantity = usize;

#[derive(Clone, Copy)]
pub(super) enum Op {
    Sum,
    Product,
    NumberSum,
    NumberProduct,
    Maximum,
    Minimum,
}

#[derive(Clone, Copy)]
pub(super) enum Remedy {
    List = 1,
    Range = 2,
    Split = 4,
    Flat = 8,
    /// `Split`, where the text must end at 256 or 64 characters to fit the rows.
    Split256 = 16,
    Split64 = 32,
}

/// Where a split text may end, longest first.
const TEXT_ENDS: [(u64, Remedy); 3] = [
    (1024, Remedy::Split),
    (256, Remedy::Split256),
    (64, Remedy::Split64),
];
/// The list length that the warnings give as an example.
const EXAMPLE_ROWS: u64 = 256;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Remedies(u8);

impl Remedies {
    fn including(self, remedy: Remedy) -> Self {
        Self(self.0 | remedy as u8)
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(super) fn contains(self, remedy: Remedy) -> bool {
        self.0 & remedy as u8 != 0
    }
}

type Source = usize;

#[derive(Clone, Copy)]
pub(super) enum Cause {
    Input(Input),
    Both(Source, Source),
}

/// Input provenance shared by every site pointing to the same subexpression.
#[derive(Clone)]
pub struct Inputs {
    causes: Arc<[Cause]>,
    root: Source,
}

impl Inputs {
    /// The cause root's index within one analysis.
    pub(super) fn root(&self) -> usize {
        self.root
    }

    /// Inputs in dependency order, each listed once.
    pub fn values(&self) -> Vec<Input> {
        self.values_counted(&mut Visits::default())
    }

    pub(super) fn values_counted(&self, visits: &mut Visits) -> Vec<Input> {
        // Start sparse. Once these walks have visited as many sources as
        // the graph contains, a mark per source pays for its initialization.
        if visits.sources >= self.causes.len() {
            visits.marks.resize(self.causes.len(), 0);
        }
        if visits.walk == u32::MAX {
            visits.marks.fill(0);
            visits.walk = 0;
        }
        visits.walk += 1;
        let mut pending = vec![self.root];
        // `Graph::leaf` gives each input one source, so visiting a source once lists it once.
        let mut visited = HashSet::with_hasher(super::FnvBuildHasher);
        let mut values = Vec::new();
        while let Some(source) = pending.pop() {
            visits.count(1);
            let first = match visits.marks.get_mut(source) {
                Some(mark) => std::mem::replace(mark, visits.walk) != visits.walk,
                None => visited.insert(source),
            };
            if !first {
                continue;
            }
            match self.causes[source] {
                Cause::Input(input) => values.push(input),
                Cause::Both(a, b) => pending.extend([b, a]),
            }
        }
        visits.sources = visits.sources.saturating_add(visited.len());
        values
    }
}

#[test]
fn shared_inputs_keep_their_first_position() {
    let mut graph = Graph::new();
    let clock = graph.leaf(Input::Clock);
    let route = graph.leaf(Input::Route);
    let shared = graph.both(clock, route);
    let again = graph.leaf(Input::Clock);
    let other = graph.both(route, again);
    let root = graph.both(shared, other);
    let inputs = Inputs {
        causes: graph.causes.into(),
        root,
    };
    let mut visits = Visits::default();
    let ordered = [Input::Clock, Input::Route];
    assert_eq!(inputs.values(), ordered);
    assert_eq!(inputs.values_counted(&mut visits), ordered);
    assert!(visits.marks.is_empty());
    for _ in 0..2 {
        visits.walk = u32::MAX;
        assert_eq!(inputs.values_counted(&mut visits), ordered);
    }
    assert_eq!(visits.marks.len(), inputs.causes.len());
}

impl PartialEq for Inputs {
    fn eq(&self, other: &Self) -> bool {
        self.values() == other.values()
    }
}

impl Eq for Inputs {}

impl std::fmt::Debug for Inputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.values()).finish()
    }
}

#[derive(Clone, Copy)]
enum Estimate {
    AtMost(u64),
    Missing(Source),
}

#[derive(Clone, Copy)]
enum Term {
    Bound(Estimate),
    Pair(Op, Quantity, Quantity),
    Link(Quantity, Input),
    Project(Quantity, Input),
    Charged(Quantity, Remedy),
    Rows(Quantity, Remedy),
    RangeSize(Quantity),
    SplitText(Quantity),
    /// The steps of a derive that a callback reads, charged at each item.
    Repeated(Quantity, DerivesId),
}

impl Term {
    fn inputs(self) -> [Option<Quantity>; 2] {
        match self {
            Self::Bound(_) => [None, None],
            Self::Pair(_, a, b) => [Some(a), Some(b)],
            Self::Link(q, _)
            | Self::Project(q, _)
            | Self::Charged(q, _)
            | Self::Rows(q, _)
            | Self::RangeSize(q)
            | Self::SplitText(q)
            | Self::Repeated(q, _) => [Some(q), None],
        }
    }

    fn missing(self) -> Input {
        match self {
            Self::Link(_, input) => input,
            _ => Input::PlanValue,
        }
    }
}

#[derive(Clone, Copy)]
enum Visit {
    New,
    Active,
    Done(Estimate),
}

pub(super) const ZERO: Quantity = 0;
pub(super) const ONE: Quantity = 1;

#[derive(Default)]
pub(super) struct Visits {
    sources: usize,
    marks: Vec<u32>,
    walk: u32,
    #[cfg(test)]
    pub(super) total: usize,
}

impl Visits {
    #[inline]
    pub(super) fn count(&mut self, _n: usize) {
        #[cfg(test)]
        {
            self.total += _n;
        }
    }
}

/// An open list outside every other open list, or a size found inside an open list.
#[derive(Clone, Copy, PartialEq)]
enum Open {
    List,
    Inside,
}

pub(super) struct Graph {
    terms: Vec<Term>,
    visits: Vec<Visit>,
    remedies: Vec<Remedies>,
    /// Every term after its inputs.
    order: Vec<Quantity>,
    open: Vec<Option<Open>>,
    causes: Vec<Cause>,
    leaves: HashMap<Input, Source>,
    pub(super) work: Visits,
}

impl Graph {
    pub(super) fn new() -> Self {
        Self {
            terms: [0, 1].map(|n| Term::Bound(Estimate::AtMost(n))).into(),
            visits: Vec::new(),
            remedies: Vec::new(),
            order: Vec::new(),
            open: vec![None; 2],
            causes: Vec::new(),
            leaves: HashMap::new(),
            work: Visits::default(),
        }
    }

    #[inline]
    pub(super) fn count(&mut self, n: usize) {
        self.work.count(n);
    }

    fn add(&mut self, term: Term) -> Quantity {
        self.count(1);
        let id = self.terms.len();
        self.terms.push(term);
        self.open.push(None);
        id
    }

    pub(super) fn number(&mut self, n: u64) -> Quantity {
        match n {
            0 => ZERO,
            1 => ONE,
            _ => self.add(Term::Bound(Estimate::AtMost(n))),
        }
    }

    pub(super) fn input(&mut self, input: Input) -> Quantity {
        let leaf = self.leaf(input);
        self.add(Term::Bound(Estimate::Missing(leaf)))
    }

    fn leaf(&mut self, input: Input) -> Source {
        self.count(1);
        *self.leaves.entry(input).or_insert_with(|| {
            let at = self.causes.len();
            self.causes.push(Cause::Input(input));
            at
        })
    }

    fn both(&mut self, a: Source, b: Source) -> Source {
        self.count(1);
        match (self.causes[a], self.causes[b]) {
            (Cause::Input(Input::PlanValue), _) => b,
            (_, Cause::Input(Input::PlanValue)) => a,
            _ if a == b => a,
            _ => {
                let at = self.causes.len();
                self.causes.push(Cause::Both(a, b));
                at
            }
        }
    }

    pub(super) fn project(&mut self, of: Quantity, input: Input) -> Quantity {
        let id = self.add(Term::Project(of, input));
        self.open[id] = self.open[of].map(|_| Open::Inside);
        id
    }

    /// Note that `q` is the length of a list.
    pub(super) fn list_length(&mut self, q: Quantity) {
        self.open[q].get_or_insert(Open::List);
    }

    pub(super) fn repeat(&mut self, steps: Quantity, derive: DerivesId) -> Quantity {
        self.add(Term::Repeated(steps, derive))
    }

    pub(super) fn charge(&mut self, q: Quantity, remedy: Remedy) -> Quantity {
        if q == ZERO {
            q
        } else {
            self.add(Term::Charged(q, remedy))
        }
    }

    pub(super) fn range_size(&mut self, q: Quantity) -> Quantity {
        self.add(Term::RangeSize(q))
    }

    pub(super) fn split_text(&mut self, q: Quantity) -> Quantity {
        self.add(Term::SplitText(q))
    }

    pub(super) fn rows(&mut self, q: Quantity) -> Quantity {
        let remedy = match self.terms[q] {
            Term::RangeSize(_) => Remedy::Range,
            _ => Remedy::List,
        };
        match q {
            ZERO | ONE => q,
            _ => self.add(Term::Rows(q, remedy)),
        }
    }

    pub(super) fn link(&mut self, from: Quantity, to: Quantity, fallback: Input) {
        self.count(1);
        self.terms[from] = Term::Link(to, fallback);
    }

    pub(super) fn pair(&mut self, op: Op, a: Quantity, b: Quantity) -> Quantity {
        match (op, a, b) {
            (Op::Product, ZERO, _)
            | (Op::Product, _, ZERO)
            | (Op::Minimum, ZERO, _)
            | (Op::Minimum, _, ZERO) => ZERO,
            (Op::Sum | Op::Maximum, ZERO, q)
            | (Op::Product, ONE, q)
            | (Op::Sum | Op::Maximum, q, ZERO)
            | (Op::Product, q, ONE) => q,
            (Op::Minimum | Op::Maximum, a, b) if a == b => a,
            _ => self.add(Term::Pair(op, a, b)),
        }
    }

    fn solve(&mut self) -> Arc<[Cause]> {
        self.visits.resize(self.terms.len(), Visit::New);
        self.remedies.resize(self.terms.len(), Remedies::default());
        let mut stack = Vec::new();
        for root in 0..self.terms.len() {
            self.count(1);
            if !matches!(self.visits[root], Visit::New) {
                continue;
            }
            self.visits[root] = Visit::Active;
            stack.push((root, 0));
            while let Some((id, next)) = stack.last_mut() {
                self.count(1);
                let term = self.terms[*id];
                let inputs = term.inputs();
                if let Some(&child) = inputs.get(*next) {
                    *next += 1;
                    if let Some(child) = child.filter(|c| matches!(self.visits[*c], Visit::New)) {
                        self.visits[child] = Visit::Active;
                        stack.push((child, 0));
                    }
                    continue;
                }
                let estimate = match term {
                    Term::Bound(bound) => bound,
                    Term::Pair(op, a, b) => {
                        let a = self.estimate(a);
                        let b = self.estimate(b);
                        self.combine(op, a, b)
                    }
                    Term::Link(to, _)
                    | Term::Charged(to, _)
                    | Term::Rows(to, _)
                    | Term::RangeSize(to)
                    | Term::SplitText(to)
                    | Term::Repeated(to, _) => self.estimate(to),
                    Term::Project(of, fallback) => match self.estimate(of) {
                        Estimate::Missing(source) => match self.causes[source] {
                            Cause::Input(input) => {
                                Estimate::Missing(self.leaf(prefer(input, fallback)))
                            }
                            Cause::Both(..) => Estimate::Missing(source),
                        },
                        Estimate::AtMost(_) => Estimate::Missing(self.leaf(fallback)),
                    },
                };
                if !matches!(estimate, Estimate::AtMost(0)) {
                    self.remedies[*id] = match term {
                        Term::Charged(q, remedy) => self.remedies[q].including(remedy),
                        Term::Rows(q, remedy) if matches!(estimate, Estimate::Missing(_)) => {
                            self.remedies[q].including(remedy)
                        }
                        Term::Rows(q, _) => self.remedies[q],
                        Term::Pair(_, a, b) => self.remedies[a].union(self.remedies[b]),
                        Term::Link(q, _)
                        | Term::RangeSize(q)
                        | Term::SplitText(q)
                        | Term::Repeated(q, _) => self.remedies[q],
                        Term::Bound(_) | Term::Project(_, _) => Remedies::default(),
                    };
                }
                self.visits[*id] = Visit::Done(estimate);
                self.order.push(*id);
                stack.pop();
            }
        }
        self.count(self.causes.len());
        std::mem::take(&mut self.causes).into()
    }

    pub(super) fn bounds(&mut self, sites: Vec<(Site, Quantity, Quantity)>) -> Vec<SiteBound> {
        let sources = self.solve();
        self.count(sites.len());
        let mut bounds: Vec<_> = sites
            .iter()
            .map(|&(site, steps, instances)| SiteBound {
                site,
                steps: self.bound(steps, &sources),
                instances: self.bound(instances, &sources),
                assumptions: Assumptions::AdmittedValues,
                remedies: Remedies::default(),
                row_remedies: self.remedies[instances],
                rows: None,
                repeated: None,
            })
            .collect();
        let steps = sites.into_iter().map(|(_, steps, _)| steps);
        let mut warnings: Vec<_> = steps
            .zip(&mut bounds)
            .filter(|(_, b)| !b.holds_for_all_admitted_values())
            .collect();
        if warnings.is_empty() {
            return bounds;
        }
        // Walk backwards from sites that need a warning. No other terms can
        // affect the estimates for smaller lists or split texts.
        self.count(self.order.len());
        let mut needed = vec![false; self.terms.len()];
        for (q, site) in &mut warnings {
            needed[*q] = true;
            site.remedies = self.remedies[*q];
        }
        for &q in self.order.iter().rev() {
            if needed[q] {
                for input in self.terms[q].inputs().into_iter().flatten() {
                    needed[input] = true;
                }
            }
        }
        self.order.retain(|&q| needed[q]);
        self.repeated_derives(&mut warnings);
        self.split_remedies(&mut warnings);
        warnings.retain(|(_, site)| !matches!(site.steps, Bound::AtMost(_)));
        if warnings.is_empty() {
            return bounds;
        }
        let mut lengths = vec![[None; LIST_STEP_LIMIT.ilog2() as usize + 1]; warnings.len()];
        for power in 0..=LIST_STEP_LIMIT.ilog2() {
            let open = |g: &Self, q| (g.open[q] == Some(Open::List)).then_some(1 << power);
            let sizes = self.estimates(None, open);
            for ((q, _), row) in warnings.iter().zip(&mut lengths) {
                row[power as usize] = sizes[*q];
            }
        }
        for ((_, site), row) in warnings.into_iter().zip(lengths) {
            site.rows = Self::rows_at_limit(&row);
        }
        bounds
    }

    // End the split at the first size that fits, trying a list of any size first.
    fn split_remedies(&mut self, sites: &mut [(Quantity, &mut SiteBound)]) {
        let mut pending: Vec<_> = sites
            .iter_mut()
            .filter(|(_, site)| site.remedies.contains(Remedy::Split))
            .collect();
        for open in [None, Some(EXAMPLE_ROWS)] {
            for (end, remedy) in TEXT_ENDS {
                if pending.is_empty() {
                    return;
                }
                let steps = self.estimates(Some(end), |_, _| open);
                pending.retain_mut(|(q, site)| {
                    if steps[*q].is_none_or(|n| n > LIST_STEP_LIMIT) {
                        return true;
                    }
                    let keep = open.map_or(0, |_| site.remedies.0 & !(Remedy::Split as u8));
                    site.remedies = Remedies(keep).including(remedy);
                    false
                });
            }
        }
    }

    /// About how many rows an open list can have before its steps pass the limit.
    fn rows_at_limit(steps: &[Option<u64>]) -> Option<u64> {
        steps[0]?;
        let below = match steps.iter().position(|&n| n > Some(LIST_STEP_LIMIT)) {
            None => return Some(LIST_STEP_LIMIT),
            Some(0) => return Some(1),
            Some(power) => power - 1,
        };
        // Steps grow as a power of the rows between two estimates.
        let start = (steps[below]?.max(1) as f64).log2();
        let end = (steps[below + 1]? as f64).log2();
        let part = ((LIST_STEP_LIMIT as f64).log2() - start) / (end - start);
        Some((below as f64 + part).exp2() as u64)
    }

    /// Name a derive when callbacks evaluating it again account for at least half the work.
    fn repeated_derives(&mut self, sites: &mut [(Quantity, &mut SiteBound)]) {
        let sizes = self.estimates(None, |_, _| Some(EXAMPLE_ROWS));
        let mut costs: Vec<Option<(u64, DerivesId)>> = vec![None; self.terms.len()];
        for &id in &self.order {
            let times = |of: Quantity, by: Quantity| {
                let (cost, derive) = costs[of]?;
                Some((cost.saturating_mul(sizes[by]?), derive))
            };
            costs[id] = match self.terms[id] {
                Term::Repeated(q, id) => sizes[q].filter(|n| *n > 0).map(|n| (n, id)),
                Term::Pair(Op::Sum | Op::Maximum, a, b) => {
                    let cost = |q: Quantity| costs[q].map(|(cost, _)| cost);
                    costs[if cost(b) > cost(a) { b } else { a }]
                }
                Term::Pair(Op::Product, a, b) => times(a, b).or(times(b, a)),
                Term::Link(q, _) | Term::Charged(q, _) => costs[q],
                _ => None,
            };
        }
        for (q, site) in sites {
            site.repeated = costs[*q]
                .filter(|(cost, _)| sizes[*q].is_some_and(|n| *cost >= n / 2))
                .map(|(_, derive)| derive);
        }
    }

    /// Every estimate where each split text ends at `end` and `open` gives each open size.
    fn estimates(
        &mut self,
        end: Option<u64>,
        open: impl Fn(&Self, Quantity) -> Option<u64>,
    ) -> Vec<Option<u64>> {
        self.count(self.order.len());
        let mut sizes: Vec<_> = (0..self.terms.len()).map(|q| open(self, q)).collect();
        for &id in &self.order {
            sizes[id] = match self.terms[id] {
                Term::Bound(Estimate::AtMost(n)) => Some(n),
                Term::Bound(Estimate::Missing(_)) | Term::Project(..) => sizes[id],
                Term::SplitText(text) => match (end, self.visits[text]) {
                    (Some(end), Visit::Done(Estimate::AtMost(n))) => Some(n.min(end)),
                    (Some(end), _) => Some(end),
                    (None, _) => sizes[text],
                },
                // What a state starts from is unknown where the host kept it.
                Term::Link(to, _) => sizes[to].or(sizes[id]),
                Term::Charged(to, _)
                | Term::Rows(to, _)
                | Term::RangeSize(to)
                | Term::Repeated(to, _) => sizes[to],
                Term::Pair(op, a, b) => match (op, sizes[a], sizes[b]) {
                    (Op::Product, Some(0), _) | (Op::Product, _, Some(0)) => Some(0),
                    (Op::Minimum, Some(a), Some(b)) => Some(a.min(b)),
                    (Op::Minimum, a, b) => a.or(b),
                    (_, Some(a), Some(b)) => Some(match op {
                        Op::Sum | Op::NumberSum => a.saturating_add(b),
                        Op::Product | Op::NumberProduct => a.saturating_mul(b),
                        _ => a.max(b),
                    }),
                    _ => None,
                },
            };
        }
        sizes
    }

    fn bound(&self, q: Quantity, causes: &Arc<[Cause]>) -> Bound {
        match self.visits[q] {
            Visit::Done(Estimate::AtMost(n)) => Bound::AtMost(n),
            Visit::Done(Estimate::Missing(root)) => match causes[root] {
                Cause::Input(input) => Bound::FromInput(input),
                Cause::Both(..) => Bound::FromInputs(Inputs {
                    causes: causes.clone(),
                    root,
                }),
            },
            _ => unreachable!("quantity has not been visited"),
        }
    }

    fn estimate(&mut self, q: Quantity) -> Estimate {
        match self.visits[q] {
            Visit::Done(bound) => bound,
            Visit::Active => Estimate::Missing(self.leaf(self.terms[q].missing())),
            Visit::New => unreachable!("quantity has not been visited"),
        }
    }

    fn combine(&mut self, op: Op, a: Estimate, b: Estimate) -> Estimate {
        use Estimate::{AtMost, Missing};
        match (op, a, b) {
            (Op::Product | Op::Minimum, AtMost(0), _)
            | (Op::Product | Op::Minimum, _, AtMost(0)) => AtMost(0),
            (Op::NumberSum | Op::NumberProduct, AtMost(a), AtMost(b)) => {
                // Above this grid an integer ceiling may round down when
                // the VM converts it to a double for a subsequent operation.
                const MAX_EXACT_INTEGER: u64 = 1 << 53;
                let result = match op {
                    Op::NumberSum => a.checked_add(b),
                    _ => a.checked_mul(b),
                };
                match result.filter(|&n| n <= MAX_EXACT_INTEGER) {
                    Some(n) => AtMost(n),
                    None => Missing(self.leaf(Input::PlanValue)),
                }
            }
            (_, AtMost(a), AtMost(b)) => AtMost(match op {
                Op::Sum => a.saturating_add(b),
                Op::Product => a.saturating_mul(b),
                Op::Maximum => a.max(b),
                Op::Minimum => a.min(b),
                Op::NumberSum | Op::NumberProduct => unreachable!(),
            }),
            (Op::Minimum, bound @ AtMost(_), _) | (Op::Minimum, _, bound @ AtMost(_)) => bound,
            (_, Missing(a), Missing(b)) => Missing(self.both(a, b)),
            (_, unknown @ Missing(_), _) | (_, _, unknown @ Missing(_)) => unknown,
        }
    }
}

pub(super) fn prefer(a: Input, b: Input) -> Input {
    match (a, b) {
        (Input::PlanValue, _) => b,
        (
            Input::Row(_),
            Input::Reply(_)
            | Input::Mutation(_)
            | Input::Route
            | Input::RouteStack
            | Input::RouteParameter(_)
            | Input::Query(_),
        ) => b,
        _ => a,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    Typed(TypesId),
    List(usize),
    EmptyItem,
    Absent,
    Option(usize),
    Record(usize, usize),
    Number,
    Nonnegative,
    Text,
    Other,
    Unknown,
}

#[derive(Clone, Copy)]
pub(super) enum Literal {
    Number(f64),
    Text(StrId),
    Bool(bool),
    /// A flat slice of possible scalars in the pass, limited to eight per comparison operand.
    Choices(usize, u8),
    Other,
}

impl PartialEq for Literal {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Number(a), Self::Number(b)) => a.to_bits() == b.to_bits(),
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Choices(a, _), Self::Choices(b, _)) => a == b,
            (Self::Other, Self::Other) => true,
            _ => false,
        }
    }
}

impl Literal {
    fn alternatives<'a>(&'a self, pool: &'a [Literal]) -> &'a [Literal] {
        match *self {
            Self::Choices(start, count) => &pool[start..start + usize::from(count)],
            Self::Other => &[],
            _ => std::slice::from_ref(self),
        }
    }

    pub(super) fn join(self, other: Self, pool: &mut Vec<Literal>, work: &mut Visits) -> Self {
        if self == other {
            return self;
        }
        let left = self.alternatives(pool);
        let right = other.alternatives(pool);
        if left.is_empty() || right.is_empty() {
            return Self::Other;
        }
        let mut union = [Self::Other; 8];
        let mut n = left.len();
        work.count(n);
        union[..n].copy_from_slice(left);
        for &value in right {
            work.count(left.len());
            if !left.contains(&value) {
                if n == union.len() {
                    return Self::Other;
                }
                union[n] = value;
                n += 1;
            }
        }
        if n == left.len() {
            return self;
        }
        if n == right.len() {
            return other;
        }
        let start = pool.len();
        work.count(n);
        pool.extend_from_slice(&union[..n]);
        Self::Choices(start, n as u8)
    }

    pub(super) fn compare(
        self,
        op: Opcode,
        other: Self,
        pool: &[Literal],
        plan: &Plan,
        work: &mut Visits,
    ) -> Self {
        let mut result = None;
        // An interned string can appear at many sites. Bound the bytes read per instruction.
        let mut remaining = 1024;
        for &a in self.alternatives(pool) {
            for &b in other.alternatives(pool) {
                work.count(1);
                let order = match (a, b) {
                    (Self::Number(x), Self::Number(y)) => x.partial_cmp(&y),
                    (Self::Text(x), Self::Text(y)) if x == y => Some(std::cmp::Ordering::Equal),
                    (Self::Text(x), Self::Text(y)) => {
                        let (x, y) = (plan.str(x), plan.str(y));
                        let bytes = x.len() + y.len();
                        if bytes > remaining {
                            return Self::Other;
                        }
                        remaining -= bytes;
                        work.count(bytes);
                        Some(x.encode_utf16().cmp(y.encode_utf16()))
                    }
                    (Self::Bool(x), Self::Bool(y)) if matches!(op, Opcode::Eq | Opcode::Ne) => {
                        Some(x.cmp(&y))
                    }
                    _ => return Self::Other,
                };
                let answer = match op {
                    Opcode::Eq => order.is_some_and(|o| o.is_eq()),
                    Opcode::Ne => !order.is_some_and(|o| o.is_eq()),
                    Opcode::Lt => order.is_some_and(|o| o.is_lt()),
                    Opcode::Le => order.is_some_and(|o| o.is_le()),
                    Opcode::Gt => order.is_some_and(|o| o.is_gt()),
                    Opcode::Ge => order.is_some_and(|o| o.is_ge()),
                    _ => return Self::Other,
                };
                if result.replace(answer).is_some_and(|old| old != answer) {
                    return Self::Other;
                }
            }
        }
        result.map_or(Self::Other, Self::Bool)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Value {
    pub(super) size: Quantity,
    pub(super) form: Form,
    pub(super) input: Input,
    pub(super) literal: Literal,
    /// Known only where the body that worked the value out goes on to use it.
    pub(super) origin: Origin,
}

impl Value {
    pub(super) fn measured(size: Quantity, form: Form, input: Input) -> Self {
        Self {
            size,
            form,
            input,
            literal: Literal::Other,
            origin: Origin::UNKNOWN,
        }
    }

    pub(super) fn uses_list(self, plan: &Plan) -> bool {
        match self.form {
            Form::Typed(ty) => plan.type_(ty).kind == TypeKind::List,
            Form::List(_) | Form::Unknown => true,
            _ => false,
        }
    }

    pub(super) fn number(self) -> Option<f64> {
        match self.literal {
            Literal::Number(n) => Some(n),
            _ => None,
        }
    }

    pub(super) fn nonnegative(self) -> bool {
        self.form == Form::Nonnegative || self.number().is_some_and(|n| n >= 0.0)
    }
}
