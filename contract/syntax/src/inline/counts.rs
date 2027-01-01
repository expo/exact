//! What an expansion reports of itself while it runs ([`crate::progress`]).

use super::Ctx;
use crate::ast::Component;
use crate::budget::{Budget, Counts, Passed, MAX_EXPRESSIONS};
use crate::progress::{asked, record, FIRST_COUNT, NAMED};
use crate::{Expr, Span};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The fewest expressions of a value that a refusal for another limit names.
const NAMED_VALUE: u64 = 4_096;

/// Sizes of values that hold each other. A list that several of them share is counted once and
/// its size added at each place.
#[derive(Default)]
struct Sizes(HashMap<*const Expr, u64>);

impl Sizes {
    fn of(&mut self, e: &Expr) -> u64 {
        let parts = match shared_list(e) {
            Some((base, list)) => {
                let base = self.sum(base);
                let size = match self.0.get(&list.as_ptr()) {
                    Some(&size) => size,
                    None => {
                        let size = self.sum(list);
                        self.0.insert(list.as_ptr(), size);
                        size
                    }
                };
                base.saturating_add(size)
            }
            None => self.sum(e.operands()),
        };
        parts.saturating_add(1)
    }

    fn sum<'e>(&mut self, parts: impl IntoIterator<Item = &'e Expr>) -> u64 {
        (parts.into_iter()).fold(0, |sum, e| sum.saturating_add(self.of(e)))
    }
}

/// The operands of `e` that its copies share in a list, after the base of an update.
fn shared_list(e: &Expr) -> Option<(Option<&Expr>, &[Expr])> {
    match e {
        Expr::Call(_, list, _) | Expr::List(list, _) | Expr::EnumVariant { args: list, .. } => {
            Some((None, list))
        }
        Expr::RecordUpdate { base, fields, .. } => Some((Some(base), fields)),
        _ => None,
    }
}

/// Every place in `e`, reading a shared list once.
fn places(e: &Expr, read: &mut HashSet<*const Expr>, out: &mut HashSet<Span>) {
    out.insert(e.span());
    match shared_list(e) {
        Some((base, list)) => {
            let list = if read.insert(list.as_ptr()) {
                list
            } else {
                &[]
            };
            (base.into_iter().chain(list)).for_each(|e| places(e, read, out));
        }
        None => e.operands().for_each(|e| places(e, read, out)),
    }
}

impl Ctx<'_> {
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
            let over = budget.check(
                "expand",
                self.instances[0].call,
                self.sites,
                || Some(self.components()),
                || self.largest_chain(),
            );
            if self.app_root && !over {
                budget.components(self.components());
                budget.values(self.largest_chain());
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
            if budget.check(
                "expand",
                span,
                self.sites,
                || Some(self.components()),
                || self.largest_chain(),
            ) {
                self.count_at = 0;
                return true;
            }
        }
        false
    }

    /// Refuse the call at `span` if an input of `c` holds more expressions than one value can,
    /// before anything reads it.
    pub(super) fn refuse_large_input(
        &mut self,
        c: &Component,
        values: &BTreeMap<String, Expr>,
        span: Span,
    ) -> bool {
        let Some(budget) = self.file.monitor() else {
            return false;
        };
        let mut inputs = c.props.iter().chain(&c.injects);
        let large = inputs.find(|p| values[&p.name].walk().nth(MAX_EXPRESSIONS).is_some());
        let Some(input) = large else {
            return false;
        };
        let last = (c.declared_name(), input.name.as_str(), &values[&input.name]);
        budget.refuse_value(span, self.chain(Some(last)));
        self.count_at = 0;
        true
    }

    /// The chain of a large value, or nothing if every value is small.
    fn largest_chain(&self) -> Vec<Passed> {
        let chain = self.chain(None);
        let large = chain.last().is_some_and(|v| v.expressions >= NAMED_VALUE);
        if large {
            chain
        } else {
            Vec::new()
        }
    }

    /// `last`, or the largest value that a component received so far, after the values that it was
    /// built from. A value keeps the place where it is built in every larger one.
    fn chain(&self, last: Option<(&str, &str, &Expr)>) -> Vec<Passed> {
        let received = self.thunks.iter().filter_map(|thunk| {
            let (input, _) = thunk.name.strip_prefix("@argument:")?.rsplit_once('#')?;
            let name = self.instances[thunk.instance as usize].component.as_str();
            Some((self.declared(name), input, &thunk.expr))
        });
        let mut sizes = Sizes::default();
        let mut values: Vec<_> = (received.chain(last))
            .map(|(component, input, value)| {
                let passed = Passed {
                    component: component.to_owned(),
                    input: input.to_owned(),
                    span: value.span(),
                    expressions: sizes.of(value),
                };
                (passed, value)
            })
            .collect();
        values.sort_by_key(|(value, _)| value.expressions);
        let Some((_, largest)) = values.last() else {
            return Vec::new();
        };
        let mut parts = HashSet::new();
        places(largest, &mut HashSet::new(), &mut parts);
        // A component that only passes a value on receives it a second time.
        values.retain(|(value, _)| parts.remove(&value.span));
        values.into_iter().map(|(value, _)| value).collect()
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
        Budget::top((uses.into_iter()).map(|(name, n)| (self.declared(name).to_owned(), n)))
    }

    fn declared<'s>(&'s self, name: &'s str) -> &'s str {
        let index = self.component_index.get(name);
        index.map_or(name, |&i| self.file.components[i].declared_name())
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
        let rest = format!(",\"components\":[{components}],\"fills\":[{fills}]");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_that_copies_share_is_read_once() {
        let at = Span::default();
        let mut value = Expr::Ident("r".into(), at);
        for _ in 0..20 {
            value = Expr::RecordUpdate {
                base: Box::new(Expr::Ident("blank".into(), at)),
                fields: vec![value.clone(), value].into(),
                span: at,
            };
        }
        let mut sizes = Sizes::default();
        assert_eq!(sizes.of(&value), 3 * (1 << 20) - 2);
        assert_eq!(sizes.0.len(), 20);
        let mut read = HashSet::new();
        places(&value, &mut read, &mut HashSet::new());
        assert_eq!(read.len(), 20);
    }
}
