//! Check private targets while the written component still owns all its names.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const PATH: &str = "@mount";

fn error(span: Span, message: impl Into<String>) -> SyntaxError {
    SyntaxError {
        id: "syntax-local-id",
        message: message.into(),
        span,
    }
}

#[derive(Default)]
pub(super) struct Targets {
    ids: BTreeMap<String, (Span, bool)>,
    pub(super) in_row: bool,
}

impl Rewriter<'_> {
    pub(super) fn private_target(
        &mut self,
        expr: &Expr,
        declare: bool,
    ) -> Result<bool, SyntaxError> {
        let Expr::Ident(name, span) = expr else {
            return Ok(false);
        };
        let Some(targets) = &mut self.targets else {
            return Ok(false);
        };
        let Some((_, seen)) = targets.ids.get_mut(name) else {
            return Ok(false);
        };
        if self.bound.get(name) != Some(&1) {
            return Ok(false);
        }
        if declare && targets.in_row {
            return Err(error(*span, "A localId needs one element per instance. Declare it inside a component called from the loop."));
        }
        if declare && std::mem::replace(seen, true) {
            return Err(error(*span, format!("A localId target appears once. Give the other element its own derive and id instead of `id={name}`.")));
        }
        Ok(true)
    }
}

fn path(root: bool, at: Span, suffix: String) -> Expr {
    if root {
        Expr::Str(format!("_exact_local{suffix}"), at)
    } else {
        Expr::Template(
            vec![
                TemplatePart::Expr(Expr::Ident(PATH.into(), at)),
                TemplatePart::Text(suffix),
            ],
            at,
        )
    }
}

pub(crate) fn expand(file: &mut File) -> R {
    if file.fns.iter().any(|f| f.name == "localId") {
        return Ok(());
    }
    let mut needed = BTreeSet::new();
    for (i, c) in file.components.iter_mut().enumerate() {
        let mut names = BTreeSet::new();
        let mut targets = Targets::default();
        for d in &mut c.derives {
            let Expr::Call(name, args, at) = &d.expr else {
                continue;
            };
            if name != "localId" {
                continue;
            }
            let [Expr::Str(key, _)] = args.as_slice() else {
                return Err(error(
                    *at,
                    r#"Give localId one nonempty string literal, as in `derive fieldID = localId("field")`."#,
                ));
            };
            if key.trim().is_empty() {
                return Err(error(*at, "Give localId a nonempty name for this target."));
            }
            if !names.insert(key.clone()) {
                return Err(error(*at, format!("Declare `localId({key:?})` once in this component. Use a different name for each target.")));
            }
            targets.ids.insert(d.name.clone(), (*at, false));
            d.expr = path(i == 0, *at, format!(":f{}", names.len()));
        }
        if names.is_empty() {
            continue;
        }
        let scope = Scope::default();
        let mut check = Rewriter::new(&scope, None);
        check.targets = Some(targets);
        check.component(c, true, None, &c.name.clone())?;
        for (name, (at, seen)) in check.targets.unwrap().ids {
            if !seen {
                return Err(error(
                    at,
                    format!("Bind this localId to one element in this component with `id={name}`."),
                ));
            }
        }
        needed.insert(c.name.clone());
    }
    if needed.is_empty() {
        return Ok(());
    }
    // A route's implicit component call needs a site just like a written call.
    if let Some(view) = crate::inline::routes::expand_outlets(file, &file.components[0].view) {
        file.components[0].view = view;
    }
    // Only calls on the way to a private target need a path. Shared bodies
    // receive it as an ordinary value prop. Inlining substitutes the same value.
    let mut callers = BTreeMap::<_, Vec<_>>::new();
    for c in &file.components {
        for node in Node::walk(&c.view) {
            if let Node::Use { name, .. } = node {
                callers.entry(name).or_default().push(&c.name);
            }
        }
    }
    let mut pending = Vec::from_iter(needed.iter().cloned());
    while let Some(name) = pending.pop() {
        for &caller in callers.get(&name).into_iter().flatten() {
            if needed.insert(caller.clone()) {
                pending.push(caller.clone());
            }
        }
    }
    for (i, c) in file.components.iter_mut().enumerate() {
        if !needed.contains(&c.name) {
            continue;
        }
        if i != 0 {
            c.props.push(Param {
                name: PATH.into(),
                ty: Some(TypeExpr::Named("string".into(), c.span)),
                span: c.span,
            });
        }
        calls(&mut c.view, &needed, i == 0, &mut 0, &mut Vec::new());
    }
    Ok(())
}

fn calls(
    nodes: &mut [Node],
    needed: &BTreeSet<String>,
    root: bool,
    site: &mut usize,
    keys: &mut Vec<Expr>,
) {
    for node in nodes {
        let keyed_call = node.is_keyed_use();
        if let Node::Each {
            key, body, span, ..
        } = node
        {
            let before = *site;
            let name = format!("@row{}", keys.len());
            let value = Expr::Call(LOCAL_ID_KEY.into(), vec![key.clone()], *span);
            // A keyed call must remain the sole node in its region. A loop
            // captures its key before inner bindings can shadow the row.
            keys.push(if keyed_call {
                value.clone()
            } else {
                Expr::Ident(name.clone(), *span)
            });
            calls(body, needed, root, site, keys);
            keys.pop();
            if *site != before && !keyed_call {
                *body = vec![Node::Let {
                    name,
                    value,
                    body: std::mem::take(body),
                    span: *span,
                }];
            }
            continue;
        }
        if let Node::Use {
            name, args, span, ..
        } = node
        {
            if needed.contains(name) {
                *site += 1;
                let mut value = path(root, *span, format!(":u{site}"));
                if !keys.is_empty() {
                    let mut parts = vec![TemplatePart::Expr(value)];
                    for key in keys.iter() {
                        parts.push(TemplatePart::Text(":k".into()));
                        parts.push(TemplatePart::Expr(key.clone()));
                    }
                    value = Expr::Template(parts, *span);
                }
                args.push(Attr {
                    name: PATH.into(),
                    value,
                    span: *span,
                    written: false,
                });
            }
        }
        for children in node.child_lists_mut() {
            calls(children, needed, root, site, keys);
        }
    }
}

pub(super) fn escape(span: Span) -> SyntaxError {
    error(span, "A localId is private. Use it only as an element's id and the argument of focus in this component. Pass a public ID to another component.")
}
