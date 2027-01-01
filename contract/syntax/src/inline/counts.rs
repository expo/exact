//! What an expansion reports of itself while it runs ([`crate::progress`]).

use super::Ctx;
use crate::budget::{Budget, Counts};
use crate::progress::{asked, record, FIRST_COUNT, NAMED};
use crate::{Node, Span};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// One count for the whole branch, even when every fill has a different span.
pub(super) type Branches = BTreeMap<(usize, Span), Branch>;

#[derive(Default)]
pub(super) struct Branch {
    callers: usize,
    settled: usize,
    kept: usize,
}

impl Ctx<'_> {
    pub(super) fn count_branch(
        &mut self,
        index: usize,
        span: Span,
        arms: [&[Node]; 2],
        settled: bool,
        picked: bool,
    ) {
        let draws = |arm: &[Node]| {
            Node::walk(arm)
                .filter(|n| matches!(n, Node::Children { .. }))
                .take(2)
                .count()
                == 1
        };
        if !arms.into_iter().all(draws) {
            return;
        }
        self.add_branch(
            (index, span),
            &Branch {
                callers: 1,
                settled: usize::from(settled),
                kept: usize::from(!(picked || settled && self.mode.prunes())),
            },
        );
    }

    /// A repeated draw skips its inner calls. Keep their counts with the draw
    /// so that each place adds them, including inside another repeated draw.
    pub(super) fn add_branch(&mut self, key: (usize, Span), more: &Branch) {
        let add = |branches: &mut Branches| {
            let branch = branches.entry(key).or_default();
            branch.callers += more.callers;
            branch.settled += more.settled;
            branch.kept += more.kept;
        };
        add(&mut self.branches);
        for draw in &mut self.drawing {
            add(draw.branches.get_or_insert_default());
        }
    }

    fn write_branches(&self) -> String {
        let counts = self
            .branches
            .iter()
            .filter(|(_, b)| b.kept > 0)
            .map(|(&key, b)| (key, b.kept));
        most(counts, |(index, span)| {
            let name = self.file.components[index].declared_name();
            let branch = &self.branches[&(index, span)];
            let hint = "If callers know the choice, two components can each expand children once.";
            format!(
                r#""name":"{name}","source_id":{},"line":{},"col":{},"callers":{},"settled":{},"hint":"{hint}","kept""#,
                span.source_id, span.line, span.col, branch.callers, branch.settled
            )
        })
    }

    /// Schedule the next sample or progress record at the first count due.
    pub(super) fn begin_counts(&mut self) {
        if let Some(budget) = self.file.budget() {
            self.count_at = budget.next(0);
            if budget.sample("expand", self.instances[0].call) {
                self.count_at = 0;
            }
        }
        if asked() {
            self.progress_at = FIRST_COUNT;
            self.count_at = self.count_at.min(FIRST_COUNT);
            let retained = self.compiled.map_or(0, |names| names.len());
            let body = usize::from(!self.app_root);
            let counts = [("shared_body", body), ("retained", retained)];
            record("expand", &self.path[0], &counts, "");
        }
    }

    /// Report how large the finished expansion is.
    pub(super) fn end_counts(&self) {
        if let Some(budget) = self.file.budget().filter(|b| b.tracks_memory()) {
            let over = budget.check("expand", self.instances[0].call, self.sites, || {
                Some(self.components())
            });
            if self.app_root && !over {
                budget.components(self.components());
            }
        }
        if self.progress_at != usize::MAX {
            self.write_counts("expanded");
        }
    }

    /// Report the size so far and what repeats the most. The doubled interval keeps the
    /// passes over the instances proportional to the expansion.
    #[cold]
    #[inline(never)]
    pub(super) fn count(&mut self, span: crate::Span) -> bool {
        if self.sites >= self.progress_at {
            self.progress_at = self.sites.saturating_mul(2);
            self.write_counts("expanding");
        }
        self.count_at = self.progress_at;
        if let Some(budget) = self.file.budget() {
            self.count_at = self.count_at.min(budget.next(self.sites));
            if budget.check("expand", span, self.sites, || Some(self.components())) {
                self.count_at = 0;
                return true;
            }
        }
        false
    }

    fn uses(&self) -> (BTreeMap<&str, usize>, usize) {
        let mut uses = BTreeMap::<&str, usize>::new();
        let mut places = 0;
        for (at, instance) in self.instances.iter().enumerate() {
            let times = self.times.get(at).copied().unwrap_or(1);
            places += times;
            if at > 0 {
                *uses.entry(&instance.component).or_default() += times;
            }
        }
        (uses, places)
    }

    fn components(&self) -> Counts {
        let (uses, _) = self.uses();
        Budget::top(uses.into_iter().map(|(name, n)| {
            let declared = self
                .component_index
                .get(name)
                .map_or(name, |&i| self.file.components[i].declared_name());
            (declared.to_owned(), n)
        }))
    }

    fn write_counts(&self, event: &str) {
        let (uses, places) = self.uses();
        let components = most(uses, |name| format!("\"name\":\"{name}\",\"instances\""));
        let copied = self.copies.copied().map(|(at, copies)| {
            let place = (at.source_id, at.line, at.col);
            (place, copies)
        });
        let fills = most(copied, |(source, line, col)| {
            format!("\"source_id\":{source},\"line\":{line},\"col\":{col},\"copies\"")
        });
        let held = self.sites - self.repeated;
        let counts = [("sites", self.sites), ("held", held), ("instances", places)];
        let branches = self.write_branches();
        let rest =
            format!(",\"components\":[{components}],\"fills\":[{fills}],\"branches\":[{branches}]");
        record(event, &self.path[0], &counts, &rest);
    }
}

/// The entries with the highest counts as JSON objects, each ending in its count.
fn most<K: Ord>(counts: impl IntoIterator<Item = (K, usize)>, key: impl Fn(K) -> String) -> String {
    let mut counts: Vec<_> = counts.into_iter().map(|(k, n)| (Reverse(n), k)).collect();
    counts.sort_unstable();
    counts.truncate(NAMED);
    let object = |(Reverse(n), k)| format!("{{{}:{n}}}", key(k));
    counts.into_iter().map(object).collect::<Vec<_>>().join(",")
}
