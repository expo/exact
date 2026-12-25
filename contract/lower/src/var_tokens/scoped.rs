//! Element properties follow the expanded tree, including the element around a slot.
use super::*;
use crate::{dataset, err, Lowerer};
use contract_syntax::BinOp;
use contract_types::{Ref, Scope, Ty};
use exact_plan::ArmsId;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Declarations = BTreeMap<String, (String, Span)>;

impl Tokens {
    /// Index all source units before rewriting any row. An imported component
    /// can supply the property that shadows a design token in its caller.
    pub fn declare_elements(&mut self, file: &File) {
        for c in file.components.iter().chain(&file.members) {
            for node in Node::walk(&c.view) {
                if let Node::Element { tag, attrs, .. } = node {
                    for a in attrs.iter().filter(|a| dataset::custom(tag, &a.name)) {
                        self.properties
                            .entry(a.name[2..].to_owned())
                            .or_insert_with(|| (c.declared_name().to_owned(), a.span));
                    }
                }
            }
        }
    }
}

fn references(e: &Expr, mut visit: impl FnMut(String)) {
    let mut scan = |s: &str| {
        let mut pending = calls(s, false, &mut None);
        while let Some(call) = pending.pop() {
            if let Found::Call { name, fallback, .. } = call {
                visit(name);
                if let Some(other) = fallback {
                    pending.extend(calls(&other, false, &mut None));
                }
            }
        }
    };
    for part in e.walk() {
        match part {
            Expr::Str(s, _) => scan(s),
            Expr::Template(parts, _) => {
                for p in parts {
                    if let TemplatePart::Text(s) = p {
                        scan(s);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub(crate) struct Properties {
    declarations: Declarations,
    pub(crate) references: BTreeSet<String>,
    pub(crate) design: BTreeSet<String>,
    used: BTreeSet<String>,
    stack: Vec<BTreeMap<String, (Expr, Ty)>>,
}

impl Properties {
    pub(crate) fn new(file: &File) -> Self {
        let mut p = Self::default();
        let mut tokens = Tokens::default();
        tokens.declare_elements(file);
        p.declarations = tokens.properties;
        if p.declarations.is_empty() {
            return p;
        }
        let mut dependencies = BTreeMap::<String, Vec<String>>::new();
        let mut pending = Vec::new();
        for a in file
            .styles
            .iter()
            .chain(&file.decorations)
            .chain(&file.atoms)
            .flat_map(|s| &s.attrs)
        {
            references(&a.value, |n| pending.push(n));
        }
        for c in &file.components {
            for node in Node::walk(&c.view) {
                match node {
                    Node::Element { attrs, .. }
                    | Node::WithStyle { attrs, .. }
                    | Node::Use { args: attrs, .. } => {
                        for a in attrs {
                            if let Some(name) = a.name.strip_prefix("--") {
                                references(&a.value, |n| {
                                    dependencies.entry(name.into()).or_default().push(n)
                                });
                            } else if tags::style(&a.name) || matches!(node, Node::Use { .. }) {
                                references(&a.value, |n| pending.push(n));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        while let Some(n) = pending.pop() {
            if p.references.insert(n.clone()) && p.declarations.contains_key(&n) {
                pending.extend(dependencies.remove(&n).unwrap_or_default());
                p.used.insert(n);
            }
        }
        p
    }
}

// A body compiled away from its caller cannot see a declaration around its use.
pub(crate) fn placed(file: &File) -> BTreeSet<&str> {
    let p = Properties::new(file);
    let mut placed = BTreeSet::new();
    if p.used.is_empty() {
        return placed;
    }
    let reads = |e: &Expr| {
        let mut found = false;
        references(e, |name| found |= p.used.contains(&name));
        found
    };
    let classes = file
        .styles
        .iter()
        .any(|s| s.attrs.iter().any(|a| reads(&a.value)));
    for c in &file.components {
        for node in Node::walk(&c.view) {
            match node {
                Node::Use { name, args, .. } if args.iter().any(|a| reads(&a.value)) => {
                    placed.insert(name.as_str());
                }
                Node::Element { attrs, .. } | Node::WithStyle { attrs, .. }
                    if attrs.iter().any(|a| {
                        reads(&a.value)
                            || classes && a.name == "class"
                            || a.name
                                .strip_prefix("--")
                                .is_some_and(|n| p.used.contains(n))
                    }) =>
                {
                    placed.insert(c.name.as_str());
                }
                _ => {}
            }
        }
    }
    placed
}

impl Lowerer<'_> {
    pub(crate) fn property_scope(
        &mut self,
        tag: &str,
        attrs: &[Attr],
        scope: &Scope,
        arm: Option<ArmsId>,
        locals: u16,
    ) -> Result<Option<Box<Scope>>, LowerError> {
        if self.sharing.properties.used.is_empty() {
            return Ok(None);
        }
        let mut frame = BTreeMap::new();
        let mut names = Vec::new();
        for a in attrs {
            if !dataset::custom(tag, &a.name)
                || !self.sharing.properties.used.contains(&a.name[2..])
            {
                continue;
            }
            let name = &a.name[2..];
            let span = a.value.span();
            let depth = self.sharing.properties.stack.len();
            let key = format!("$css{depth}_{name}");
            let entry = match &a.value {
                Expr::Str(..) | Expr::Number(..) | Expr::None(_) => (a.value.clone(), Ty::Unknown),
                _ => {
                    let direct = match &a.value {
                        Expr::Ident(n, _) => scope.lookup(n),
                        _ => None,
                    };
                    let (binding, ty) = match direct {
                        Some((r, t))
                            if !matches!(r, Ref::Item(1..) | Ref::Index(1..) | Ref::Bound(1..)) =>
                        {
                            (r, t.clone())
                        }
                        _ => {
                            let (code, ty) = self.typed_code(&a.value, scope, locals)?;
                            let name = format!("$css{}_{name}", self.derives.len());
                            let (index, _) = if arm.is_none() {
                                self.push_view_derive(name, &ty, code, span)?
                            } else {
                                self.push_unsettled_derive(name, &ty, code, arm, span)?
                            };
                            (Ref::Derive(index), ty)
                        }
                    };
                    names.push((key.clone(), binding, ty.clone()));
                    (Expr::Ident(key, span), ty)
                }
            };
            frame.insert(name.to_owned(), entry);
        }
        if frame.is_empty() {
            return Ok(None);
        }
        self.sharing.properties.stack.push(frame);
        let mut inner = Box::new(scope.clone());
        inner.push(names);
        Ok(Some(inner))
    }

    pub(crate) fn pop_properties(&mut self) {
        self.sharing.properties.stack.pop();
    }

    pub(crate) fn resolve_properties(
        &self,
        tag: &str,
        attrs: &mut std::borrow::Cow<'_, [Attr]>,
    ) -> Result<(), LowerError> {
        let p = &self.sharing.properties;
        if p.used.is_empty() {
            return Ok(());
        }
        for i in 0..attrs.len() {
            let a = &attrs[i];
            if dataset::custom(tag, &a.name) {
                let name = &a.name[2..];
                if let Some((value @ Expr::Ident(..), _)) = p.stack.last().and_then(|f| f.get(name))
                {
                    if let Some(e) = dataset::refused(a) {
                        return Err(e);
                    }
                    attrs.to_mut()[i].value = value.clone();
                }
            } else if tags::style(&a.name) && mentions(&a.value, &|_| true) {
                let mut resolver = Resolver {
                    p,
                    active: Vec::new(),
                    budget: 16 * 1024 * 1024,
                };
                resolver.expr(&mut attrs.to_mut()[i].value, p.stack.len())?;
            }
        }
        Ok(())
    }
}

struct Resolver<'a> {
    p: &'a Properties,
    active: Vec<(usize, String)>,
    budget: usize,
}

impl Resolver<'_> {
    fn expr(&mut self, e: &mut Expr, end: usize) -> Result<(), LowerError> {
        match e {
            Expr::Str(s, span) => *e = self.text(s, *span, end, &mut None)?,
            Expr::Template(parts, span) => {
                let mut quote = None;
                for part in parts {
                    match part {
                        TemplatePart::Text(s) => {
                            let next = self.text(s, *span, end, &mut quote)?;
                            if !matches!(next, Expr::Str(ref v, _) if v == s) {
                                *part = TemplatePart::Expr(next);
                            }
                        }
                        TemplatePart::Expr(e) if quote.is_none() => self.expr(e, end)?,
                        _ => {}
                    }
                }
            }
            Expr::Ternary(test, yes, _, _)
                if test.walk().any(
                    |e| matches!(e, Expr::Ident(n, _) if n == contract_syntax::EXACT_RM_RESOURCE),
                ) && mentions(yes, &|_| true) =>
            {
                return err(
                    "lower-attr-value",
                    "Move this custom property read outside `@media`.",
                    yes.span(),
                );
            }
            Expr::Ternary(_, a, b, _)
            | Expr::Match {
                some: a, none: b, ..
            }
            | Expr::Let {
                value: a, body: b, ..
            }
            | Expr::Binary(BinOp::Add, a, b, _) => {
                self.expr(a, end)?;
                self.expr(b, end)?;
            }
            Expr::Typed(inner, ..) => self.expr(inner, end)?,
            _ => {}
        }
        Ok(())
    }

    fn text(
        &mut self,
        s: &str,
        span: Span,
        end: usize,
        quote: &mut Option<char>,
    ) -> Result<Expr, LowerError> {
        self.budget = self
            .budget
            .checked_sub(s.len() + 1)
            .ok_or_else(|| LowerError {
                id: "lower-attr-value",
                message: "Split this custom property value. Substitution exceeds 16 MiB.".into(),
                span,
            })?;
        let mut parts = Vec::new();
        let mut from = 0;
        for call in calls(s, false, quote) {
            let Found::Call { at, name, fallback } = call else {
                continue;
            };
            if host_property(&name) {
                continue;
            }
            let value = self.read(&name, fallback.as_deref(), span, end)?;
            if at.start == 0 && at.end == s.len() {
                return Ok(value);
            }
            if from < at.start {
                parts.push(TemplatePart::Text(s[from..at.start].into()));
            }
            parts.push(TemplatePart::Expr(value));
            if s[at.end..].starts_with(adjacent) {
                parts.push(TemplatePart::Text(" ".into()));
            }
            from = at.end;
        }
        if from == 0 {
            return Ok(Expr::Str(s.into(), span));
        }
        if from < s.len() {
            parts.push(TemplatePart::Text(s[from..].into()))
        }
        let result = Expr::Template(parts, span);
        Ok(crate::values::constant_text(&result).map_or(result, |s| Expr::Str(s, span)))
    }

    fn read(
        &mut self,
        name: &str,
        fallback: Option<&str>,
        span: Span,
        end: usize,
    ) -> Result<Expr, LowerError> {
        if self.active.len() >= 64 {
            return err(
                "lower-attr-value",
                "Shorten this chain of custom properties to 64 levels.",
                span,
            );
        }
        let mut options = vec![];
        let mut found = false;
        let mut result = None;
        for i in (0..end).rev() {
            let Some((value, ty)) = self.p.stack[i].get(name) else {
                continue;
            };
            found = true;
            if matches!(value, Expr::None(_)) || matches!(value, Expr::Str(s, _) if s.is_empty()) {
                continue;
            }
            let key = (i, name.to_string());
            if self.active.contains(&key) {
                return err(
                    "lower-attr-value",
                    format!("Break the custom property cycle at `--{name}`."),
                    value.span(),
                );
            }
            self.active.push(key);
            let mut value = value.clone();
            self.expr(&mut value, i + 1)?;
            self.active.pop();
            if let Ty::Option(inner) = ty {
                options.push((value, **inner == Ty::Number));
            } else {
                result = Some(value);
                break;
            }
        }
        // CSS counts references in a declaration's unused fallback in its cycle.
        if !self.active.is_empty() && (result.is_some() || self.p.design.contains(name)) {
            if let Some(other) = fallback {
                self.text(other, span, end, &mut None)?;
            }
        }
        let mut value = if let Some(v) = result {
            v
        } else if self.p.design.contains(name) {
            Expr::Str(name.into(), span)
        } else if let Some(other) = fallback {
            self.active.push((end, name.to_string()));
            let v = self.text(other, span, end, &mut None)?;
            self.active.pop();
            v
        } else if found {
            Expr::Str("unset".into(), span)
        } else {
            let location = self
                .p
                .declarations
                .get(name)
                .map(|(component, at)| {
                    format!(
                        " Its declaration in `{component}` on line {} is outside this branch.",
                        at.line
                    )
                })
                .unwrap_or_default();
            return err(
                "forma-unknown-token",
                format!("Declare `--{name}` on this element or an ancestor, or supply a fallback.{location}"),
                span,
            );
        };
        for (subject, number) in options.into_iter().rev() {
            let var = "$value".to_owned();
            let mut some = Expr::Ident(var.clone(), span);
            if number {
                if let Expr::Str(text, _) = &value {
                    if let Some(n) = exact_num::css_f64(text) {
                        value = Expr::Number(n, span);
                    } else if text == "unset" {
                        value = Expr::None(span);
                    }
                }
            }
            if number
                && !matches!(
                    value,
                    Expr::Number(..) | Expr::None(..) | Expr::Match { .. }
                )
            {
                some = Expr::Template(vec![TemplatePart::Expr(some)], span);
            }
            value = Expr::Match {
                subject: Box::new(subject),
                var,
                some: Box::new(some),
                none: Box::new(value),
                span,
            };
        }
        Ok(value)
    }
}
