//! The presentation that a keyed pane asks for, moved onto its route before the depth checks.

use super::{entry_route, is_stack_list};
use crate::ast::{Attr, Expr, File, Node, RoutesDecl, TemplatePart};

/// A keyed pane can request a split, sheet or inspector (LLP 1263.002 D1, LLP 1263.001 D1).
/// Resolve it before checking route depth, child presentations and width bounds.
pub(crate) fn normalize_stack_splits(file: &mut File) {
    let (Some(routes), Some(root)) = (&mut file.routes, file.components.first_mut()) else {
        return;
    };
    let [Node::Element {
        tag,
        attrs,
        children,
        ..
    }] = root.view.as_mut_slice()
    else {
        return;
    };
    if !attrs.iter().any(|a| a.name == "navigationKey") {
        return;
    }
    let allow_split = tag == "main" && attrs.iter().any(|a| a.name == "navigationBack");
    normalize_stacks(routes, children, None, allow_split);
    if routes.rows.iter().any(|r| r.tab) {
        normalize_tab_panels(routes, children, None);
    }
}

// Only a tab from this router can supply a panel's stack. Stop at a
// keyed screen so its local tabs cannot declare a route presentation.
fn normalize_tab_panels(routes: &mut RoutesDecl, nodes: &mut [Node], tab: Option<&str>) {
    for node in nodes {
        match node {
            Node::Each {
                var, list, body, ..
            } if member_of(list, &routes.slot, "tabs") => {
                normalize_tab_panels(routes, body, Some(var));
            }
            Node::Element { attrs, .. } if attrs.iter().any(|a| a.name == "navigationKey") => {}
            Node::Element {
                attrs, children, ..
            } if tab.is_some()
                && attrs.iter().any(|a| {
                    a.name == "role" && matches!(&a.value, Expr::Str(s, _) if s == "tabpanel")
                }) =>
            {
                normalize_stacks(routes, children, tab, false)
            }
            Node::Use { .. } => {}
            _ => {
                for (children, binds) in node.scoped_child_lists_mut() {
                    if !binds.contains(&routes.slot) && !tab.is_some_and(|t| binds.contains(t)) {
                        normalize_tab_panels(routes, children, tab);
                    }
                }
            }
        }
    }
}

fn normalize_stacks(
    routes: &mut RoutesDecl,
    nodes: &mut [Node],
    tab: Option<&str>,
    allow_split: bool,
) {
    for node in nodes {
        let Node::Each {
            var,
            list,
            key,
            body,
            ..
        } = node
        else {
            continue;
        };
        let stack = match tab {
            Some(tab) => member_of(list, tab, "stack"),
            None => matches!(list, Expr::Call(..)) && is_stack_list(list, &routes.slot),
        };
        if stack && member_of(key, var, "id") {
            normalize_arms(routes, var, body, allow_split);
        }
    }
}

fn normalize_arms(routes: &mut RoutesDecl, var: &str, body: &mut [Node], allow_split: bool) {
    for arm in body {
        let mut branch = Some(arm);
        while let Some(Node::When {
            cond,
            then,
            otherwise,
            ..
        }) = branch
        {
            // Each `elif` is the sole node of the preceding else arm.
            branch = match otherwise.as_mut_slice() {
                [next] => Some(next),
                _ => None,
            };
            let Some((name, entry)) = entry_route(cond) else {
                continue;
            };
            if entry != var {
                continue;
            }
            let Some(route) = routes.rows.iter_mut().find(|r| r.name == name) else {
                continue;
            };
            if route.parent.is_none() {
                if !allow_split {
                    continue;
                }
                if let [Node::Element { attrs, .. }] = then.as_mut_slice() {
                    if let Some(index) = keyed_split(attrs, var) {
                        route.split = true;
                        attrs.remove(index);
                    }
                }
                continue;
            }
            // An item lookup can wrap the pane in a keyed loop. It may not
            // shadow the entry that supplies the pane's navigation key.
            let pane = match then.as_mut_slice() {
                [Node::Each {
                    var: local,
                    index,
                    body,
                    ..
                }] if local != var && index.as_deref() != Some(var) => body.as_mut_slice(),
                nodes => nodes,
            };
            let [Node::Element { attrs, .. }] = pane else {
                continue;
            };
            if !matches!(
                route.presentation.as_deref(),
                None | Some("modal" | "inspector")
            ) || !attrs.iter().any(|a| {
                a.name == "navigationPresentation"
                    && matches!(&a.value, Expr::Str(v, _) if v == "modal")
            }) || !keyed_pane(attrs, var)
            {
                continue;
            }
            if let Some(index) = attrs.iter().position(|a| a.name == "navigationInspector") {
                if matches!(attrs[index].value, Expr::Bool(true, _)) {
                    route.presentation = Some("inspector".into());
                    attrs.remove(index);
                }
            } else if route.presentation.is_none() {
                route.presentation = Some("modal".into());
            }
        }
    }
}

fn member_of(expr: &Expr, object: &str, name: &str) -> bool {
    matches!(expr, Expr::Member(base, field, _) if field == name
        && matches!(base.as_ref(), Expr::Ident(var, _) if var == object))
}

fn keyed_split(attrs: &[Attr], entry: &str) -> Option<usize> {
    let mut splits = attrs
        .iter()
        .enumerate()
        .filter(|(_, a)| a.name == "navigationSplit");
    let (index, attr) = splits.next()?;
    if !matches!(&attr.value, Expr::Str(s, _) if s == "split") || splits.next().is_some() {
        return None;
    }
    keyed_pane(attrs, entry).then_some(index)
}

fn keyed_pane(attrs: &[Attr], entry: &str) -> bool {
    attrs
        .iter()
        .find(|a| a.name == "navigationKey")
        .is_some_and(|a| {
            matches!(&a.value, Expr::Template(parts, _)
            if matches!(parts.as_slice(), [TemplatePart::Expr(e)] if member_of(e, entry, "id")))
        })
}
