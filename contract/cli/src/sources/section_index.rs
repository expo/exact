//! LLP 1084. Project the sections before windowing. The rail uses the same
//! keys as the list, including the ones without a mounted view.
use contract_syntax::{
    Attr, Component, Expr, File, Node, Span, SyntaxError, TemplatePart, VisitSpans,
};

pub(super) fn expand(file: &mut File, target: Option<&str>) -> Result<(), SyntaxError> {
    let mut serial = 0;
    for component in &mut file.components {
        if !Node::walk_once(&component.view).any(|n| {
            matches!(n, Node::Element { tag, attrs, .. }
                if tag == "section" && attrs.iter().any(|a| a.name == "sectionIndexLabel"))
        }) {
            continue;
        }
        let mut view = std::mem::take(&mut component.view);
        let single = view.len() == 1;
        visit(
            &mut view,
            component,
            &mut serial,
            matches!(target, None | Some("ios")),
        )?;
        // A component whose list was its root still needs one root.
        if single && view.len() == 2 {
            view = vec![Node::Element {
                tag: "column".into(),
                positional: Vec::new(),
                attrs: vec![containing_block(view[0].span())],
                span: view[0].span(),
                instance: 0,
                children: view.into(),
            }];
        }
        component.view = view;
    }
    Ok(())
}

fn containing_block(span: Span) -> Attr {
    Attr {
        name: "position".into(),
        value: Expr::Str("relative".into(), span),
        span,
        written: false,
    }
}

fn visit(
    nodes: &mut Vec<Node>,
    owner: &mut Component,
    serial: &mut usize,
    ios: bool,
) -> Result<(), SyntaxError> {
    let mut i = 0;
    while i < nodes.len() {
        let node = &mut nodes[i];
        let mut added_index = false;
        for (list, _) in node.scoped_child_lists_mut() {
            let len = list.len();
            visit(list, owner, serial, ios)?;
            added_index |= list.len() > len;
        }
        i += 1;
        let Node::Element {
            tag,
            attrs,
            children,
            span,
            ..
        } = node
        else {
            continue;
        };
        // Keep a short list's rail inside its panel. A route already positions
        // its page, and its list must stay a direct child of that page.
        if added_index && !attrs.iter().any(|a| a.name == "position") {
            attrs.push(containing_block(*span));
        }
        if tag != "list" {
            continue;
        }
        let windowed = attrs
            .iter()
            .any(|a| a.name == "virtualized" && matches!(a.value, Expr::Bool(true, _)));
        let prefix = format!("sectionRail{serial}");
        let Some((labels, keys)) = entries(children, &prefix, *span, ios, windowed) else {
            continue;
        };
        *serial += 1;
        let search = take(attrs, "searchSectionIndex").unwrap_or(Expr::Bool(false, *span));
        if !ios {
            continue;
        }
        let id = if windowed {
            identity(attrs, &prefix, *span)
        } else {
            Expr::Str(String::new(), *span)
        };
        attrs.push(Attr {
            name: "margin-inline-end".into(),
            value: Expr::Number(24., *span),
            span: *span,
            written: false,
        });
        let template = include_str!("section_index.contract");
        let source = if windowed {
            template.to_owned()
        } else {
            template.replace("railList, k,", "k,")
        };
        let mut rail = contract_syntax::parse(&source.replace("rail", &prefix))?
            .components
            .remove(0);
        rail.visit_spans(&mut |s| *s = *span);
        for (binding, expr) in rail.derives.iter_mut().zip([labels, keys, search, id]) {
            binding.expr = expr;
        }
        owner.states.extend(rail.states);
        owner.derives.extend(rail.derives);
        owner.actions.extend(rail.actions);
        nodes.insert(i, rail.view.remove(0));
        i += 1;
    }
    Ok(())
}

fn take(attrs: &mut Vec<Attr>, name: &str) -> Option<Expr> {
    let index = attrs.iter().position(|a| a.name == name)?;
    Some(attrs.remove(index).value)
}

fn identity(attrs: &mut Vec<Attr>, name: &str, span: Span) -> Expr {
    if let Some(a) = attrs.iter().find(|a| a.name == "id") {
        return a.value.clone();
    }
    let value = Expr::Str(name.into(), span);
    attrs.push(Attr {
        name: "id".into(),
        value: value.clone(),
        span,
        written: false,
    });
    value
}

fn label(node: &mut Node) -> Option<(Expr, &mut Vec<Attr>)> {
    let Node::Element { tag, attrs, .. } = node else {
        return None;
    };
    if tag != "section" {
        return None;
    }
    Some((take(attrs, "sectionIndexLabel")?, attrs))
}

fn entries(
    nodes: &mut [Node],
    prefix: &str,
    span: Span,
    ios: bool,
    windowed: bool,
) -> Option<(Expr, Expr)> {
    if let [Node::Each {
        var,
        index,
        list,
        key,
        body,
        ..
    }] = nodes
    {
        let [section] = body.as_mut_slice() else {
            return None;
        };
        let (title, attrs) = label(section)?;
        let map = |expr| {
            let params = std::iter::once(var.clone()).chain(index.clone()).collect();
            let arrow = Expr::Arrow {
                params,
                body: Box::new(expr),
                span,
            };
            Expr::Call("map".into(), vec![list.clone(), arrow].into(), span)
        };
        let key = if ios && !windowed {
            if let Some(a) = attrs.iter().find(|a| a.name == "id") {
                a.value.clone()
            } else {
                let value = Expr::Template(
                    vec![
                        TemplatePart::Text(format!("{prefix}-")),
                        TemplatePart::Expr(key.clone()),
                    ],
                    span,
                );
                attrs.push(Attr {
                    name: "id".into(),
                    value: value.clone(),
                    span,
                    written: false,
                });
                value
            }
        } else {
            key.clone()
        };
        return Some((map(title), map(key)));
    }
    let mut labels = Vec::new();
    let mut keys = Vec::new();
    for (i, node) in nodes.iter_mut().enumerate() {
        if let Some((title, attrs)) = label(node) {
            labels.push(title);
            if ios {
                keys.push(identity(attrs, &format!("{prefix}Section{i}"), span))
            }
        }
    }
    (!labels.is_empty()).then(|| {
        (
            Expr::List(labels.into(), span),
            Expr::List(keys.into(), span),
        )
    })
}
