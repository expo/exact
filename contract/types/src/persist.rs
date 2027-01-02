//! `state … persist` (LLP 1116 D5): which states a launch may keep.
//!
//! A persisted state is a small value the host keeps across launches: a number,
//! string (an enum's included) or bool, a record of values it may keep, or an
//! option or list of those. Only the root's may: a child's state lives as long
//! as its instance. Everything else is refused here, each refusal naming its
//! repair.

use crate::{Shapes, Sink, Ty, TypeError, Types};
use contract_syntax::{Binding, Component, Expanded, File, Owner, Persist};

/// The first type inside `t` that a launch cannot keep, with the field that holds it.
fn unkept<'a>(
    shapes: &'a Shapes,
    t: &'a Ty,
    field: Option<String>,
) -> Option<(&'a Ty, Option<String>)> {
    match t {
        Ty::Number | Ty::String | Ty::Enum(_) | Ty::Id(..) | Ty::Bool => None,
        // `type-cannot-infer` already refuses a type nothing completes.
        Ty::Unknown => None,
        Ty::Option(e) | Ty::List(e) | Ty::BoundedList(e, _) => unkept(shapes, e, field),
        Ty::Record(shape) => shapes
            .map
            .get(shape)?
            .iter()
            .find_map(|(name, t)| unkept(shapes, t, Some(format!("{shape}.{name}")))),
        Ty::Unit | Ty::Action(_) | Ty::TaggedEnum(_) => Some((t, field)),
    }
}

/// Why a state of type `t` cannot be persisted, or `None` when it can.
fn refusal(state: &str, t: &Ty, shapes: &Shapes) -> Option<String> {
    let (t, field) = unkept(shapes, t, None)?;
    let at = match field {
        Some(field) => format!("`{state}` holds `{field}`, which is"),
        None => format!("`{state}` holds"),
    };
    Some(match t {
        Ty::Action(_) => format!(
            "{at} an action, which is code, not a value a launch can keep: persist \
             the setting that chooses it (a string or a number) and pick the action from that"
        ),
        Ty::Unit => format!("{at} `unit`: there is nothing to keep"),
        t => format!(
            "{at} the enum `{t}`, and a launch could not tell a kept case that the app no \
             longer declares: hold the case as a string with a fixed set of values, such as \
             `enum<\"low\", \"high\">`"
        ),
    })
}

/// Refuse every `persist` that is not a root state of a type a launch can
/// keep.
pub(crate) fn check(file: &File, types: &Types, expanded: &Expanded, sink: &mut Sink) {
    let root = &file.components[0].name;
    for child in file.components.iter().skip(1) {
        for p in &child.persist {
            if p.name.contains('.') {
                let word = if p.restore { "restore" } else { "persist" };
                sink.push(TypeError::new(
                    "type-persist-child",
                    file.misplaced(
                        child,
                        &p.name,
                        format!(
                            "`{}` says `{word}`, which only state of the root `{root}` can.",
                            p.name
                        ),
                        "",
                    ),
                    p.span,
                ));
                continue;
            }
            if p.restore {
                sink.push(TypeError::new(
                    "type-persist-child",
                    format!(
                        "Move `{}` to the root component `{root}` to use `restore`.",
                        p.name
                    ),
                    p.span,
                ));
                continue;
            }
            sink.push(TypeError::new(
                "type-persist-child",
                format!(
                    "only root state can use `persist`. Move `state {name} = … persist` to \
                     `{root}` and pass it as a prop. To share edits, pair a value prop and \
                     its setter in `{child}` with `bind shown = setShown` and call \
                     `{child}(bind={name})`",
                    child = child.name,
                    name = p.name,
                ),
                p.span,
            ));
        }
    }
    saved_apart(file, &expanded.root, sink);
    let Some(ct) = types.components.first() else {
        return;
    };
    for p in &expanded.root.persist {
        let slot = expanded
            .root
            .states
            .iter()
            .zip(&expanded.owners)
            .position(|(s, o)| s.name == p.name && *o == Owner::Root);
        if let Some(t) = slot.and_then(|i| ct.slots.get(i)) {
            check_type(p, t, &types.shapes, sink);
        }
    }
}

/// Refuse a `key` that is also the name of another member. A saved value has one owner, and
/// `web_settings`, tests and logs know the state by its key.
fn saved_apart(file: &File, root: &Component, sink: &mut Sink) {
    for (i, p) in root.persist.iter().enumerate() {
        let Some(key) = &p.key else { continue };
        let refused = |why: String| TypeError::new("type-persist-key", why, p.span);
        let same = |other: &&Persist| other.name != p.name && root.saved_name(&other.name) == key;
        if let Some(other) = root.persist.iter().find(same) {
            // Two states with one `key` are refused once, at the second.
            if other.key.is_some() && !root.persist[..i].iter().any(|q| q.name == other.name) {
                continue;
            }
            let remedy = match other.span == p.span {
                true => "A store whose state has a `key` can be made once. Remove the `key`, or declare another store for the second instance",
                false => "Give each state a `key` of its own",
            };
            sink.push(refused(format!(
                "`{}` and `{}` would share the saved value `{key}`. {remedy}",
                p.name, other.name
            )));
            continue;
        }
        // Expansion adds the route table to the root's states.
        let routes = file.routes.iter().map(|r| &r.slot).collect();
        let kinds = [
            ("route table", routes),
            ("state", names(&root.states)),
            ("derive", names(&root.derives)),
            ("resource", root.resources.iter().map(|r| &r.name).collect()),
            ("mutation", root.mutations.iter().map(|m| &m.name).collect()),
        ];
        let kept = |name: &String| root.persist.iter().any(|p| p.name == *name);
        let taken = kinds
            .iter()
            .find(|(_, names)| (names.iter()).any(|name| *name == key && !kept(name)));
        if let Some((kind, _)) = taken {
            sink.push(refused(format!(
                "`{}` is saved as `{key}`, which is also the name of a {kind}, and tests and logs \
                 know both by that name. Rename the {kind}",
                p.name
            )));
        }
    }
}

fn names(bindings: &[Binding]) -> Vec<&String> {
    bindings.iter().map(|b| &b.name).collect()
}

/// Refuse the kept state `p` if a launch cannot keep its type `t`.
pub(crate) fn check_type(p: &Persist, t: &Ty, shapes: &Shapes, sink: &mut Sink) {
    if p.restore {
        let scalar = match t {
            Ty::Option(e) | Ty::List(e) | Ty::BoundedList(e, _) => e.as_ref(),
            _ => t,
        };
        if !matches!(
            scalar,
            Ty::Number | Ty::String | Ty::Enum(_) | Ty::Id(..) | Ty::Bool
        ) {
            sink.push(TypeError::new(
                "type-persist-type",
                format!(
                    "Use `restore` on a scalar, optional scalar or list of scalars. \
                     Keep `{}` as ordinary state.",
                    p.name
                ),
                p.span,
            ));
        }
    } else if let Some(message) = refusal(&p.name, t, shapes) {
        sink.push(TypeError::new("type-persist-type", message, p.span));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_values_and_records_of_them_are_kept_and_the_rest_name_a_repair() {
        let b = |t: Ty| Box::new(t);
        let record = |name: &str| Ty::Record(name.into());
        let mut shapes = Shapes::default();
        for (name, field) in [
            ("Cell", Ty::Option(b(Ty::Number))),
            ("Game", Ty::BoundedList(b(record("Cell")), 9)),
            ("Row", Ty::Action(None)),
            ("Table", Ty::List(b(record("Row")))),
            ("Mood", Ty::Option(b(Ty::TaggedEnum("Level".into())))),
        ] {
            shapes.map.insert(name.into(), vec![("held".into(), field)]);
        }
        for t in [
            Ty::Number,
            Ty::Option(b(Ty::Number)),
            Ty::List(b(Ty::List(b(Ty::String)))),
            record("Game"),
            Ty::List(b(record("Game"))),
            Ty::Option(b(Ty::Unknown)),
        ] {
            assert_eq!(refusal("s", &t, &shapes), None, "{t}");
        }
        for (t, says) in [
            (Ty::Action(None), "`s` holds an action"),
            (Ty::List(b(Ty::Unit)), "nothing to keep"),
            (Ty::TaggedEnum("Level".into()), "`s` holds the enum `Level`"),
            (record("Table"), "`s` holds `Row.held`, which is an action"),
            (record("Mood"), "`Mood.held`, which is the enum `Level`"),
        ] {
            let why = refusal("s", &t, &shapes).expect("refused");
            assert!(why.contains(says), "{t}: {why}");
        }
    }
}
