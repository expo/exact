//! The `with style` rows that cross the frame of a call with a key.
//!
//! Such a call cannot expand, so its component's body and the call's `children` lower apart from
//! each other. A body lowers once for each set of rows around its calls. `children` take the rows
//! that the body writes around them. A row whose value stays with the component that writes it is
//! refused at the first element that would take it.

use crate::components::{router_read, ContextKey, SiteContexts};
use crate::tags::{self, AttrTarget};
use crate::values::{check_style_value, reads_scheme, scheme_colour, style_syntax, StyleSyntax};
use crate::{err, LowerError, Lowerer, Ref, Ty};
use contract_syntax::inline::{is_popover, resolved_derives, subst_values};
use contract_syntax::{Attr, BinOp, Component, Expr, Node, Owner, Span, TemplatePart, VisitSpans};
use contract_types::Scope;
use exact_plan::SlotsId;
use std::collections::{BTreeMap, BTreeSet};

/// A state of the page, read in a shared body.
const ROOT: &str = "@root:";
/// A name that the element taking the row cannot read.
const LOST: &str = "@lost:";

/// Rows by the attribute they set, each with a value that reads nothing of its component.
type Rows = Vec<Attr>;

#[derive(Default)]
pub(crate) struct Styled<'a> {
    /// The shared components, where a call with a key can lose a style. Empty in other pages.
    called: BTreeMap<&'a str, &'a Component>,
    /// The states that live as long as the page, by index.
    states: BTreeMap<String, u32>,
    /// What stands around the calls of a body: [`ContextKey::style`] counts from one.
    around: Vec<Rows>,
    /// The rows that each component writes around its `children`, by the names it reads.
    drawn: BTreeMap<&'a str, Rows>,
}

/// The names that `value` reads from outside it.
pub(crate) fn free_names(value: &Expr) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    contract_syntax::inline::routes::collect_expr_idents(value, &mut BTreeSet::new(), &mut names);
    names
}

/// `value` with the names of `subst` replaced, and each other name that only its writer knows
/// marked [`LOST`]. No author can write a name that holds `@`.
fn carried(value: &Expr, subst: &BTreeMap<String, Expr>) -> Expr {
    let names = free_names(value).into_iter().filter_map(|name| {
        let lost = || Expr::Ident(format!("{LOST}{name}"), value.span());
        let known = name.starts_with('@') || name.ends_with('@') || name.ends_with("@page");
        let to = subst.get(&name).cloned();
        Some((name.clone(), to.or_else(|| (!known).then(lost))?))
    });
    subst_values(value, &names.collect())
}

/// One row for each attribute that `frames` set, the innermost one.
fn flatten(frames: &[Rows]) -> Rows {
    let mut rows = BTreeMap::new();
    for row in frames.iter().flatten() {
        rows.insert(row.name.as_str(), row);
    }
    rows.into_values().cloned().collect()
}

/// Whether two rows give an element the same value, wherever they are written.
fn same(a: &Attr, b: &Attr) -> bool {
    let bare = |row: &Attr| {
        let mut value = row.value.clone();
        value.visit_spans(&mut |span| *span = Span::default());
        value
    };
    a.name == b.name && bare(a) == bare(b)
}

/// The strings that `value` can be, as far as the source gives them.
fn strings(value: &Expr, out: &mut Vec<Expr>) {
    for result in crate::components_frames::style_results(value) {
        out.extend(constant_string(result));
    }
}

/// The strings that `value` can be, with each way that the choices inside a template can go.
fn choices(value: &Expr, out: &mut Vec<Expr>) {
    for result in crate::components_frames::style_results(value) {
        match constant_string(result) {
            Some(text) => out.push(text),
            None => {
                let texts = crate::shorthands::texts(result, &|_| None, &|_| false);
                let texts = texts.into_iter().flatten();
                out.extend(texts.map(|text| Expr::Str(text, result.span())));
            }
        }
    }
}

/// The strings that `value` is composed of. Another part can be known only at run time.
fn pieces(value: &Expr, out: &mut Vec<Expr>) {
    for result in crate::components_frames::style_results(value) {
        match result {
            Expr::Str(..) => out.push(result.clone()),
            Expr::Template(parts, span) => {
                for part in parts {
                    match part {
                        TemplatePart::Text(text) => out.push(Expr::Str(text.clone(), *span)),
                        TemplatePart::Expr(value) => pieces(value, out),
                    }
                }
            }
            Expr::Binary(BinOp::Add, left, right, _) => {
                pieces(left, out);
                pieces(right, out);
            }
            _ => {}
        }
    }
}

/// A string that is written, or composed of what is written.
fn constant_string(value: &Expr) -> Option<Expr> {
    match value {
        Expr::Str(..) => Some(value.clone()),
        _ => crate::keyframes::computed_string(value, &|_| None)
            .map(|text| Expr::Str(text, value.span())),
    }
}

pub(crate) fn named(args: &[Attr]) -> BTreeMap<String, Expr> {
    let args = args.iter();
    args.map(|a| (a.name.clone(), a.value.clone())).collect()
}

fn derives(c: &Component) -> BTreeMap<String, Expr> {
    // The checks refuse a derive that does not resolve.
    let derives = resolved_derives(c).unwrap_or_default().into_iter();
    derives.map(|(d, value)| (d.name.clone(), value)).collect()
}

impl<'a> Lowerer<'a> {
    /// `value` with each derive that is a literal written in. Expansion does this for every
    /// derive; a shared body still reads its own by name.
    pub(crate) fn literal_derives(&self, value: &Expr, scope: &Scope) -> Expr {
        let literals = free_names(value).into_iter().filter_map(|name| {
            let Some((Ref::Derive(at), _)) = scope.lookup(&name) else {
                return None;
            };
            let derive = self.root.derives.get(at as usize)?;
            let literal = matches!(derive.expr, Expr::Str(..) | Expr::Number(..));
            (literal && derive.name == name).then(|| (name, derive.expr.clone()))
        });
        subst_values(value, &literals.collect())
    }

    /// The declarations that the calls need: one for each context in `defs` and set of rows
    /// around a call. `None` where no call loses a style.
    pub(crate) fn styled_defs(
        &mut self,
        components: &BTreeMap<&'a str, (usize, &'a Component)>,
        defs: &BTreeMap<(String, ContextKey), ()>,
        owners: &[Owner],
        keyed: &BTreeSet<String>,
    ) -> Result<Option<BTreeMap<(String, ContextKey), ()>>, LowerError> {
        if !self.file.vnext().is_some_and(|v| v.keep_keyed_calls) {
            // Reuse `Prepared::keyed` from admission (avoiding a second file traversal) so
            // `check_style_inputs` still validates caller-supplied style strings for keyed
            // calls whose bodies were never expanded into `expanded.root`.
            self.components.styled.called = components
                .iter()
                .filter(|(name, _)| keyed.contains(**name))
                .map(|(name, (_, c))| (*name, *c))
                .collect();
            return Ok(None);
        }
        let states = self.root.states.iter().zip(owners).zip(0..);
        self.components.styled = Styled {
            called: components
                .iter()
                .map(|(name, (_, c))| (*name, *c))
                .collect(),
            states: states
                .filter(|((_, owner), _)| !matches!(owner, Owner::Arm { .. }))
                .map(|((s, _), i)| (s.name.clone(), i))
                .collect(),
            ..Styled::default()
        };
        let mut found = BTreeMap::new();
        let mut pending: Vec<(Option<&'a Component>, Rows)> = vec![(None, Rows::new())];
        while let Some((writer, rows)) = pending.pop() {
            let view = writer.map_or(&self.root.view, |c| &c.view);
            let mut calls = Vec::new();
            self.styled_calls(view, writer, false, &mut vec![rows], &mut calls)?;
            for (name, context) in calls {
                let plain = ContextKey {
                    style: 0,
                    ..context
                };
                let declared = defs.contains_key(&(name.to_owned(), plain));
                if declared && found.insert((name.to_owned(), context), ()).is_none() {
                    pending.push((
                        self.components.styled.called.get(name).copied(),
                        self.rows_around(context),
                    ));
                }
            }
        }
        Ok(Some(found))
    }

    /// Each call in `nodes` with its context, in the order written.
    fn styled_calls(
        &mut self,
        nodes: &'a [Node],
        writer: Option<&Component>,
        popover: bool,
        frames: &mut Vec<Rows>,
        calls: &mut Vec<(&'a str, ContextKey)>,
    ) -> Result<(), LowerError> {
        for node in nodes {
            let depth = frames.len();
            let mut inner = popover;
            match node {
                Node::Element { tag, attrs, .. } => {
                    inner = is_popover(attrs);
                    self.size_context(writer.unwrap_or(self.root), tag, attrs, frames)?;
                }
                Node::WithStyle { attrs, .. } => frames.push(attrs.clone()),
                Node::Use {
                    name, args, span, ..
                } => {
                    let sites: &SiteContexts = &self.components.site_contexts;
                    if let Some(&context) = sites.get(&(name.clone(), *span, popover)) {
                        let style = self.style_around(writer, frames);
                        calls.push((name, ContextKey { style, ..context }));
                    }
                    frames.push(self.rows_of_children(name, args)?);
                }
                _ => {}
            }
            for list in node.child_lists() {
                self.styled_calls(list, writer, inner, frames, calls)?;
            }
            frames.truncate(depth);
        }
        Ok(())
    }

    /// The rows that the declaration for `context` starts under.
    pub(crate) fn rows_around(&self, context: ContextKey) -> Rows {
        let at = (context.style as usize).checked_sub(1);
        at.map_or(Rows::new(), |at| self.components.styled.around[at].clone())
    }

    /// The style context of a call under `frames`, in the body of `writer` or in the page.
    fn style_around(&mut self, writer: Option<&Component>, frames: &[Rows]) -> u32 {
        let mut rows = flatten(frames);
        if rows.is_empty() || self.components.styled.called.is_empty() {
            return 0;
        }
        let known = match writer {
            Some(c) => self.page_router_of(c),
            None => {
                let states = self.components.styled.states.keys();
                let read = |name: &String| Expr::Ident(format!("{ROOT}{name}"), Span::default());
                states.map(|name| (name.clone(), read(name))).collect()
            }
        };
        let derives = derives(writer.unwrap_or(self.root));
        for row in &mut rows {
            let value = self.file.bind_data(row.value.clone(), writer);
            row.value = carried(&subst_values(&value, &derives), &known);
        }
        let around = &mut self.components.styled.around;
        let at = around.iter().position(|other| {
            other.len() == rows.len() && other.iter().zip(&rows).all(|(a, b)| same(a, b))
        });
        at.unwrap_or_else(|| {
            around.push(rows);
            around.len() - 1
        }) as u32
            + 1
    }

    /// The style context of a call that is lowered here.
    pub(crate) fn style_here(&mut self) -> u32 {
        let frames = std::mem::take(&mut self.inherited_styles);
        let writer = self.components.active_def.map(|_| self.root);
        let style = self.style_around(writer, &frames);
        self.inherited_styles = frames;
        style
    }

    fn page_router_of(&self, c: &Component) -> BTreeMap<String, Expr> {
        let router = router_read(self.types, c).map(|name| {
            let page = contract_syntax::inline::page_router(name);
            (name.to_owned(), Expr::Ident(page, c.span))
        });
        router.into_iter().collect()
    }

    /// The rows that the component `name` writes around its `children`, as a call with `args`
    /// reads them.
    pub(crate) fn rows_of_children(
        &mut self,
        name: &str,
        args: &[Attr],
    ) -> Result<Rows, LowerError> {
        let Some((&name, &c)) = self.components.styled.called.get_key_value(name) else {
            return Ok(Rows::new());
        };
        let mut rows = match self.components.styled.drawn.get(name) {
            Some(rows) => rows.clone(),
            None => {
                let rows = self.drawn_rows(c)?;
                self.components.styled.drawn.insert(name, rows.clone());
                rows
            }
        };
        if !rows.is_empty() {
            let mut known = self.page_router_of(c);
            known.extend(named(args));
            for row in &mut rows {
                row.value = carried(&row.value, &known);
            }
        }
        Ok(rows)
    }

    fn drawn_rows(&mut self, c: &'a Component) -> Result<Rows, LowerError> {
        let mut places = Vec::new();
        self.around_children(c, &c.view, &mut Vec::new(), &mut places)?;
        // Two places can write one value in two ways.
        let derives = derives(c);
        for row in places.iter_mut().flatten() {
            let value = self.file.bind_data(row.value.clone(), Some(c));
            row.value = subst_values(&value, &derives);
        }
        let Some(mut rows) = places.pop() else {
            return Ok(Rows::new());
        };
        for other in places {
            // `children` lower once, so a value has to be the same at each place.
            let holds = |all: &Rows, row: &Attr| all.iter().any(|r| same(r, row));
            let mut merged = flatten(&[rows.clone(), other.clone()]);
            for row in &mut merged {
                if !holds(&rows, row) || !holds(&other, row) {
                    row.value = Expr::Ident(LOST.into(), row.span);
                }
            }
            rows = merged;
        }
        Ok(rows)
    }

    /// Add what `nodes` write around each `children`, with the rows of the calls that draw it.
    fn around_children(
        &mut self,
        writer: &Component,
        nodes: &'a [Node],
        frames: &mut Vec<Rows>,
        places: &mut Vec<Rows>,
    ) -> Result<(), LowerError> {
        for node in nodes {
            let depth = frames.len();
            match node {
                Node::Children { .. } => places.push(flatten(frames)),
                Node::Element { tag, attrs, .. } => {
                    self.size_context(writer, tag, attrs, frames)?
                }
                Node::WithStyle { attrs, .. } => frames.push(attrs.clone()),
                Node::Use {
                    name,
                    args,
                    children,
                    ..
                } if !children.is_empty() => frames.push(self.rows_of_children(name, args)?),
                _ => {}
            }
            for list in node.child_lists() {
                self.around_children(writer, list, frames, places)?;
            }
            frames.truncate(depth);
        }
        Ok(())
    }

    /// Let the body that starts under `rows` read the states of the page that they name.
    pub(crate) fn bind_page_states(
        &self,
        rows: &Rows,
        root_slots: &[SlotsId],
        slots: &mut Vec<SlotsId>,
        scope: &mut Scope,
    ) {
        let names: BTreeSet<_> = rows.iter().flat_map(|r| free_names(&r.value)).collect();
        for name in names {
            let state = name.strip_prefix(ROOT);
            if let Some(&i) = state.and_then(|state| self.components.styled.states.get(state)) {
                let ty = self.types.components[0].slots[i as usize].clone();
                scope.push(vec![(name, Ref::Slot(slots.len() as u32), ty)]);
                slots.push(root_slots[i as usize]);
            }
        }
    }

    /// Refuse a row that an element would take and cannot read.
    pub(crate) fn check_carried(&self, rows: &[Attr], tag: &str) -> Result<(), LowerError> {
        if self.components.styled.called.is_empty() {
            return Ok(());
        }
        for row in rows {
            let names = free_names(&row.value);
            let Some(name) = names.iter().find_map(|name| name.strip_prefix(LOST)) else {
                continue;
            };
            let attr = &row.name;
            let why = match name.split(['#', '@', '~']).next() {
                Some("") | None => {
                    format!("`{attr}` differs between the places that draw `children`")
                }
                Some(name) => {
                    format!("`{attr}` reads `{name}`, which stays in the component that writes it")
                }
            };
            return err(
                "lower-component-style",
                format!("{why}. A call with `key=` keeps a component frame, so this inherited style cannot reach the `{tag}` on its other side. Write `{attr}` in the component that draws the `{tag}`, from its own state or a prop."),
                row.span,
            );
        }
        Ok(())
    }

    /// Check each string, and each choice by the system's scheme, that a call supplies to a style
    /// of `name`, as an expanded call is checked. The refusal points at the argument.
    pub(crate) fn check_style_inputs(
        &self,
        name: &str,
        args: BTreeMap<String, Expr>,
        scope: &Scope,
    ) -> Result<(), LowerError> {
        if !self.components.styled.called.contains_key(name) {
            return Ok(());
        }
        let mut args = args;
        let derived = |name: &String| self.root.derives.iter().any(|d| d.name == *name);
        if args.values().any(|v| free_names(v).iter().any(derived)) {
            let mut fixed = derives(self.root);
            fixed.retain(|_, value| constant_string(value).is_some());
            for value in args.values_mut() {
                *value = subst_values(value, &fixed);
            }
        }
        let mut pending = vec![(name.to_owned(), args)];
        let mut next = 0;
        while let Some((name, args)) = pending.get(next).cloned() {
            next += 1;
            let calls = self.check_strings(&name, &args, scope)?;
            // One call can reach another by several paths with the same strings.
            for call in calls {
                if !pending.contains(&call) {
                    pending.push(call);
                }
            }
        }
        Ok(())
    }

    /// Refuse a design token in a string that a shared body reads at run time: expansion writes
    /// its value into the string, and the shared body has none to write.
    fn check_tokens(&self, given: &Attr) -> Result<(), LowerError> {
        let row = std::slice::from_ref(given);
        let written = crate::motion::attrs(row, crate::theme::motion_tokens(&self.cx))
            .and_then(|rows| rows.into_iter().next())
            .or_else(|| {
                let grid = given.name.starts_with("grid-template-");
                grid.then(|| crate::values::grid_tokens(&self.cx, given))?
            });
        let Some(Expr::Str(text, _)) = written.map(|row| row.value) else {
            return Ok(());
        };
        err(
            "lower-attr-value",
            format!("`{}` takes this string at run time, because a call with `key=` keeps a component frame, and a design token has no value there. Write \"{text}\", or name the token in the component", given.name),
            given.value.span(),
        )
    }

    /// Whether `value` calls a `fn` of the app, which can return a string.
    fn calls_fn(&self, value: &Expr) -> bool {
        value
            .walk()
            .any(|e| matches!(e, Expr::Call(name, ..) if self.fns.contains_key(name.as_str())))
    }

    /// Check the styles in the body of `name`. Return the calls there that pass on a string, a
    /// `fn`'s result or a choice by the system's scheme.
    fn check_strings(
        &self,
        name: &str,
        args: &BTreeMap<String, Expr>,
        scope: &Scope,
    ) -> Result<Vec<(String, BTreeMap<String, Expr>)>, LowerError> {
        let mut calls = Vec::new();
        let Some(c) = self.components.styled.called.get(name) else {
            return Ok(calls);
        };
        let derives = derives(c);
        let given = |value: &Expr| subst_values(&subst_values(value, &derives), args);
        let starts = c.states.iter();
        let starts = starts
            .map(|s| (s.name.clone(), subst_values(&s.expr, &derives)))
            .collect();
        // The start of a state can be a string that the call supplies. A scheme read there is a
        // sample, which chooses no color later.
        let first = |value: &Expr| {
            let next = given(&subst_values(&subst_values(value, &derives), &starts));
            let lasting = given(value);
            if reads_scheme(&next) && !reads_scheme(&lasting) {
                lasting
            } else {
                next
            }
        };
        for node in Node::walk(&c.view) {
            let (tag, attrs) = match node {
                Node::Element { tag, attrs, .. } => (tag.as_str(), attrs),
                Node::WithStyle { attrs, .. } => ("", attrs),
                Node::Use { name, args, .. } => {
                    let mut inner = named(args);
                    let mut supplied = false;
                    for value in inner.values_mut() {
                        let next = first(value);
                        supplied |= !new_strings(value, &next, strings).is_empty()
                            || !new_strings(value, &next, pieces).is_empty()
                            || (reads_scheme(&next) && !reads_scheme(value))
                            || (next != *value && self.calls_fn(&next));
                        *value = next;
                    }
                    if supplied {
                        calls.push((name.clone(), inner));
                    }
                    continue;
                }
                _ => continue,
            };
            for a in attrs {
                let folded = contract_syntax::state::state_of(&a.name)
                    .filter(|(state, _)| contract_syntax::state::folded(state));
                let name = folded.map_or(a.name.as_str(), |(_, row)| row);
                let Some(target @ AttrTarget::Styles(rows)) = tags::attr(name) else {
                    continue;
                };
                let row = |value| Attr {
                    name: name.to_owned(),
                    value,
                    ..a.clone()
                };
                if folded.is_none() {
                    scheme_colour(&row(given(&a.value)), rows)?;
                }
                let next = first(&a.value);
                let motion = matches!(
                    style_syntax(&target),
                    StyleSyntax::Motion | StyleSyntax::Grid
                );
                if motion {
                    for piece in new_strings(&a.value, &next, pieces) {
                        self.check_tokens(&row(piece))?;
                    }
                }
                let strings = if motion { choices } else { strings };
                for value in new_strings(&a.value, &next, strings) {
                    let span = value.span();
                    let shapes = &self.types.shapes;
                    let given = row(value);
                    self.check_tokens(&given)?;
                    check_style_value(&self.cx, &given, rows, &Ty::String, &[], scope, shapes)
                        .map_err(|e| LowerError { span, ..e })?;
                }
                let animation = matches!(name, "animation" | "-exact-exit-animation");
                if animation && next != a.value {
                    let class = self.class_rows(attrs)?.map(|(_, rows)| rows);
                    let attrs = [attrs, class.unwrap_or_default().as_slice()].concat();
                    self.check_animation(tag, &row(next), &attrs)?;
                }
            }
        }
        Ok(calls)
    }
}

/// The strings that `of` finds in `next` and not in `written`, from which it is substituted.
fn new_strings(written: &Expr, next: &Expr, of: fn(&Expr, &mut Vec<Expr>)) -> Vec<Expr> {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    of(written, &mut before);
    of(next, &mut after);
    after.retain(|value| !before.contains(value));
    after
}
