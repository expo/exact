//! A component's states in the order their initializers can run (LLP 1088 D4).

use crate::ast::{Binding, Component, Expr};

/// Move each state after the states its initializer reads, keeping the
/// written order wherever it already works. A cycle, or a name declared
/// twice, keeps the written order for the checker to refuse.
pub(crate) fn order(c: &mut Component) {
    let names: Vec<&str> = c.states.iter().map(|s| s.name.as_str()).collect();
    if (1..names.len()).any(|i| names[..i].contains(&names[i])) {
        return;
    }
    let reads: Vec<Vec<usize>> = (0..names.len())
        .map(|i| state_reads(&c.states, &names, i))
        .collect();
    let mut placed = vec![false; names.len()];
    let mut order = Vec::with_capacity(names.len());
    while let Some(next) =
        (0..names.len()).find(|&i| !placed[i] && reads[i].iter().all(|&j| placed[j]))
    {
        placed[next] = true;
        order.push(next);
    }
    if order.len() < names.len() || order.iter().enumerate().all(|(at, &i)| at == i) {
        return;
    }
    let mut states: Vec<Option<Binding>> = std::mem::take(&mut c.states)
        .into_iter()
        .map(Some)
        .collect();
    c.states = order.into_iter().filter_map(|i| states[i].take()).collect();
}

/// The other states the initializer of `states[at]` reads by name, outside
/// the names it binds itself.
fn state_reads(states: &[Binding], names: &[&str], at: usize) -> Vec<usize> {
    fn walk(e: &Expr, names: &[&str], bound: &mut Vec<String>, out: &mut Vec<usize>) {
        if let Expr::Ident(n, _) = e {
            if let Some(i) = names.iter().position(|s| s == n) {
                if !bound.contains(n) && !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        for (child, binds) in e.scoped_operands() {
            let depth = bound.len();
            bound.extend(binds.iter().map(String::from));
            walk(child, names, bound, out);
            bound.truncate(depth);
        }
    }
    let mut out = Vec::new();
    walk(&states[at].expr, names, &mut Vec::new(), &mut out);
    out.retain(|&i| i != at);
    out
}
