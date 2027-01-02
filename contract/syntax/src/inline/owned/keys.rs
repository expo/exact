//! Calls that need an instance of their own. A read in an arm can follow state of that arm only
//! in a call with a key, whose row both belong to. The compiler gives such a call its key.
use super::*;
use crate::Span;
use std::borrow::Cow;

/// The refusal of a call that needs a key. [`or_shared`] gives it one, so it is never shown.
const NEEDS_KEY: &str = "check-call-key";

/// What a compile returns when it refuses a file.
pub trait Refusal {
    /// Whether one of its errors is `id`.
    fn names(&self, id: &str) -> bool;

    /// Add where its errors `id` stand to `at`.
    fn places(&self, id: &str, at: &mut Vec<Span>);
}

impl<E: Refusal> Refusal for Vec<E> {
    fn names(&self, id: &str) -> bool {
        self.iter().any(|e| e.names(id))
    }

    fn places(&self, id: &str, at: &mut Vec<Span>) {
        self.iter().for_each(|e| e.places(id, at));
    }
}

/// Run `compile` on `file`. If that is refused for a call that needs a key, give it one and
/// compile again. If it is refused otherwise, share every retained call and return what
/// `compile` says then. So a file is never refused because [`expand_prepared`] inlined
/// some of its calls. A page with too many copies has them in both, so it is compiled once.
pub fn or_shared<T, E: Refusal>(
    file: &File,
    mut compile: impl FnMut(&File) -> Result<T, E>,
) -> Result<T, E> {
    let mut file = Cow::Borrowed(file);
    loop {
        let result = compile(&file);
        let Some(error) = result.as_ref().err().filter(|_| file.excess().is_none()) else {
            return result;
        };
        if let Some(keyed) = with_keys(&file, error) {
            file = Cow::Owned(keyed);
            continue;
        }
        let shared = file.vnext().is_some_and(|v| v.share_all_calls);
        if shared || error.names(COPIES) || !inlines_shared_calls(&file) {
            return result;
        }
        file.to_mut().names.vnext_mut().share_all_calls = true;
    }
}

/// What `expand` makes of `file` once each call that needs a key has one, for a pass that reads
/// the view of a file outside its compile.
pub fn expand_with_keys(
    file: &File,
    expand: impl Fn(&File) -> (Expanded, Vec<SyntaxError>),
) -> (Expanded, Vec<SyntaxError>) {
    let mut file = Cow::Borrowed(file);
    loop {
        let expanded = expand(&file);
        match with_keys(&file, &expanded.1) {
            Some(keyed) => file = Cow::Owned(keyed),
            None => return expanded,
        }
    }
}

impl Refusal for SyntaxError {
    fn names(&self, id: &str) -> bool {
        self.id == id
    }

    fn places(&self, id: &str, at: &mut Vec<Span>) {
        at.extend(self.names(id).then_some(self.span));
    }
}

/// `file` with a key on each call that `error` says needs one, or `None` if it names none.
fn with_keys(file: &File, error: &impl Refusal) -> Option<File> {
    let mut calls = Vec::new();
    error.places(NEEDS_KEY, &mut calls);
    if calls.is_empty() {
        return None;
    }
    let mut file = file.clone();
    let before = calls.len();
    for c in &mut file.components {
        if Node::walk(&c.view).any(|n| calls.contains(&n.span())) {
            key_calls(&mut c.view, &mut calls);
        }
    }
    (calls.len() < before).then_some(file)
}

/// Put each call at one of `calls` into the region of a key, as the parser does for a written
/// one, and take it from `calls`.
fn key_calls(nodes: &mut [Node], calls: &mut Vec<Span>) {
    for node in nodes {
        if !node.is_keyed_use() {
            for list in node.child_lists_mut() {
                key_calls(list, calls);
            }
        } else if let Node::Each { body, .. } = node {
            for list in body.iter_mut().flat_map(Node::child_lists_mut) {
                key_calls(list, calls);
            }
            continue;
        }
        let span = node.span();
        if !matches!(node, Node::Use { .. }) || !calls.contains(&span) {
            continue;
        }
        calls.retain(|call| *call != span);
        let call = std::mem::replace(node, Node::Empty(span));
        *node = Node::keyed_use(call, Expr::Bool(true, span));
    }
}

/// Whether [`or_shared`] can give a call of `file` a key and so compile it again.
pub fn keys_calls(file: &File) -> bool {
    let children = file.components.iter().skip(1);
    children
        .flat_map(|c| &c.resources)
        .any(|r| !reads_device(r))
}

impl Gate {
    /// What shows the arm, if that is one condition.
    pub(super) fn condition(&self) -> Option<&Expr> {
        match self {
            Gate::Shown(condition) => Some(condition),
            Gate::Option(condition) => condition.as_ref(),
            _ => None,
        }
    }
}

impl Ctx<'_> {
    /// The arm of the one keyed call around this site, if every other arm is a condition.
    pub(in crate::inline) fn keyed_arm(&self) -> Option<usize> {
        let keyed = |g: &Gate| matches!(g, Gate::Keyed);
        let at = self.gates.iter().position(keyed)?;
        let mut others = self.gates.iter().enumerate().filter(|(i, _)| *i != at);
        others.all(|(_, g)| g.condition().is_some()).then_some(at)
    }

    /// Whether a call with this `key` mounts and unmounts with the keyed call around it, so that
    /// its reads can have the row of that one.
    pub(super) fn repeats_mount(&self, key: &Expr, call: &[Node]) -> bool {
        matches!(key, Expr::Str(..) | Expr::Number(..) | Expr::Bool(..))
            && self.keyed_arm().is_some()
            && self.reaches_read(call)
    }

    /// Why `resource` of the component `c`, called at `span`, cannot follow `reads`, which the
    /// root cannot read: the diagnostic, its message and the call where it stands.
    pub(super) fn framed_input(
        &self,
        c: &Component,
        resource: &str,
        reads: Vec<String>,
        span: Span,
    ) -> Option<(&'static str, String, Span)> {
        const STATE: &str = "syntax-child-request-state";
        let here = self.instances.len() - 1;
        let number = self.instances[here].number;
        let owner = |read: &String| {
            let mut states = self.extra_states.iter();
            (states.find(|(b, ..)| b.name == *read))
                .map(|&(.., instance)| instance as usize)
                .or_else(|| {
                    let own = |s: &Binding| lifted(&s.name, number) == *read;
                    c.states.iter().any(own).then_some(here)
                })
        };
        // What is no state has the order `None`, which is the lowest. No key helps such a read.
        let read = reads.iter().min_by_key(|read| owner(read))?;
        let shown = read.split('#').next().unwrap_or(read);
        let name = c.declared_name();
        let what = format!("`{name}`'s resource `{resource}` reads `{shown}`");
        let Some(mut call) = owner(read) else {
            return Some((STATE, format!("{what}, which an arm around this call owns or binds and the root cannot read. Pass `{name}` a value from outside the arm, or ask in a component outside it and pass the answer."), span));
        };
        let site = |at: usize| self.sites_of_calls.get(at).copied();
        let called = |at: usize| {
            let name = &self.instances[at].component;
            let c = self.file.components.iter().find(|c| c.name == *name);
            c.map_or(name.as_str(), |c| c.declared_name())
        };
        // A key around this site cannot own the state of a component further out.
        let keyed = self.keyed_arm().filter(|&at| {
            let outer = &self.arms[..at];
            site(call).is_none_or(|owner| !outer.contains(&owner))
        });
        if let Some(at) = keyed {
            let whole = self.sites_of_calls.iter().position(|o| *o == self.arms[at]);
            let whole = whole.map_or(name, called);
            let owner = called(call);
            return Some((STATE, format!("{what}, a state of `{owner}`, which a condition inside `{whole}` shows. A read can follow only state that lasts as long as `{whole}`. Declare `{shown}` in `{whole}` and pass it to `{name}` as a prop."), span));
        }
        if self.keyed_arm().is_none() && self.gates.iter().any(|g| g.condition().is_none()) {
            return Some((STATE, format!("{what}, a state that starts in each row, which the root cannot read. Pass `{name}` a value of the row's item or of the root, or ask in the root and pass the answer."), span));
        }
        // The outermost call in the arm holds the state and every read of it.
        while let Some(parent) = self.instances[call].parent.map(|p| p as usize) {
            if parent == 0 || site(parent) != site(call) {
                break;
            }
            call = parent;
        }
        let why = format!(
            "{what}, which starts again each time this arm shows. Add `key=` to this call of `{}`.",
            called(call)
        );
        Some((NEEDS_KEY, why, self.instances[call].call))
    }
}
