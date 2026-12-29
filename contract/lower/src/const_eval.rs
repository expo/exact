//! Target-aware compile-time constant evaluation and dead-code elimination.
//!
//! Evaluates pure constant expressions during lowering — including `exactPage().platform`
//! when a concrete target (`"web"`, `"ios"`, `"macos"`, `"android"`) is known, pure `fn`
//! calls such as `onApple(page)` / `safeAreaTint(page)`, literal comparisons (`"a" == "b"`),
//! boolean algebra (`&&`, `||`, `!`), constant `derive`s, and constant ternaries.
//! Used to eliminate dead platform branches (`Node::When`, `Stmt::If`, `Expr::Ternary`,
//! and `class=(cond ? A : B)`) before they emit bytecode, nodes, bindings, or styles.

use crate::Lowerer;
use contract_syntax::{BinOp, Expr, UnOp};
use contract_types::{Ref, Scope, Ty};
use exact_plan::asm::Asm;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ConstVal {
    Bool(bool),
    Str(String),
    Number(f64),
}

pub(crate) fn emit(l: &mut Lowerer<'_>, asm: &mut Asm, cv: ConstVal) -> Ty {
    match cv {
        ConstVal::Bool(b) => {
            asm.bool(b);
            Ty::Bool
        }
        ConstVal::Number(n) => {
            asm.number(n);
            Ty::Number
        }
        ConstVal::Str(s) => {
            let id = l.b.str(&s);
            asm.str(id);
            Ty::String
        }
    }
}

/// Evaluate `expr` to a compile-time constant if it depends only on literals,
/// known target platform (`exactPage().platform`), constant derives, and pure `fn`s.
pub(crate) fn eval(l: &Lowerer<'_>, expr: &Expr, scope: &Scope) -> Option<ConstVal> {
    let mut env = HashMap::new();
    eval_inner(l, expr, scope, &mut env, 0)
}

/// Evaluate `expr` to a compile-time `bool` if statically known.
pub(crate) fn eval_bool(l: &Lowerer<'_>, expr: &Expr, scope: &Scope) -> Option<bool> {
    match eval(l, expr, scope) {
        Some(ConstVal::Bool(b)) => Some(b),
        _ => None,
    }
}

/// Simplify a `class=(cond ? A : B)` expression by folding any statically-known ternary
/// conditions down to their live branch (`A` or `B`).
pub(crate) fn fold_class_expr(l: &Lowerer<'_>, expr: &Expr, scope: &Scope) -> Expr {
    match expr {
        Expr::Ternary(cond, yes, no, span) => {
            if let Some(b) = eval_bool(l, cond, scope) {
                fold_class_expr(l, if b { yes } else { no }, scope)
            } else {
                Expr::Ternary(
                    cond.clone(),
                    Box::new(fold_class_expr(l, yes, scope)),
                    Box::new(fold_class_expr(l, no, scope)),
                    *span,
                )
            }
        }
        other => other.clone(),
    }
}

fn is_exact_page_ident(l: &Lowerer<'_>, name: &str, scope: &Scope) -> bool {
    match scope.lookup(name) {
        Some((Ref::Resource(idx), _)) => l
            .root
            .resources
            .get(idx as usize)
            .is_some_and(|r| r.source == "exactPage"),
        _ => false,
    }
}

fn is_exact_page_expr(
    l: &Lowerer<'_>,
    expr: &Expr,
    scope: &Scope,
    env: &HashMap<String, ConstVal>,
) -> bool {
    match expr {
        Expr::Ident(name, _) => {
            env.get(name)
                .is_some_and(|v| matches!(v, ConstVal::Str(s) if s == "__exact_page__"))
                || is_exact_page_ident(l, name, scope)
        }
        Expr::Call(callee, args, _) => callee == "exactPage" && args.is_empty(),
        _ => false,
    }
}

fn eval_inner(
    l: &Lowerer<'_>,
    expr: &Expr,
    scope: &Scope,
    env: &mut HashMap<String, ConstVal>,
    depth: u8,
) -> Option<ConstVal> {
    if depth > 12 {
        return None;
    }
    match expr {
        Expr::Bool(b, _) => Some(ConstVal::Bool(*b)),
        Expr::Str(s, _) => Some(ConstVal::Str(s.clone())),
        Expr::Number(n, _) => Some(ConstVal::Number(*n)),
        Expr::Ident(name, _) => {
            if let Some(v) = env.get(name) {
                return Some(v.clone());
            }
            // Follow constant derives on the current component (root or active component def).
            if let Some((Ref::Derive(idx), _)) = scope.lookup(name) {
                let d = l.root.derives.get(idx as usize)?;
                return eval_inner(l, &d.expr, scope, env, depth + 1);
            }
            None
        }
        Expr::Member(obj, field, _) => {
            // Target-aware `exactPage().platform` folding!
            if field == "platform" {
                if let Some(target) = l.cx.target_platform.as_deref() {
                    if is_exact_page_expr(l, obj, scope, env) {
                        return Some(ConstVal::Str(target.to_owned()));
                    }
                }
            }
            None
        }
        Expr::Unary(op, inner, _) => match (op, eval_inner(l, inner, scope, env, depth + 1)?) {
            (UnOp::Not, ConstVal::Bool(b)) => Some(ConstVal::Bool(!b)),
            (UnOp::Neg, ConstVal::Number(n)) => Some(ConstVal::Number(-n)),
            _ => None,
        },
        Expr::Binary(op, a, b, _) => match op {
            // Short-circuit boolean operators even when only one operand is statically known!
            BinOp::And => match eval_inner(l, a, scope, env, depth + 1) {
                Some(ConstVal::Bool(false)) => Some(ConstVal::Bool(false)),
                Some(ConstVal::Bool(true)) => eval_inner(l, b, scope, env, depth + 1),
                None => match eval_inner(l, b, scope, env, depth + 1) {
                    Some(ConstVal::Bool(false)) => Some(ConstVal::Bool(false)),
                    _ => None,
                },
                _ => None,
            },
            BinOp::Or => match eval_inner(l, a, scope, env, depth + 1) {
                Some(ConstVal::Bool(true)) => Some(ConstVal::Bool(true)),
                Some(ConstVal::Bool(false)) => eval_inner(l, b, scope, env, depth + 1),
                None => match eval_inner(l, b, scope, env, depth + 1) {
                    Some(ConstVal::Bool(true)) => Some(ConstVal::Bool(true)),
                    _ => None,
                },
                _ => None,
            },
            BinOp::Eq | BinOp::Ne => {
                let va = eval_inner(l, a, scope, env, depth + 1)?;
                let vb = eval_inner(l, b, scope, env, depth + 1)?;
                let eq = va == vb;
                Some(ConstVal::Bool(if *op == BinOp::Eq { eq } else { !eq }))
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let (ConstVal::Number(x), ConstVal::Number(y)) = (
                    eval_inner(l, a, scope, env, depth + 1)?,
                    eval_inner(l, b, scope, env, depth + 1)?,
                ) else {
                    return None;
                };
                Some(ConstVal::Bool(match op {
                    BinOp::Lt => x < y,
                    BinOp::Le => x <= y,
                    BinOp::Gt => x > y,
                    BinOp::Ge => x >= y,
                    _ => unreachable!(),
                }))
            }
            _ => None,
        },
        Expr::Ternary(cond, yes, no, _) => match eval_inner(l, cond, scope, env, depth + 1)? {
            ConstVal::Bool(true) => eval_inner(l, yes, scope, env, depth + 1),
            ConstVal::Bool(false) => eval_inner(l, no, scope, env, depth + 1),
            _ => None,
        },
        Expr::Call(name, args, _) => {
            if matches!(name.as_str(), "pending" | "current" | "failed" | "failure")
                || contract_types::page_status(name).is_some()
            {
                return None;
            }
            // Evaluate pure user-defined `fn` calls (e.g. `onApple(page)`, `safeAreaTint(page)`).
            let (func, _) = l.fns.get(name.as_str())?;
            if func.params.len() != args.len() {
                return None;
            }
            let mut fn_env = HashMap::with_capacity(args.len());
            for (param, arg) in func.params.iter().zip(args) {
                if let Some(v) = eval_inner(l, arg, scope, env, depth + 1) {
                    fn_env.insert(param.name.clone(), v);
                } else if l.cx.target_platform.is_some() && is_exact_page_expr(l, arg, scope, env) {
                    fn_env.insert(param.name.clone(), ConstVal::Str("__exact_page__".into()));
                } else {
                    return None;
                }
            }
            eval_inner(l, &func.body, &Scope::default(), &mut fn_env, depth + 1)
        }
        _ => None,
    }
}
