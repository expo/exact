//! The ids that components write and name.

use super::*;

/// The values by which `c` names an `id` that it does not write itself in the same arm or in one
/// around it, each with the names bound there.
pub(crate) fn names_elsewhere(c: &Component) -> Vec<(&Expr, Vec<&str>)> {
    let mut found = Vec::new();
    let mut arms = vec![(vec![(&c.view[..], Vec::new())], Vec::new())];
    while let Some((mut lists, mut ids)) = arms.pop() {
        let (mut refs, mut inner) = (Vec::new(), Vec::new());
        while let Some((nodes, bound)) = lists.pop() {
            for n in nodes {
                for a in attrs_of(n) {
                    if a.name == "id" {
                        ids.push(&a.value);
                    } else if ID_REFS.contains(&a.name.as_str()) {
                        refs.push((&a.value, bound.clone()));
                    }
                }
                let into = match n {
                    Node::When { .. }
                    | Node::Match { .. }
                    | Node::MatchArms { .. }
                    | Node::Each { .. } => &mut inner,
                    _ => &mut lists,
                };
                into.extend(n.scoped_child_lists().map(|(list, binds)| {
                    let mut bound = bound.clone();
                    bound.extend(binds.iter());
                    (list, bound)
                }));
            }
        }
        refs.retain(|(id, _)| !ids.iter().any(|at| contract_syntax::same::same(at, id)));
        found.append(&mut refs);
        arms.extend(inner.into_iter().map(|arm| (vec![arm], ids.clone())));
    }
    found
}

pub(super) fn needs_expanded_ids(
    file: &contract_syntax::File,
    expanded: &contract_syntax::Expanded,
) -> bool {
    // Scan the expanded view only for commands with a literal target.
    let duplicates = std::cell::LazyCell::new(|| {
        let mut seen = HashSet::new();
        let mut repeated = HashSet::new();
        for node in Node::walk(&expanded.root.view) {
            let Node::Element { attrs, .. } = node else {
                continue;
            };
            for a in attrs {
                if let ("id", Expr::Str(id, _)) = (a.name.as_str(), &a.value) {
                    if !seen.insert(id) {
                        repeated.insert(id);
                    }
                }
            }
        }
        repeated
    });
    file.components.iter().flat_map(|c| &c.actions).any(|a| {
        contract_syntax::inline::any_command(&a.body, &|name, args| {
            matches!(name, "focus" | "selectText" | "scrollIntoView")
                && matches!(args.first(), Some(Expr::Str(id, _))
                    if !expanded.unexpanded.is_empty() || duplicates.contains(id))
        })
    })
}
