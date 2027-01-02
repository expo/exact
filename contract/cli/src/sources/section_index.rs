//! LLP 1084. Project the sections before windowing. The rail uses the same
//! keys as the list, including the ones without a mounted view.
use contract_syntax::{
    Action, Attr, BinOp, Component, Expr, File, Node, Param, Span, Stmt, StyleDecl, SyntaxError,
    TemplatePart, TypeExpr, VisitSpans,
};

pub(super) fn expand(file: &mut File, target: Option<&str>) -> Result<(), SyntaxError> {
    let mut rails = Rails {
        ios: matches!(target, None | Some("ios")),
        styles: &file.styles,
        components: Vec::new(),
    };
    for component in &mut file.components {
        if index_attr(&component.view).is_none() {
            continue;
        }
        let view = &mut component.view;
        let single = view.len() == 1;
        let needs_panel = rails.visit(view, &mut component.actions)?;
        if let Some(a) = index_attr(view) {
            let fix = if a.name == "searchSectionIndex" {
                "Put `searchSectionIndex` on the list that contains the indexed sections."
            } else {
                "Put `sectionIndexLabel` on a direct section of a grouped list or on the section in its single keyed loop. Filter the groups before the loop."
            };
            return Err(refuse(a.span, fix));
        }
        if single && needs_panel {
            let span = view[0].span();
            *view = vec![Node::Element {
                tag: "column".into(),
                positional: Vec::new(),
                attrs: vec![containing_block(span)],
                span,
                instance: 0,
                children: std::mem::take(view).into(),
            }];
        }
    }
    file.components.extend(rails.components);
    Ok(())
}

fn index_attr(nodes: &[Node]) -> Option<&Attr> {
    Node::walk_once(nodes).find_map(|node| match node {
        Node::Element { attrs, .. } => attrs
            .iter()
            .find(|a| matches!(a.name.as_str(), "sectionIndexLabel" | "searchSectionIndex")),
        _ => None,
    })
}

fn refuse(span: Span, message: &str) -> SyntaxError {
    SyntaxError {
        id: "lower-grouped-list",
        message: message.into(),
        span,
    }
}

fn attr(name: &str, value: Expr) -> Attr {
    Attr {
        name: name.into(),
        span: value.span(),
        value,
        written: false,
    }
}

fn containing_block(span: Span) -> Attr {
    attr("position", Expr::Str("relative".into(), span))
}

struct Rails<'a> {
    ios: bool,
    styles: &'a [StyleDecl],
    components: Vec<Component>,
}

impl Rails<'_> {
    // A branch has no box. Carry the rail up to the first element that can
    // contain it, leaving a route's scroller directly below its header.
    fn visit(
        &mut self,
        nodes: &mut Vec<Node>,
        actions: &mut Vec<Action>,
    ) -> Result<bool, SyntaxError> {
        let mut needs_panel = false;
        let mut i = 0;
        while i < nodes.len() {
            let node = &mut nodes[i];
            let mut inside = false;
            for (children, _) in node.scoped_child_lists_mut() {
                inside |= self.visit(children, actions)?;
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
                needs_panel |= inside;
                continue;
            };
            if inside && !attrs.iter().any(|a| a.name == "position") {
                attrs.push(containing_block(*span));
            }
            if tag == "list" {
                if let Some(rail) = self.list(attrs, children, *span, actions)? {
                    nodes.insert(i, rail);
                    needs_panel |= self.ios;
                    i += 1;
                }
            }
        }
        Ok(needs_panel)
    }

    fn list(
        &mut self,
        attrs: &mut Vec<Attr>,
        children: &mut [Node],
        span: Span,
        actions: &mut Vec<Action>,
    ) -> Result<Option<Node>, SyntaxError> {
        let windowed = attrs
            .iter()
            .any(|a| a.name == "virtualized" && matches!(a.value, Expr::Bool(true, _)));
        let serial = self.components.len();
        let prefix = format!("sectionIndex${serial}");
        let search = take(attrs, "searchSectionIndex");
        let Some((labels, keys)) = entries(children, &prefix, span, self.ios, windowed)? else {
            if let Some(search) = search {
                return Err(refuse(search.span(), "`searchSectionIndex` needs a direct section with `sectionIndexLabel` or a single keyed loop of indexed sections. Put the search field in the first one."));
            }
            return Ok(None);
        };
        self.check_list(attrs, span)?;
        let mut args = vec![
            attr("sectionIndexLabel", labels),
            attr(
                "searchSectionIndex",
                search.unwrap_or(Expr::Bool(false, span)),
            ),
        ];
        // A typed use keeps view locals and the state of each repeated rail
        // in their own scope. An empty body checks the same inputs on other hosts.
        let template = include_str!("section_index.contract");
        let mut rail = contract_syntax::parse(template)?.components.remove(0);
        rail.visit_spans(&mut |s| *s = span);
        if !self.ios {
            rail = Component {
                props: rail
                    .props
                    .into_iter()
                    .filter(|p| args.iter().any(|a| a.name == p.name))
                    .collect(),
                view: vec![Node::Empty(span)],
                span,
                ..Default::default()
            };
        } else {
            let id = if windowed {
                identity(attrs, Expr::Str(prefix, span))
            } else {
                Expr::Str(String::new(), span)
            };
            // Bind the keys here. Their type is inferred from the loop, so a
            // numeric key reaches the window without a conversion to text.
            let name = format!("sectionJump${serial}");
            actions.push(reveal(name.clone(), windowed, span));
            args.push(attr("jump", Expr::Call(name, vec![id, keys].into(), span)));
            if let Some(test) = attrs.iter().find(|a| a.name == "testId") {
                args.push(attr("identifier", test.value.clone()));
            } else {
                rail.props.retain(|p| p.name != "identifier");
                if let Node::Element { attrs, .. } = &mut rail.view[0] {
                    take(attrs, "testId");
                }
            }
        }
        rail.name = format!("SectionIndex${serial}");
        let call = Node::Use {
            name: rail.name.clone(),
            args,
            children: Default::default(),
            span,
        };
        self.components.push(rail);
        Ok(Some(call))
    }

    fn check_list(&self, attrs: &mut Vec<Attr>, span: Span) -> Result<(), SyntaxError> {
        let style = |name: &str| {
            self.styles
                .iter()
                .find(|s| s.name == name)
                .map(|s| s.attrs.as_slice())
        };
        let class = contract_lower::style_class_rows(attrs, &style, &[])
            .ok()
            .flatten();
        let rows = class.as_ref().map_or(&[][..], |(_, rows)| rows.as_slice());
        let all = || attrs.iter().chain(rows);
        if !all()
            .find(|a| a.name == "listStyle")
            .is_some_and(|a| matches!(&a.value, Expr::Str(s, _) if s != "none"))
        {
            return Err(refuse(span, "`sectionIndexLabel` needs a grouped list. Set `listStyle` to `plain`, `grouped` or `inset-grouped`."));
        }
        if self.ios {
            if let Some(a) = all().find(|a| {
                matches!(
                    a.name.as_str(),
                    "margin-right" | "margin-left" | "margin" | "margin-inline"
                )
            }) {
                return Err(refuse(a.span, "Use `margin-inline-end` for extra space beside the section index and `margin-inline-start` for the opposite side."));
            }
            let margin = all()
                .find(|a| a.name == "margin-inline-end")
                .map(|a| a.value.clone());
            let extra = Expr::Number(24., span);
            let space = match margin {
                Some(m) => Expr::Binary(BinOp::Add, Box::new(m), Box::new(extra), span),
                None => extra,
            };
            take(attrs, "margin-inline-end");
            attrs.push(attr("margin-inline-end", space));
        }
        Ok(())
    }
}

fn reveal(name: String, windowed: bool, span: Span) -> Action {
    let var = |name: &str| Expr::Ident(name.into(), span);
    let param = |name: &str, ty: Option<&str>| Param {
        name: name.into(),
        ty: ty.map(|t| TypeExpr::Named(t.into(), span)),
        span,
    };
    let option = |name: &str, v: &str| {
        Expr::NamedArg(name.into(), Box::new(Expr::Str(v.into(), span)), span)
    };
    let mut args = Vec::new();
    if windowed {
        args.push(var("listId"));
    }
    args.extend([
        var("k"),
        option("block", "start"),
        option("behavior", "instant"),
    ]);
    let scroll = Stmt::Command {
        name: "scrollIntoView".into(),
        args,
        span,
    };
    Action {
        name,
        span,
        params: vec![
            param("listId", Some("string")),
            param("keys", None),
            param("n", Some("number")),
        ],
        requires: Vec::new(),
        body: vec![Stmt::Match {
            subject: Expr::Call("at".into(), vec![var("keys"), var("n")].into(), span),
            some: ("k".into(), vec![scroll]),
            none: Vec::new(),
            span,
        }],
    }
}

fn take(attrs: &mut Vec<Attr>, name: &str) -> Option<Expr> {
    let index = attrs.iter().position(|a| a.name == name)?;
    Some(attrs.remove(index).value)
}

fn identity(attrs: &mut Vec<Attr>, value: Expr) -> Expr {
    if let Some(a) = attrs.iter().find(|a| a.name == "id") {
        return a.value.clone();
    }
    attrs.push(attr("id", value.clone()));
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
) -> Result<Option<(Expr, Expr)>, SyntaxError> {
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
            return Ok(None);
        };
        let Some((title, attrs)) = label(section) else {
            return Ok(None);
        };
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
            let parts = vec![
                TemplatePart::Text(format!("{prefix}-")),
                TemplatePart::Expr(key.clone()),
            ];
            identity(attrs, Expr::Template(parts, span))
        } else {
            key.clone()
        };
        return Ok(Some((map(title), map(key))));
    }
    let mut seen = std::collections::HashSet::new();
    let mut labels = Vec::new();
    let mut keys = Vec::new();
    for (i, node) in nodes.iter_mut().enumerate() {
        if let Some((title, attrs)) = label(node) {
            if let Expr::Str(label, at) = &title {
                if !seen.insert(label.clone()) {
                    return Err(refuse(
                        *at,
                        "Give each indexed section a different `sectionIndexLabel`.",
                    ));
                }
            }
            labels.push(title);
            if ios {
                keys.push(identity(attrs, Expr::Str(format!("{prefix}-{i}"), span)));
            }
        }
    }
    Ok((!labels.is_empty()).then(|| {
        (
            Expr::List(labels.into(), span),
            Expr::List(keys.into(), span),
        )
    }))
}
