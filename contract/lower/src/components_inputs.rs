//! Which inputs a shared body can read without expanding its calls.

use crate::components::component_inputs;
#[cfg(test)]
use crate::components_admit::AdmissionWork;
use crate::components_frames::{bundled_family, style_prop_reads, style_results};
use contract_syntax::{Attr, Component, Expr, Node, Span, VisitSpans};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::discriminant;

/// Each candidate's style attribute, by its place and name: its component, its rows, and whether
/// it is a shorthand, whose only admission check is a colour chosen by the system's scheme.
/// The sizes that calls give an element share the place of its `style`.
type StyleRows<'a> = BTreeMap<
    (contract_syntax::Span, &'a str),
    (&'a str, &'static [exact_kernel_style::StyleId], bool),
>;

/// The design's family tokens, folded only when a shared component's font needs them.
type FamilyTokens<'f> = dyn Fn() -> &'f BTreeMap<String, Vec<String>> + 'f;

#[derive(Default)]
pub(crate) struct SharedInputs<'a> {
    pub(crate) styles: StyleRows<'a>,
    pub(crate) images: BTreeMap<Span, (&'a str, bool)>,
    pub(crate) tint_props: BTreeSet<&'a str>,
    pub(crate) hidden_prop: bool,
    /// A size reads its number through another prop, such as a field of a record.
    pub(crate) number_within: bool,
}

/// Whether AppKit decides from the caller's action to show the menu of a text in `c`.
pub(crate) fn text_menu_needs_caller(
    c: &Component,
    types: &contract_types::ComponentTypes,
    styles: &BTreeMap<&str, &[Attr]>,
) -> bool {
    let action = |ty| matches!(ty, &contract_types::Ty::Action(_));
    types.props.iter().any(action)
        && Node::walk(&c.view).any(|n| {
            let Node::Element { tag, attrs, .. } = n else {
                return false;
            };
            if tag != "text" || !attrs.iter().any(|a| a.name == "contextmenu") {
                return false;
            }
            let style = |name: &str| styles.get(name).copied();
            let Ok(class) = crate::class::rows(attrs, &style, &[]) else {
                return true;
            };
            let rows = class.as_ref().map_or(&[][..], |(_, rows)| rows.as_slice());
            attrs.iter().chain(rows).any(|row| {
                row.name == "user-select" && !matches!(&row.value, Expr::Str(s, _) if s == "none")
            })
        })
}

/// The component whose text menu costs the call at `call` its frame, with the component called.
pub(crate) fn text_menu_at<'a>(
    file: &'a contract_syntax::File,
    types: &contract_types::Types,
    call: Span,
) -> Option<(&'a Component, &'a Component)> {
    let named = |name: &str| file.components.iter().position(|c| c.name == name);
    let mut calls = file.components.iter().flat_map(|c| Node::walk(&c.view));
    let target = calls.find_map(|n| match n {
        Node::Use { name, span, .. } if *span == call => named(name),
        _ => None,
    })?;
    let styles = file.styles.iter();
    let styles = styles.map(|s| (s.name.as_str(), s.attrs.as_slice()));
    let styles: BTreeMap<_, _> = styles.collect();
    let (mut seen, mut pending) = (BTreeSet::new(), vec![target]);
    while let Some(i) = pending.pop() {
        let c = &file.components[i];
        if !seen.insert(i) {
            continue;
        }
        if text_menu_needs_caller(c, types.components.get(i)?, &styles) {
            return Some((c, &file.components[target]));
        }
        let children = crate::components_frames::direct_use_targets(c);
        pending.extend(children.into_iter().filter_map(named));
    }
    None
}

/// For a nested call the page can supply one state to every instance. A local
/// with the same spelling belongs to the body, so give the page read its own name.
pub(crate) const PAGE_STATE: &str = "@provided:";

/// A shared body has no provider stack. Keep it only when it can pass each
/// child the binding that expansion would find at every call.
pub(crate) fn nested_inputs(
    file: &contract_syntax::File,
    types: &contract_types::Types,
    expanded: &contract_syntax::Component,
    keep: &mut BTreeSet<String>,
) -> BTreeMap<Span, Vec<Attr>> {
    let components = file.components.iter().zip(&types.components).skip(1);
    let children: BTreeMap<_, _> = components
        .clone()
        .filter(|(c, _)| !c.injects.is_empty() && keep.contains(&c.name))
        .map(|(c, ct)| (c.name.as_str(), (c, &ct.props[c.props.len()..])))
        .collect();
    let mut bindings = BTreeMap::new();
    if children.is_empty() {
        return bindings;
    }

    let root = &file.components[0];
    let local: BTreeSet<_> = file
        .components
        .iter()
        .skip(1)
        .flat_map(Component::provider_bindings)
        .chain(&root.exposes)
        .map(|b| b.name.as_str())
        .collect();
    let page: BTreeMap<_, _> = root
        .provides
        .iter()
        .map(|b| (b.name.as_str(), &b.expr))
        .collect();
    // A routed page's types also cover the states that expansion puts before its own.
    let states: BTreeMap<_, _> = expanded
        .states
        .iter()
        .zip(&types.components[0].slots)
        .map(|(s, ty)| (s.name.as_str(), ty))
        .collect();

    for (parent, pt) in components {
        if !keep.contains(&parent.name) {
            continue;
        }
        // A default belongs only to its declaration. A required inject, on
        // the other hand, must have found a provider above this body.
        let required = parent
            .injects
            .iter()
            .zip(pt.props.iter().skip(parent.props.len()))
            .filter(|(p, _)| file.prop_default(&parent.name, &p.name).is_none());
        let shadowed = std::cell::LazyCell::new(|| {
            Node::walk(&parent.view)
                .flat_map(Node::scoped_child_lists)
                .flat_map(|(_, names)| names.iter())
                .collect::<BTreeSet<_>>()
        });
        for node in Node::walk(&parent.view) {
            let Node::Use { name, span, .. } = node else {
                continue;
            };
            let Some(&(child, inputs)) = children.get(name.as_str()) else {
                continue;
            };
            let mut args = Vec::new();
            for (p, ty) in child.injects.iter().zip(inputs) {
                let key = p.name.as_str();
                let value = if required.clone().any(|(q, t)| q.name == key && t == ty)
                    && !shadowed.contains(key)
                {
                    Expr::Ident(p.name.clone(), *span)
                } else if local.contains(key) {
                    break;
                } else if let Some(binding) = page.get(key) {
                    let Expr::Ident(state, at) = binding else {
                        break;
                    };
                    if states.get(state.as_str()) != Some(&ty) {
                        break;
                    }
                    Expr::Ident(format!("{PAGE_STATE}{state}"), *at)
                } else if let (Some(value), Some(ty)) = (file.filled_default(name, key), &p.ty) {
                    let at = value.span();
                    Expr::Typed(Box::new(value), ty.clone(), at)
                } else {
                    break;
                };
                args.push(Attr {
                    name: p.name.clone(),
                    value,
                    span: *span,
                    written: false,
                });
            }
            if args.len() != child.injects.len() {
                keep.remove(&parent.name);
                break;
            }
            bindings.insert(*span, args);
        }
    }
    bindings
}

/// Expansion leaves the injects of a call in a shared body unbound. Add the
/// bindings proved for the entire page.
pub(crate) fn bind_nested_inputs(
    called: &mut [Component],
    keep: &BTreeSet<String>,
    bindings: &BTreeMap<Span, Vec<Attr>>,
) {
    if bindings.is_empty() {
        return;
    }
    for c in called.iter_mut().skip(1).filter(|c| keep.contains(&c.name)) {
        let mut stack: Vec<_> = c.view.iter_mut().collect();
        while let Some(node) = stack.pop() {
            if let Node::Use { args, span, .. } = node {
                if let Some(inputs) = bindings.get(span) {
                    args.extend_from_slice(inputs);
                }
            }
            stack.extend(node.child_lists_mut().flatten());
        }
    }
}

pub(crate) fn shared_inputs<'a>(
    c: &'a Component,
    types: &contract_types::ComponentTypes,
    all: &contract_types::Types,
    file: &contract_syntax::File,
    family_tokens: &FamilyTokens<'_>,
    (keep_ids, strict): (bool, bool),
    styles: &BTreeMap<&str, &[Attr]>,
) -> Option<SharedInputs<'a>> {
    use crate::{
        tags::{self, AttrTarget},
        values::{self, PropSyntax},
    };
    use contract_types::Ty;
    if text_menu_needs_caller(c, types, styles) {
        return None;
    }
    let mut inputs = SharedInputs::default();
    let props: BTreeMap<_, _> = component_inputs(c)
        .zip(&types.props)
        .map(|(p, ty)| (p.name.as_str(), ty))
        .collect();
    let derives: BTreeMap<_, _> = c
        .derives
        .iter()
        .map(|d| (d.name.as_str(), &d.expr))
        .collect();
    // A colour shows a state's start value, so it reads what that value reads.
    let mut sources = derives.clone();
    sources.extend(c.states.iter().map(|s| (s.name.as_str(), &s.expr)));
    let scope = std::cell::OnceCell::new();
    let cx = std::cell::OnceCell::new();
    let resolved_derives = std::cell::OnceCell::new();

    for node in Node::walk(&c.view) {
        // The rows of `with style` land on elements, so they pass the same check.
        let (tag, positional, attrs): (&str, &[Expr], &[Attr]) = match node {
            Node::Element {
                tag,
                positional,
                attrs,
                ..
            } => (tag, positional, attrs),
            Node::WithStyle { attrs, .. } if strict => ("", &[], attrs),
            _ => continue,
        };
        let reads_input = |value: &Expr| value.walk().any(|e| matches!(e, Expr::Ident(..)));
        if positional.first().is_some_and(|value| {
            tags::tag(tag)
                .and_then(|tag| tag.positional)
                .is_some_and(|prop| match values::prop_syntax(tag, prop) {
                    PropSyntax::Value => false,
                    PropSyntax::Symbol if matches!(value, Expr::Ident(..)) => {
                        inputs.images.insert(node.span(), (&c.name, false));
                        false
                    }
                    PropSyntax::Symbol => !crate::components_frames::is_non_literal_symbol_expr(
                        value, &props, &derives,
                    ),
                    _ => true,
                })
                && reads_input(value)
        }) {
            return None;
        }
        for a in attrs {
            // The web publisher counts literal targets after substituting the caller's props.
            // A shared declaration would hide repeated IDs from that check.
            if keep_ids && a.name == "id" {
                return None;
            }
            if matches!(
                a.value,
                Expr::Str(..) | Expr::Number(..) | Expr::Bool(..) | Expr::None(..)
            ) {
                continue;
            }
            let name = if let Some((state, row)) = contract_syntax::state::state_of(&a.name) {
                if crate::states::literal_rows(state) && reads_input(&a.value) {
                    return None;
                }
                row
            } else {
                &a.name
            };
            let literal = tags::requires_authored_value(name)
                || matches!(name, "a11y-merge" | "-exact-safe-area-extend" | "accept")
                || (name == "type" && !contract_syntax::text_input_type(&a.value));
            if literal && reads_input(&a.value) {
                return None;
            }
            let Some(target) = tags::attr(name) else {
                continue;
            };
            let operands = || style_results(&a.value).flat_map(Expr::walk);
            match target {
                AttrTarget::Prop(prop) | AttrTarget::InvertedBoolProp(prop) => {
                    let syntax = values::prop_syntax(name, prop);
                    if syntax == PropSyntax::Value
                        || !operands().any(|e| matches!(e, Expr::Ident(..)))
                    {
                        continue;
                    }
                    match syntax {
                        PropSyntax::AriaBool => {}
                        PropSyntax::AriaWords(_, words) if values::aria_takes_bool(words) => {}
                        _ => return None,
                    }
                    // A constant derive can inline to a string that needs checking or rewriting.
                    let reads = style_prop_reads(&a.value, &derives)?;
                    if reads.is_empty()
                        || !reads
                            .iter()
                            .all(|id| matches!(props.get(id), Some(Ty::Bool)))
                    {
                        return None;
                    }
                    // Label extraction skips a literal aria-hidden=true after substitution.
                    if name == "aria-hidden" && matches!(a.value, Expr::Ident(..)) {
                        inputs.hidden_prop = true;
                    }
                    continue;
                }
                AttrTarget::Styles(_) | AttrTarget::Flex | AttrTarget::Shorthand => {}
                _ => continue,
            }
            let syntax = values::style_syntax(&target);
            let drawing =
                |tag| tag == "svg" || crate::components_frames::SVG_INNER_TAGS.contains(&tag);
            if (syntax != values::StyleSyntax::Value || !props.is_empty())
                && operands().any(|e| matches!(e, Expr::Ident(..)))
            {
                let colour =
                    matches!(&target, AttrTarget::Styles(rows) if values::scheme_colours(rows));
                let read = style_prop_reads(&a.value, if colour { &sources } else { &derives });
                if syntax != values::StyleSyntax::Value
                    && !(syntax == values::StyleSyntax::Sides
                        && read.as_ref().is_some_and(|read| {
                            crate::components_frames::is_numeric_only_sides_expr(
                                &a.value, &props, read,
                            )
                        }))
                {
                    return None;
                }
                let is_number = || {
                    let scope = scope.get_or_init(|| all.component_scope(c, types).for_probe());
                    contract_types::infer(&a.value, scope, &all.shapes) == Ok(Ty::Number)
                };
                let number_props = read.as_ref().is_some_and(|read| {
                    (!read.is_empty() || !is_number())
                        && read
                            .iter()
                            .filter_map(|name| props.get(name))
                            .all(|ty| **ty == Ty::Number)
                });
                if !number_props {
                    if is_number() {
                        let proved = matches!(&target, AttrTarget::Styles(rows) if provably_valid_numeric_style(
                            cx.get_or_init(crate::cx::LowerCx::default),
                            a,
                            name,
                            rows,
                            &props,
                            &c.states
                                .iter()
                                .zip(&types.slots)
                                .map(|(s, ty)| (s.name.as_str(), ty))
                                .collect(),
                            resolved_derives.get_or_init(|| {
                                contract_syntax::inline::resolved_derives(c)
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|(d, value)| (d.name.clone(), value))
                                    .collect()
                            }),
                            file,
                            &all.shapes,
                        ));
                        if !proved {
                            inputs.number_within = true;
                        }
                    } else if !strict && read.is_some() && !drawing(tag) {
                        // Each call checks the strings that it supplies.
                        continue;
                    } else if let (AttrTarget::Styles(rows), Some(_)) = (&target, read) {
                        let prop = crate::components_svg_tint::direct_svg_tint_prop(
                            tag, a, rows, &props, &derives,
                        )?;
                        inputs.tint_props.insert(prop);
                    } else {
                        return None;
                    }
                }
            }
            if let AttrTarget::Styles(rows) = target {
                // Inline lowering resolves the element's family, including a class's
                // family, before validating literal weights and styles.
                use exact_kernel_style::StyleId;
                if !file.fonts.is_empty()
                    && rows
                        .iter()
                        .any(|row| matches!(row, StyleId::FontWeight | StyleId::FontStyle))
                    && bundled_family(file, family_tokens(), attrs)
                {
                    return None;
                }
                inputs
                    .styles
                    .insert((a.span, a.name.as_str()), (&c.name, rows, false));
            }
            // Inline lowering checks each part of a shorthand chosen by a branch; a branch on
            // the system's scheme is refused there as it is for a longhand colour.
            if let (AttrTarget::Shorthand, Expr::Ternary(..)) = (target, &a.value) {
                let rows = crate::shorthands::rows(name);
                if values::scheme_colours(rows) {
                    inputs
                        .styles
                        .insert((a.span, a.name.as_str()), (&c.name, rows, true));
                }
            }
        }
    }
    if inputs.hidden_prop && crate::a11y_merge::needs_pass(&c.view) {
        return None;
    }
    if !inputs.tint_props.is_empty()
        && !crate::components_svg_tint::is_self_contained_svg_component(c)
    {
        return None;
    }
    Some(inputs)
}

/// Whether every value `a.value` can produce over `c`'s finite-domain props (`bool` and `enum`,
/// cartesian product <= 64) folds via [`crate::keyframes::constant_number`] to a finite number
/// accepted by [`crate::values::check_style_value`]. Any unbounded prop, non-pure expression,
/// budget overflow, or out-of-bounds arm returns `false`.
#[allow(clippy::too_many_arguments)]
fn provably_valid_numeric_style(
    cx: &crate::cx::LowerCx,
    a: &Attr,
    attr_name: &str,
    rows: &[exact_kernel_style::StyleId],
    props: &BTreeMap<&str, &contract_types::Ty>,
    state_map: &BTreeMap<&str, &contract_types::Ty>,
    resolved_derives: &BTreeMap<String, Expr>,
    file: &contract_syntax::File,
    shapes: &contract_types::Shapes,
) -> bool {
    const MAX_COMBINATIONS: usize = 64;
    let expanded = contract_syntax::inline::subst_values(&a.value, resolved_derives);
    let empty_scope = contract_types::Scope::default();
    let check_num = |n: f64| {
        let probe = Attr {
            name: attr_name.to_owned(),
            value: Expr::Number(n, a.span),
            span: a.span,
            written: a.written,
        };
        crate::values::check_style_value(
            cx,
            &probe,
            rows,
            &contract_types::Ty::Number,
            &[],
            &empty_scope,
            shapes,
        )
        .is_ok()
    };
    let mut leaves = crate::components_frames::style_results(&expanded).peekable();
    if leaves.peek().is_some()
        && leaves
            .all(|leaf| crate::keyframes::constant_number(leaf, &file.fns).is_some_and(&check_num))
    {
        return true;
    }
    let mut read_names: BTreeSet<&str> = BTreeSet::new();
    for operand in expanded.walk() {
        if let Expr::Ident(name, _) = operand {
            if props.contains_key(name.as_str()) || state_map.contains_key(name.as_str()) {
                read_names.insert(name.as_str());
            }
        }
    }
    let mut domains: Vec<(String, Vec<Expr>)> = Vec::with_capacity(read_names.len());
    let mut total: usize = 1;
    for name in read_names {
        let Some(&ty) = props.get(name).or_else(|| state_map.get(name)) else {
            return false;
        };
        let vals = match ty {
            contract_types::Ty::Bool => {
                vec![
                    Expr::Bool(false, Span::default()),
                    Expr::Bool(true, Span::default()),
                ]
            }
            contract_types::Ty::Enum(members) if !members.is_empty() => members
                .iter()
                .map(|m| Expr::Str(m.clone(), Span::default()))
                .collect(),
            _ => return false,
        };
        total = total.checked_mul(vals.len()).unwrap_or(usize::MAX);
        if total > MAX_COMBINATIONS {
            return false;
        }
        domains.push((name.to_owned(), vals));
    }
    let mut subst = BTreeMap::new();
    fn check_all(
        idx: usize,
        domains: &[(String, Vec<Expr>)],
        subst: &mut BTreeMap<String, Expr>,
        check_one: &impl Fn(&BTreeMap<String, Expr>) -> bool,
    ) -> bool {
        if idx == domains.len() {
            return check_one(subst);
        }
        let (name, vals) = &domains[idx];
        for v in vals {
            subst.insert(name.clone(), v.clone());
            let ok = check_all(idx + 1, domains, subst, check_one);
            subst.remove(name);
            if !ok {
                return false;
            }
        }
        true
    }
    check_all(0, &domains, &mut subst, &|env| {
        let concrete = contract_syntax::inline::subst_values(&expanded, env);
        let Some(n) = crate::keyframes::constant_number(&concrete, &file.fns) else {
            return false;
        };
        check_num(n)
    })
}

/// Keep literals and bare names out of the expression cache.
#[derive(PartialEq, Eq, Hash)]
enum StyleLeaf<'a> {
    Number(u64),
    String(&'a str),
    Bool(bool),
    Ident(&'a str),
}

fn normalize_lifted_idents<'a>(value: &mut Expr, lifted: &mut impl FnMut(&str) -> Option<&'a str>) {
    if let Expr::Ident(name, _) = value {
        if let Some(first) = lifted(name) {
            first.clone_into(name);
        }
    } else {
        for child in value.operands_mut() {
            normalize_lifted_idents(child, lifted);
        }
    }
}

/// Group expansions by their literals and names. Only equal expressions
/// share a check, even when different patterns fall in the same bucket.
fn style_bucket(value: &Expr) -> u64 {
    let mut hash = DefaultHasher::new();
    for e in value.walk() {
        discriminant(e).hash(&mut hash);
        match e {
            Expr::Number(n, _) => n.to_bits().hash(&mut hash),
            Expr::Bool(b, _) => b.hash(&mut hash),
            Expr::Str(s, _) | Expr::Ident(s, _) | Expr::Call(s, ..) | Expr::Member(_, s, _) => {
                s.hash(&mut hash)
            }
            Expr::Binary(op, ..) => discriminant(op).hash(&mut hash),
            Expr::Unary(op, ..) => discriminant(op).hash(&mut hash),
            _ => {}
        }
    }
    hash.finish()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StyleCheck<'a> {
    attr: &'a str,
    written: bool,
    rows: &'static [exact_kernel_style::StyleId],
    shorthand: bool,
    site: Option<Span>,
}

/// Expansion can expose a literal symbol through a chain of props, a default or
/// a template. Keep its alias rewrite and validation at the image, and the ink of
/// a symbol whose role is computed. A computed source would also retain every icon
/// in the design for a literal file path.
fn image_needs_caller(value: &Expr, icons: bool) -> bool {
    style_results(value).any(|e| match e {
        Expr::Str(s, _) => icons || s.starts_with("symbol:"),
        Expr::Template(parts, _) => {
            icons
                || crate::symbols::symbol(e)
                || crate::symbols::constant(parts).is_some_and(|s| s.starts_with("symbol:"))
        }
        Expr::Typed(inner, ..) => image_needs_caller(inner, icons),
        _ => false,
    })
}

pub(crate) fn expanded_input_refusals<'a>(
    file: &'a contract_syntax::File,
    types: &contract_types::Types,
    expanded: &contract_syntax::Expanded,
    candidates: &StyleRows<'a>,
    mut images: BTreeMap<Span, (&'a str, bool)>,
    folding: impl FnOnce() -> Option<&'a exact_forma::Folding>,
    #[cfg(test)] work: &mut AdmissionWork,
) -> BTreeSet<&'a str> {
    let mut refused = BTreeSet::new();
    if candidates.is_empty() && images.is_empty() {
        return refused;
    }
    #[cfg(test)]
    {
        work.walks += 1;
    }
    // Lowering declares these with the design, after admission: bind this file's own
    // profiles, axes and tokens, never what an earlier compile on this thread left.
    let _profiles = crate::color_profile::lint_scope(file);
    let mut cx = crate::cx::LowerCx::default();
    crate::theme::bind_axes(&mut cx, file);
    let folding = folding();
    let icons = folding.is_some_and(|f| !f.icons.is_empty());
    let (_theme, _) = crate::theme::lint_scope_folded(&mut cx, file, folding);
    let root = &expanded.root;
    let scope = types
        .component_scope(root, &types.components[0])
        .for_probe();
    // Use one representative name per typed declaration. A view binder or
    // another component's declaration can have the same written name.
    let has_lifted = crate::components_frames::has_lifted(expanded);
    let mut first_names = HashMap::new();
    let mut lifted = |name: &str| {
        use contract_types::Ref;
        if !has_lifted || !name.contains('#') {
            return None;
        }
        let (binding, ty) = scope.lookup(name)?;
        let (name, span) = match binding {
            Ref::Slot(i) => {
                let state = &root.states[i as usize];
                (&state.name, state.span)
            }
            Ref::Resource(i) => {
                let resource = &root.resources[i as usize];
                (&resource.name, resource.span)
            }
            Ref::Mutation(i) => {
                let mutation = &root.mutations[i as usize];
                (&mutation.name, mutation.span)
            }
            _ => return None,
        };
        let (first, first_ty) = first_names.entry(span).or_insert((name, ty));
        (*first_ty == ty).then_some(first.as_str())
    };
    let mut leaves = HashMap::new();
    let mut expressions: HashMap<(StyleCheck, u64), Vec<(Expr, bool)>> = HashMap::new();
    for node in Node::walk(&root.view) {
        #[cfg(test)]
        {
            work.nodes += 1;
        }
        if let Node::Element {
            positional, span, ..
        } = node
        {
            if let Some((name, seen)) = images.get_mut(span) {
                *seen = true;
                if positional
                    .first()
                    .is_some_and(|value| image_needs_caller(value, icons))
                {
                    refused.insert(*name);
                }
            }
        }
        let (Node::Element { attrs, .. } | Node::WithStyle { attrs, .. }) = node else {
            continue;
        };
        for a in attrs {
            let attr = a.name.as_str();
            let Some(&(name, rows, shorthand)) = candidates.get(&(a.span, attr)) else {
                continue;
            };
            if refused.contains(name) {
                continue;
            }
            let leaf = match &a.value {
                Expr::Number(n, _) => Some(StyleLeaf::Number(n.to_bits())),
                Expr::Str(s, _) => Some(StyleLeaf::String(s)),
                Expr::Bool(b, _) => Some(StyleLeaf::Bool(*b)),
                Expr::Ident(id, _) => Some(StyleLeaf::Ident(lifted(id).unwrap_or(id))),
                _ => None,
            };
            let key = StyleCheck {
                attr,
                written: a.written,
                rows,
                shorthand,
                site: (!types.shapes.site_independent(&a.value)).then_some(a.span),
            };
            let check = || {
                #[cfg(test)]
                {
                    work.style_checks += 1;
                }
                if shorthand {
                    return crate::values::scheme_colour(a, rows).is_err();
                }
                let ty = contract_types::infer(&a.value, &scope, &types.shapes)
                    .unwrap_or(contract_types::Ty::Unknown);
                crate::values::check_style_value(&cx, a, rows, &ty, &[], &scope, &types.shapes)
                    .is_err()
            };
            // An invalid value keeps every component that uses it inline for diagnostics.
            let fails = if let Some(leaf) = leaf {
                *leaves.entry((key, leaf)).or_insert_with(check)
            } else {
                let mut value = a.value.clone();
                value.visit_spans(&mut |span| *span = Span::default());
                if has_lifted {
                    normalize_lifted_idents(&mut value, &mut lifted);
                }
                let seen = expressions.entry((key, style_bucket(&value))).or_default();
                #[cfg(test)]
                {
                    work.style_probes += seen.len();
                }
                let cached = seen
                    .iter()
                    .find(|(other, _)| *other == value)
                    .map(|(_, fails)| *fails);
                let fails = cached.unwrap_or_else(check);
                if cached.is_none() {
                    seen.push((value, fails));
                }
                fails
            };
            if fails {
                refused.insert(name);
            }
        }
    }
    for (name, seen) in images.into_values() {
        if !seen {
            refused.insert(name);
        }
    }
    refused
}
