//! Calls of an action prop or injected action in a lifted body.

use crate::ast::{Expr, Stmt, StmtMatchArm};
use std::collections::BTreeMap;

/// An action prop or injected action that a command names with `then=`, as a call of the action
/// it stands for, its curried arguments first.
fn named_later(arg: Expr, called: &BTreeMap<String, (String, Vec<Expr>, crate::Span)>) -> Expr {
    let Expr::NamedArg(option, value, at) = arg else {
        return arg;
    };
    let (name, authored) = match &*value {
        Expr::Ident(name, _) => (name, [].as_slice()),
        Expr::Call(name, authored, _) => (name, authored.as_slice()),
        _ => return Expr::NamedArg(option, value, at),
    };
    let value = match called.get(name).filter(|_| option == "then") {
        Some((target, held, _)) => {
            let held = held.iter().chain(authored).cloned().collect();
            Expr::Call(target.clone(), held, value.span()).into()
        }
        None => value,
    };
    Expr::NamedArg(option, value, at)
}

/// A lifted body whose calls of an action prop or injected action, at
/// every position, are marked with the action it named, its curried
/// arguments first, for [`super::calls::resolve`].
pub(super) fn call_marked(
    body: Vec<Stmt>,
    called: &BTreeMap<String, (String, Vec<Expr>, crate::Span)>,
) -> Vec<Stmt> {
    if called.is_empty() {
        return body;
    }
    body.into_iter()
        .map(|s| match s {
            Stmt::Command { name, args, span } => match called.get(name.as_str()) {
                Some((target, held, binding)) => {
                    let authored = args.len();
                    let mut all = held.clone();
                    all.extend(args);
                    Stmt::Call {
                        action: format!("{}{target}", super::calls::MARK),
                        args: all,
                        body: Vec::new(),
                        authored,
                        curried: 0,
                        binding: Some(*binding),
                        span,
                    }
                }
                None => Stmt::Command {
                    name,
                    args: args.into_iter().map(|a| named_later(a, called)).collect(),
                    span,
                },
            },
            Stmt::If {
                cond,
                then,
                otherwise,
                span,
            } => Stmt::If {
                cond,
                then: call_marked(then, called),
                otherwise: call_marked(otherwise, called),
                span,
            },
            Stmt::Match {
                subject,
                some,
                none,
                span,
            } => Stmt::Match {
                subject,
                some: (some.0, call_marked(some.1, called)),
                none: call_marked(none, called),
                span,
            },
            Stmt::MatchArms {
                subject,
                outcome,
                arms,
                span,
            } => Stmt::MatchArms {
                subject,
                outcome,
                arms: arms
                    .into_iter()
                    .map(|arm| StmtMatchArm {
                        pattern: arm.pattern,
                        body: call_marked(arm.body, called),
                        span: arm.span,
                    })
                    .collect(),
                span,
            },
            Stmt::Call {
                action,
                args,
                body,
                authored,
                curried,
                binding,
                span,
            } => Stmt::Call {
                action,
                args,
                body: call_marked(body, called),
                authored,
                curried,
                binding,
                span,
            },
            other => other,
        })
        .collect()
}
