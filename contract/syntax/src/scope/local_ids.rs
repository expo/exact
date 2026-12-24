//! Check private targets while the written component still owns all its names.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn error(span: Span, message: impl Into<String>) -> SyntaxError {
    SyntaxError {
        id: "syntax-local-id",
        message: message.into(),
        span,
    }
}

pub(super) struct Targets<'a> {
    ids: BTreeMap<String, (Span, bool)>,
    slots: &'a BTreeSet<String>,
    repeated: bool,
}

impl Rewriter<'_> {
    pub(super) fn region_nodes(&mut self, slot: Option<&str>, nodes: &mut [Node]) -> R {
        let Some(targets) = &mut self.targets else {
            return self.nodes(nodes);
        };
        let outer = targets.repeated;
        targets.repeated |= slot.is_none_or(|name| targets.slots.contains(name));
        self.nodes(nodes)?;
        self.targets.as_mut().unwrap().repeated = outer;
        Ok(())
    }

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
        if declare && targets.repeated {
            return Err(error(*span, "A localId needs one element per instance. Declare it in a component inside the loop or repeated slot."));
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
                TemplatePart::Expr(Expr::Ident(LOCAL_ID_PATH.into(), at)),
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
    let repeated = std::cell::OnceCell::new();
    for i in 0..file.components.len() {
        let c = &mut file.components[i];
        let mut names = BTreeSet::new();
        let mut ids = BTreeMap::new();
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
            ids.insert(d.name.clone(), (*at, false));
            d.expr = path(i == 0, *at, format!(":f{}", names.len()));
        }
        if names.is_empty() {
            continue;
        }
        let scope = Scope::default();
        let mut check = Rewriter::new(&scope, None);
        let slots = repeated.get_or_init(|| {
            crate::inline::split_slots(file, false)
                .into_iter()
                .map(str::to_owned)
                .collect()
        });
        check.targets = Some(Targets {
            ids,
            slots,
            repeated: false,
        });
        let c = &mut file.components[i];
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
                name: LOCAL_ID_PATH.into(),
                ty: Some(TypeExpr::Named("string".into(), c.span)),
                span: c.span,
            });
        }
        calls(&mut c.view, &needed, i == 0, &mut 0, &mut Vec::new());
    }
    if let Some(syntax) = file.names.vnext.as_deref_mut() {
        needed.remove(&file.components[0].name);
        for preview in &mut syntax.previews {
            calls(&mut preview.body, &needed, true, &mut 0, &mut Vec::new());
        }
        for scenario in &mut syntax.assert_scenarios {
            if needed.contains(&scenario.component) {
                scenario.args.push(Attr {
                    name: LOCAL_ID_PATH.into(),
                    value: path(true, scenario.span, String::new()),
                    span: scenario.span,
                    written: false,
                });
            }
        }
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
            let capture = push_key(keys, key, body, keyed_call, *span);
            calls(body, needed, root, site, keys);
            keys.pop();
            if *site != before {
                bind_key(body, capture);
            }
            continue;
        }
        if let Node::Use {
            name, args, span, ..
        } = node
        {
            if needed.contains(name) {
                *site += 1;
                let value = path(root, *span, format!(":u{site}"));
                args.push(Attr {
                    name: LOCAL_ID_PATH.into(),
                    value: keyed(value, keys, *span),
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

// Keep the direct row element visible to collection and swipe lowering.
// Only a name shadowed on the way to a target needs a separate binding.
pub(crate) fn push_key(
    keys: &mut Vec<Expr>,
    key: &Expr,
    body: &[Node],
    keyed_call: bool,
    span: Span,
) -> Option<Binding> {
    let value = Expr::Call(LOCAL_ID_KEY.into(), vec![key.clone()], span);
    let shadowed = !keyed_call
        && Node::walk(body).any(|n| {
            n.scoped_child_lists().any(|(_, binds)| {
                !binds.is_empty()
                    && key
                        .walk()
                        .any(|e| matches!(e, Expr::Ident(id, _) if binds.contains(id)))
            })
        });
    if shadowed {
        let name = format!("@row{}", keys.len());
        keys.push(Expr::Ident(name.clone(), span));
        Some(Binding {
            name,
            expr: value,
            span,
        })
    } else {
        keys.push(value);
        None
    }
}

pub(crate) fn bind_key(body: &mut Vec<Node>, capture: Option<Binding>) {
    if let Some(Binding { name, expr, span }) = capture {
        let body = match body.as_mut_slice() {
            [Node::Element { children, .. }] => children,
            _ => body,
        };
        *body = vec![Node::Let {
            name,
            value: expr,
            body: std::mem::take(body),
            span,
        }];
    }
}

fn keyed(value: Expr, keys: &[Expr], span: Span) -> Expr {
    if keys.is_empty() {
        return value;
    }
    let mut parts = vec![TemplatePart::Expr(value)];
    for key in keys {
        parts.push(TemplatePart::Text(":k".into()));
        parts.push(TemplatePart::Expr(key.clone()));
    }
    Expr::Template(parts, span)
}

impl Node {
    /// An editor supplied through a slot needs the receiver's yield site and row keys.
    pub fn has_local_id_calls(nodes: &[Node]) -> bool {
        Node::walk(nodes).any(|n| {
            matches!(n, Node::Use { args, .. }
            if args.iter().any(|a| a.name == LOCAL_ID_PATH))
        })
    }
}

pub(crate) fn qualify_fill(nodes: &mut [Node], site: usize, keys: &[Expr]) {
    for node in nodes {
        if let Node::Use { args, span, .. } = node {
            if let Some(path) = args.iter_mut().find(|a| a.name == LOCAL_ID_PATH) {
                let value = Expr::Template(
                    vec![
                        TemplatePart::Expr(path.value.clone()),
                        TemplatePart::Text(format!(":s{site}")),
                    ],
                    *span,
                );
                path.value = keyed(value, keys, *span);
            }
        }
        for children in node.child_lists_mut() {
            qualify_fill(children, site, keys);
        }
    }
}

pub(super) fn escape(span: Span) -> SyntaxError {
    error(span, "A localId is private. Use it only as an element's id and the argument of focus in this component. Pass a public ID to another component.")
}
