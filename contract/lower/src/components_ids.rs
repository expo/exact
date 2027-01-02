//! The ids that components write and name.

use super::*;
use contract_syntax::TemplatePart;

/// The values by which `c` names an `id` that it does not write itself in the same arm or in one
/// around it, each with the names bound there.
pub(crate) fn names_elsewhere(c: &Component) -> Vec<(&Expr, Vec<&str>)> {
    let mut found = Vec::new();
    let mut arms = vec![(vec![(&c.view[..], Vec::new())], Vec::new())];
    while let Some((mut lists, mut ids)) = arms.pop() {
        let (mut refs, mut inner) = (Vec::new(), Vec::new());
        while let Some((nodes, bound)) = lists.pop() {
            for n in nodes {
                for a in attrs_of(n) {
                    if a.name == "id" {
                        ids.push(&a.value);
                    } else if ID_REFS.contains(&a.name.as_str()) {
                        refs.push((&a.value, bound.clone()));
                    }
                }
                let into = match n {
                    Node::When { .. }
                    | Node::Match { .. }
                    | Node::MatchArms { .. }
                    | Node::Each { .. } => &mut inner,
                    _ => &mut lists,
                };
                into.extend(n.scoped_child_lists().map(|(list, binds)| {
                    let mut bound = bound.clone();
                    bound.extend(binds.iter());
                    (list, bound)
                }));
            }
        }
        refs.retain(|(id, _)| !ids.iter().any(|at| contract_syntax::same::same(at, id)));
        found.append(&mut refs);
        arms.extend(inner.into_iter().map(|arm| (vec![arm], ids.clone())));
    }
    found
}

impl Around<'_> {
    /// Whether the component `name`, or the `children` of its call, can name an element of the
    /// dialog around the call or have one that the dialog names.
    pub(super) fn reads_dialog(
        &self,
        file: &File,
        name: &str,
        args: &[Attr],
        children: &[Node],
    ) -> bool {
        let tied = |name: &str, args: &[Attr]| match &self.mounted {
            None => self.tied.contains(name),
            Some(naming) => naming.get(name).is_some_and(|props| {
                !(props.as_ref())
                    .is_some_and(|p| components_empty::passes(file, name, args, p, |_| false))
            }),
        };
        let places = |a: &Attr| match &self.mounted {
            None => a.name == "id" || ID_REFS.contains(&a.name.as_str()),
            Some(_) => {
                ID_REFS.contains(&a.name.as_str())
                    && !matches!(untyped(&a.value), Expr::Str(s, _) if s.is_empty())
            }
        };
        tied(name, args)
            || Node::walk(children).any(|n| {
                attrs_of(n).any(places)
                    || matches!(n, Node::Use { name, args, .. } if tied(name, args))
            })
    }
}

/// A part of an `id` that is fixed once the props it reads are.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Text(String),
    Prop(String),
    /// An inject. Expansion replaces it with its provider's value, which can be any fixed id.
    Open,
}

/// The ids that one call writes, each with the number of elements that have it, where 2 stands
/// for any larger number. An id that depends on a state or a row is left out.
type Ids = BTreeMap<Vec<Piece>, usize>;

/// A chain of wrappers can write a new id for every path through it. Past this many ids in the
/// bodies of the app, each fixed one counts as repeated.
const MAX_IDS: usize = 1 << 16;

/// The fixed ids that occur more than once. The web publisher can give each row or page its own
/// name for such an `id` only where every call has its own elements, so a call that writes one
/// stays inline.
pub(super) struct RepeatedIds<'a> {
    written: BTreeMap<&'a str, Ids>,
    /// `None` when each fixed id counts as repeated: past [`MAX_IDS`], or beside an injected id.
    texts: Option<HashSet<String>>,
}

impl<'a> RepeatedIds<'a> {
    /// `None` when no command has a literal target. The publisher then reports an `id` that
    /// repeats in one document, whether calls share a body or not.
    pub(super) fn new(file: &'a File) -> Option<Self> {
        let targets = |name: &str, args: &[Expr]| {
            matches!(name, "focus" | "selectText" | "scrollIntoView")
                && matches!(args.first(), Some(Expr::Str(..)))
        };
        let mut actions = file.components.iter().flat_map(|c| &c.actions);
        if !actions.any(|a| contract_syntax::inline::any_command(&a.body, &targets)) {
            return None;
        }
        let mut ids = Self {
            written: BTreeMap::new(),
            texts: Some(HashSet::new()),
        };
        let mut total = 0;
        let mut redraws = BTreeSet::new();
        for c in callees_first(file) {
            let own = ids.write(file, c, &mut redraws);
            total += own.len();
            ids.written.insert(&c.name, own);
            if total > MAX_IDS {
                ids.texts = None;
                break;
            }
        }
        // The app mounts its root, and each page on its own.
        let pages = file.routes.iter().flat_map(|r| r.components());
        let mounted: BTreeSet<&str> = (pages.map(|(name, _)| name))
            .chain(file.components.first().map(|c| c.name.as_str()))
            .collect();
        let written = mounted.iter().filter_map(|name| ids.written.get(name));
        if (written.clone().flat_map(Ids::keys)).any(|id| id.contains(&Piece::Open)) {
            ids.texts = None;
        }
        let mut seen = HashSet::new();
        if let Some(texts) = &mut ids.texts {
            for own in written {
                for (text, count) in own.iter().filter_map(|(id, n)| Some((fixed(id)?, *n))) {
                    if count > 1 || !seen.insert(text) {
                        texts.insert(text.to_owned());
                    }
                }
            }
        }
        Some(ids)
    }

    /// The ids of one call of `c`, whose callees are in `written`.
    fn write(&self, file: &'a File, c: &'a Component, redraws: &mut BTreeSet<&'a str>) -> Ids {
        let slot = file.routes.as_ref().map(|r| r.slot.as_str());
        let mut own = Ids::new();
        let mut add = |id: Vec<Piece>, count: usize| {
            if !id.is_empty() {
                let total = own.entry(id).or_default();
                *total = (*total + count).min(2);
            }
        };
        let mut drawn = BTreeSet::new();
        let mut lists = vec![(&c.view[..], 1, Vec::new())];
        while let Some((nodes, times, bound)) = lists.pop() {
            for n in nodes {
                let mut inside = times;
                match n {
                    Node::Element { attrs, .. } => {
                        let id = attrs.iter().find(|a| a.name == "id");
                        if let Some(id) = id.and_then(|a| pieces(&a.value, c, &bound)) {
                            add(id, times);
                        }
                    }
                    Node::Use { name, args, .. } => {
                        for (id, count) in self.written.get(name.as_str()).into_iter().flatten() {
                            if let Some(id) = pass(file, id, name, args, c, &bound) {
                                add(id, times * count);
                            }
                        }
                        if redraws.contains(name.as_str()) {
                            inside = 2;
                        }
                    }
                    // Each screen counts once, as a page of an `outlet` does.
                    Node::Each { list, .. }
                        if slot.is_some_and(|slot| crate::routes::is_stack_list(list, slot)) =>
                    {
                        inside = 1
                    }
                    Node::Each { .. } if !n.is_keyed_use() => inside = 2,
                    Node::Children { .. } | Node::Slot { .. } => {
                        let name = match n {
                            Node::Slot { name, .. } => name.as_deref(),
                            _ => None,
                        };
                        if times > 1 || !drawn.insert(name) {
                            redraws.insert(&c.name);
                        }
                    }
                    _ => {}
                }
                lists.extend(n.scoped_child_lists().map(|(list, binds)| {
                    let mut bound = bound.clone();
                    bound.extend(binds.iter());
                    (list, inside, bound)
                }));
            }
        }
        own
    }

    fn repeats(&self, id: &[Piece]) -> bool {
        let repeated = |id| self.texts.as_ref().is_none_or(|texts| texts.contains(id));
        id.contains(&Piece::Open) || fixed(id).is_some_and(repeated)
    }

    /// Whether every call of `c` writes one of these ids.
    pub(super) fn in_body(&self, c: &Component) -> bool {
        match self.written.get(c.name.as_str()) {
            Some(own) => own.keys().any(|id| self.repeats(id)),
            None => true,
        }
    }

    /// Whether this call of `name` in `caller` writes one of these ids.
    pub(super) fn in_call(
        &self,
        file: &File,
        name: &str,
        args: &[Attr],
        caller: &Component,
        bound: &[&str],
    ) -> bool {
        (self.written.get(name).into_iter().flatten())
            .filter_map(|(id, _)| pass(file, id, name, args, caller, bound))
            .any(|id| self.repeats(&id))
    }
}

/// The components that the app calls, each after those that it calls itself.
fn callees_first(file: &File) -> Vec<&Component> {
    let by_name: BTreeMap<&str, &Component> = (file.components.iter())
        .map(|c| (c.name.as_str(), c))
        .collect();
    let (mut order, mut seen) = (Vec::new(), BTreeSet::new());
    let mut stack: Vec<_> = file.components.iter().map(|c| (c, false)).collect();
    while let Some((c, called)) = stack.pop() {
        if called {
            order.push(c);
        } else if seen.insert(c.name.as_str()) {
            stack.push((c, true));
            let callees = crate::components_frames::direct_use_targets(c);
            stack.extend(
                callees
                    .iter()
                    .filter_map(|name| Some((*by_name.get(name)?, false))),
            );
        }
    }
    order
}

fn fixed(id: &[Piece]) -> Option<&str> {
    match id {
        [Piece::Text(text)] => Some(text),
        _ => None,
    }
}

/// The `id` of an element of `c` as text and props of `c`, or `None` when it reads anything else.
/// The publisher names no copy after another expression, so those can share.
fn pieces(value: &Expr, c: &Component, bound: &[&str]) -> Option<Vec<Piece>> {
    let piece = match untyped(value) {
        Expr::Template(parts, _) => {
            return join(parts.iter().map(|part| match part {
                TemplatePart::Text(text) => Some(vec![Piece::Text(text.clone())]),
                TemplatePart::Expr(value) => pieces(value, c, bound),
            }))
        }
        Expr::Str(text, _) => Piece::Text(text.clone()),
        Expr::Number(n, _) => Piece::Text(exact_plan::bytecode::js_number(*n)),
        Expr::Ident(name, _) => {
            let injected =
                || !bound.contains(&&**name) && c.injects.iter().any(|i| i.name == *name);
            match contract_syntax::inline::visible_prop(c, name, bound) {
                Some(prop) => Piece::Prop(prop.name.clone()),
                None if injected() => Piece::Open,
                None => return None,
            }
        }
        _ => return None,
    };
    join([Some(vec![piece])].into_iter())
}

/// The `id` that a call of `name` in `caller` makes of one that `name` writes.
fn pass(
    file: &File,
    id: &[Piece],
    name: &str,
    args: &[Attr],
    caller: &Component,
    bound: &[&str],
) -> Option<Vec<Piece>> {
    join(id.iter().map(|part| {
        match part {
            Piece::Text(_) | Piece::Open => Some(vec![part.clone()]),
            Piece::Prop(prop) => match args.iter().find(|a| a.name == *prop) {
                Some(arg) => pieces(&arg.value, caller, bound),
                // A default is written outside the caller and reads none of its names.
                None => pieces(file.prop_default(name, prop)?, caller, bound)
                    .filter(|parts| parts.iter().all(|part| matches!(part, Piece::Text(_)))),
            },
        }
    }))
}

/// Adjacent texts become one and an empty one goes, so equal ids compare equal.
fn join(parts: impl Iterator<Item = Option<Vec<Piece>>>) -> Option<Vec<Piece>> {
    let mut joined = Vec::new();
    for parts in parts {
        for part in parts? {
            match (joined.last_mut(), part) {
                (Some(Piece::Text(text)), Piece::Text(more)) => text.push_str(&more),
                (_, Piece::Text(text)) if text.is_empty() => {}
                (_, part) => joined.push(part),
            }
        }
    }
    Some(joined)
}
