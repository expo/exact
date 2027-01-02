//! `lower-reply-copy`: an ordinary root state that only ever holds a copy of an answer. When
//! another window or tab calls `reset`, this one drops the answer and keeps the copy, so the next
//! person reads what the last one loaded (LLP 1212.000 D4).
//!
//! Only an app with a route guard and an action that calls `reset` signs people in and out. Each
//! write of the state is a constant or reads an answer. A yes or no, a state that a field binds
//! or a task clears, and one that is saved or restored stay quiet.

use super::{clock::visit_statements, launch::authored};
use crate::LowerError;
use contract_syntax::inline::routes::collect_expr_idents;
use contract_syntax::{Action, Component, Expr, Node, Span, Stmt};
use contract_types::Checked;
use std::collections::{BTreeMap, BTreeSet};

/// Calls that tell about a request and pass nothing of its answer on.
const TELLS: [&str; 4] = ["current", "pending", "failed", "failure"];

#[derive(Default)]
struct Writes {
    copies: Option<(Span, String)>,
    other: bool,
}

pub(super) fn check(checked: &Checked<'_>, out: &mut Vec<LowerError>) {
    let (root, file) = (&checked.expanded.root, checked.file);
    let Some(routes) = &file.routes else { return };
    let resets = |a: &Action| {
        let mut found = false;
        each(a, &BTreeMap::new(), &mut |s, _| {
            found |= matches!(s, Stmt::Assign { target, expr, .. } if *target == routes.slot
                && expr.walk().any(|e| matches!(e, Expr::Call(name, ..) if name == "reset")));
        });
        found
    };
    if routes.rows.iter().all(|row| row.guard.is_none()) || !root.actions.iter().any(resets) {
        return;
    }
    let Some(own) = file.components.first() else {
        return;
    };
    // The answers by name: the host's own sources know no login.
    let sends = own.mutations.iter().map(|m| &m.name);
    let asks = own
        .resources
        .iter()
        .filter(|r| !r.source.starts_with("exact"));
    let answers: BTreeMap<_, _> = sends
        .chain(asks.map(|r| &r.name))
        .map(|name| (name.clone(), name.clone()))
        .collect();
    let mut writes = BTreeMap::<&str, Writes>::new();
    for action in &root.actions {
        let mut names = answers.clone();
        let sent = own
            .mutations
            .iter()
            .find(|m| (m.then.as_ref()).is_some_and(|(then, _)| *then == action.name));
        if let (Some(reply), Some(sent)) = (action.params.first(), sent) {
            names.insert(reply.name.clone(), sent.name.clone());
        }
        each(action, &names, &mut |s, names| {
            let Stmt::Assign { target, expr, span } = s else {
                return;
            };
            let writes = writes.entry(target).or_default();
            match answer(root, expr, names) {
                Some(from) => {
                    writes.copies.get_or_insert((*span, from));
                }
                None => writes.other |= !constant(expr),
            }
        });
    }
    let tasks: BTreeSet<_> = root.tasks.iter().map(|t| t.timer.1.as_str()).collect();
    let cleared = |state: &str| {
        let mut run = root.actions.iter().filter(|a| tasks.contains(&*a.name));
        run.any(|a| a.effects().iter().any(|e| e.target == state))
    };
    let bound = |state: &str| {
        Node::walk_once(&root.view).any(|node| {
            matches!(node, Node::Element { attrs, .. } if attrs.iter().any(|a| a.name == "bind"
                && matches!(&a.value, Expr::Ident(name, _) if name == state)))
        })
    };
    for state in &own.states {
        let name = &state.name;
        let Some(Writes {
            copies: Some((span, from)),
            other: false,
        }) = writes.get(&**name)
        else {
            continue;
        };
        if matches!(state.expr, Expr::Bool(..))
            || own.persist.iter().any(|p| p.name == *name)
            || cleared(name)
            || bound(name)
        {
            continue;
        }
        let (name, from) = (authored(name), authored(from));
        out.push(LowerError {
            id: "lower-reply-copy",
            message: format!(
                "`{name}` copies the answer to `{from}`. When another window or tab calls `reset`, this one drops `{from}` and keeps `{name}`, so the next person sees it. Show `{from}` itself, or declare `{name}` and `{from}` in the screen that uses them. If `{name}` is the sign-in, add `persist`, so that each window takes the change"
            ),
            span: *span,
        });
    }
}

/// Runs `visit` on each statement with the names that hold an answer there, and whose it is.
fn each<'a>(
    action: &'a Action,
    names: &BTreeMap<String, String>,
    visit: &mut impl FnMut(&'a Stmt, &BTreeMap<String, String>),
) {
    let known = |locals: &[(String, Option<String>)]| {
        let mut all = names.clone();
        for (name, from) in locals {
            match from {
                Some(from) => all.insert(name.clone(), from.clone()),
                None => all.remove(name),
            };
        }
        all
    };
    let of = |s: &Stmt, locals: &[(String, Option<String>)]| match s {
        Stmt::Let { expr, .. } => reads(expr, &known(locals)),
        Stmt::Match { subject, .. } | Stmt::MatchArms { subject, .. } => {
            reads(subject, &known(locals))
        }
        _ => None,
    };
    visit_statements(&action.body, &mut Vec::new(), &of, &mut |s, locals| {
        visit(s, &known(locals))
    });
}

/// The answer that `expr` reads, also through the derives of the root.
fn answer(root: &Component, expr: &Expr, names: &BTreeMap<String, String>) -> Option<String> {
    let (mut reach, mut seen) = (vec![expr], BTreeSet::new());
    while let Some(expr) = reach.pop() {
        if let Some(from) = reads(expr, names) {
            return Some(from);
        }
        let read = idents(expr);
        let derives = root.derives.iter().filter(|d| read.contains(&d.name));
        reach.extend(derives.filter(|d| seen.insert(&*d.name)).map(|d| &d.expr));
    }
    None
}

fn reads(expr: &Expr, names: &BTreeMap<String, String>) -> Option<String> {
    let tells = |e: &Expr| matches!(e, Expr::Call(name, ..) if TELLS.contains(&&**name));
    if expr.walk().any(tells) {
        return None;
    }
    idents(expr)
        .iter()
        .find_map(|name| names.get(name))
        .cloned()
}

fn idents(expr: &Expr) -> BTreeSet<String> {
    let mut read = BTreeSet::new();
    collect_expr_idents(expr, &mut BTreeSet::new(), &mut read);
    read
}

fn constant(expr: &Expr) -> bool {
    idents(expr).is_empty()
}
