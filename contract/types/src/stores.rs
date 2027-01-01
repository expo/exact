//! The types of a store's members (LLP 1035.005.004 D4): each store is checked whole, where it is
//! declared, and the components that read a member take its type from there.

use crate::prop_defaults::check_default;
use crate::strings::Strings;
use crate::{check_declarations, component, infer, Scope, Sink, Ty, TypeError, Types};
use crate::{Component, ComponentTypes};
use contract_syntax::stores::action;
use contract_syntax::{File, Span, TypeExpr, VisitSpans};
use std::collections::BTreeSet;
use std::sync::Arc;

/// The stores of `file` with the calls of their own actions expanded, and their types.
fn check_members(
    file: &File,
    types: &mut Types,
    sink: &mut Sink,
) -> Vec<(Component, ComponentTypes)> {
    let stores = file.stores();
    if stores.is_empty() {
        return Vec::new();
    }
    let alone = File {
        components: stores.to_vec(),
        shapes: file.shapes.clone(),
        fns: file.fns.clone(),
        ..File::default()
    };
    let (called, refused) = contract_syntax::inline::calls::expand_file(&alone);
    for e in refused {
        sink.push(TypeError::new(e.id, e.message, e.span));
    }
    // Every component that can own a store reads the router, so its members can.
    let screens = types.shapes.route_components.clone();
    let names = stores.iter().map(|c| c.name.clone());
    types.shapes.route_components.extend(names);
    let checked = (called.components.iter())
        .map(|c| (c.clone(), component::check_component(c, types, None, sink)))
        .collect();
    types.shapes.route_components = screens;
    checked
}

/// Give each component the types of the members that it reads of an injected store.
pub fn type_injects(file: &mut File) {
    if file.components.iter().all(|c| c.stores.injected.is_empty()) {
        return;
    }
    // [`check`] reports what is wrong with a declaration or a store, and checks each `t(…)`
    // against the tables, which are not read yet.
    let Ok(shapes) = check_declarations(file, Some(Arc::new(Strings::default()))) else {
        return;
    };
    let mut types = Types {
        shapes,
        components: Vec::new(),
    };
    let stores = check_members(file, &mut types, &mut Sink::default());
    for c in &mut file.components {
        for injected in &c.stores.injected {
            let Some((store, ct)) = stores.iter().find(|(s, _)| s.name == injected.store) else {
                continue;
            };
            let scope = types.component_scope(store, ct);
            for read in &injected.reads {
                let name = read.name(&injected.alias);
                let Some(param) = c.injects.iter_mut().find(|p| p.name == name) else {
                    continue;
                };
                let span = injected.span;
                let ty = if let Some(action) = action(store, read) {
                    let at = store.actions.iter().position(|a| a.name == action.name);
                    let params = at.and_then(|i| ct.actions.get(i)).into_iter().flatten();
                    // A parameter that the store leaves open takes any value.
                    let params = params.map(|ty| written(ty, span)).collect();
                    Some(TypeExpr::Action(params, span))
                } else {
                    infer(&read.value("", span), &scope, &types.shapes)
                        .ok()
                        .and_then(|ty| written(&ty, span))
                };
                if let Some(ty) = ty {
                    param.ty = Some(ty);
                }
            }
        }
    }
}

/// Check every member of every store, whether or not a component reads it, and return the types of
/// `file.stores()`. [`crate::refinements`] checks each `where` with them.
pub(crate) fn check(
    file: &File,
    types: &mut Types,
    sink: &mut Sink,
) -> Option<Vec<ComponentTypes>> {
    let before = sink.errors.len();
    let stores = check_members(file, types, sink);
    for (store, ct) in &stores {
        for (p, want) in store.props.iter().zip(&ct.props) {
            if let Some(default) = file.prop_default(&store.name, &p.name) {
                sink.keep_unit(check_default(types, store, &p.name, want, default, false));
            }
        }
    }
    if sink.errors.len() > before {
        return None;
    }
    for c in &file.components {
        for injected in &c.stores.injected {
            let Some((store, ct)) = stores.iter().find(|(s, _)| s.name == injected.store) else {
                continue;
            };
            for read in &injected.reads {
                let name = read.name(&injected.alias);
                let open = (c.injects.iter())
                    .any(|p| p.name == name && matches!(p.ty, Some(TypeExpr::Infer(_))));
                if open {
                    let scope = types.component_scope(store, ct);
                    // `operation(…)` of a mutation without `keep` has no value at all.
                    if let Err(e) = infer(&read.value("", injected.span), &scope, &types.shapes) {
                        sink.push(e);
                        continue;
                    }
                    sink.push(TypeError::new(
                        "type-cannot-infer",
                        format!(
                            "cannot infer the type of `{}.{}` from the store: declare it there",
                            injected.alias, read.member
                        ),
                        injected.span,
                    ));
                }
            }
        }
    }
    (sink.errors.len() == before).then(|| stores.into_iter().map(|(_, ct)| ct).collect())
}

/// Check the arguments of `c`'s `store` lines against the parameters of each store.
pub(crate) fn check_arguments(
    file: &File,
    c: &Component,
    scope: &Scope,
    types: &Types,
    sink: &mut Sink,
) {
    for used in &c.stores.lifted {
        let Some(store) = file.stores().iter().find(|s| s.name == used.store) else {
            continue;
        };
        for (arg, param) in used.args.iter().zip(&store.props) {
            // The check of the store refuses a parameter whose type is unknown.
            let Some(Ok(want)) = param.ty.as_ref().map(|ty| types.shapes.resolve(ty)) else {
                continue;
            };
            let got = sink.keep(infer(arg, scope, &types.shapes));
            if !crate::checks::accepts_expr(&want, arg, &got, scope, &types.shapes) {
                sink.push(TypeError::new(
                    ARGUMENT,
                    format!(
                        "`{}` of the store `{}` is `{want}`, and this passes `{got}`",
                        param.name,
                        store.declared_name()
                    ),
                    arg.span(),
                ));
            }
        }
    }
}

/// Once an argument has the wrong type, leave out the errors that it causes in the members, which
/// were checked without it, and where the store is provided.
pub(crate) fn caused_by_arguments(file: &File, errors: &mut Vec<TypeError>) {
    if !errors.iter().any(|e| e.id == ARGUMENT) {
        return;
    }
    let provided = (file.components.iter())
        .flat_map(|c| c.provider_bindings())
        .filter(|b| b.name.contains('.'))
        .map(|b| b.span);
    let mut caused: BTreeSet<Span> = provided.collect();
    for store in &mut file.stores().to_vec() {
        store.visit_spans(&mut |span| {
            caused.insert(*span);
        });
    }
    errors.retain(|e| e.id == ARGUMENT || !caused.contains(&e.span));
}

pub(crate) const ARGUMENT: &str = "type-store-argument";

/// How an author writes `ty`, where there is a way to.
pub fn written(ty: &Ty, span: Span) -> Option<TypeExpr> {
    match ty {
        Ty::Number => Some(TypeExpr::Named("number".into(), span)),
        Ty::String => Some(TypeExpr::Named("string".into(), span)),
        Ty::Bool => Some(TypeExpr::Named("bool".into(), span)),
        Ty::Unit => Some(TypeExpr::Named("unit".into(), span)),
        Ty::Record(name) | Ty::TaggedEnum(name) => Some(TypeExpr::Named(name.clone(), span)),
        Ty::List(inner) => Some(TypeExpr::List(Box::new(written(inner, span)?), span)),
        Ty::BoundedList(inner, bound) => Some(TypeExpr::BoundedList(
            Box::new(written(inner, span)?),
            std::num::NonZeroU32::new(*bound)?,
            span,
        )),
        Ty::Option(inner) => Some(TypeExpr::Option(Box::new(written(inner, span)?), span)),
        Ty::Enum(values) => Some(TypeExpr::Enum(values.clone(), span)),
        Ty::Id(name, carrier) => Some(TypeExpr::Id(name.clone(), *carrier, span)),
        _ => None,
    }
}
