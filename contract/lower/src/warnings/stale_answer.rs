//! `lower-stale-answer`: a resource that is asked again with other arguments
//! reads its last answer until the new one arrives, and for good if the new
//! request fails. Shown, that is a page a moment behind. Written, sent, edited
//! or asked with, it is one record's data under another's name.
//!
//! Only those uses are named, one for each resource, and only of a declared
//! `source`, which can be slow or fail. A read is quiet when what stands around
//! it tests the answer: `current(x)`, `x is Ok`, `match x`, `pending(x)` with
//! `failed(x)`, or a comparison of the answer with a value that changes. A test
//! counts whichever way it is written and wherever it is declared, so the check
//! misses some uses instead of naming a guarded one.

use super::launch::authored;
use crate::LowerError;
use contract_syntax::inline::routes::collect_expr_idents;
use contract_syntax::{
    Action, Attr, BinOp, Component, Expr, File, FnDecl, Node, ResourceDecl, Span, Stmt, Task,
    TaskKind, TypeExpr,
};
use contract_types::Checked;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

/// The tests of the answer around a read.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Tests {
    current: bool,
    pending: bool,
    failed: bool,
}

impl Tests {
    const CURRENT: Tests = Tests {
        current: true,
        pending: false,
        failed: false,
    };

    fn and(self, other: Tests) -> Tests {
        Tests {
            current: self.current || other.current,
            pending: self.pending || other.pending,
            failed: self.failed || other.failed,
        }
    }

    fn pass(self) -> bool {
        self.current || self.pending && self.failed
    }
}

/// An untested read of the answer.
#[derive(Clone)]
struct Read {
    span: Span,
    /// The derive or local it goes through.
    via: Option<String>,
    /// It is a row of the answer that the view drew.
    row: bool,
}

#[derive(Clone)]
struct Local {
    name: String,
    read: Option<Read>,
    tests: Tests,
    names: Names,
    /// One row of a list, which says nothing about the list's own identity.
    row: bool,
    /// The action that a component's prop holds.
    action: Option<String>,
}

/// What starts an action.
struct Site<'a> {
    tests: Tests,
    params: Vec<Local>,
    task: Option<&'a Task>,
}

/// The worst use comes first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Use {
    Written,
    Edited,
    Asked,
}

type Found = Option<(Use, Span, String)>;

/// One resource and the root that reads it.
struct Answer<'a> {
    root: &'a Component,
    file: &'a File,
    derives: &'a BTreeMap<&'a str, &'a Expr>,
    resource: &'a ResourceDecl,
    /// What the arguments read.
    inputs: Names,
    read: RefCell<BTreeMap<(&'a str, Tests), Option<Read>>>,
    tests: RefCell<BTreeMap<&'a str, Tests>>,
}

pub(super) fn check(checked: &Checked<'_>, out: &mut Vec<LowerError>) {
    let (file, root) = (checked.file, &checked.expanded.root);
    let declared = |r: &ResourceDecl| file.sources.iter().any(|s| s.name == r.source);
    // A list's requests and a page sequence start again for new arguments.
    let asked = |r: &&ResourceDecl| r.each.is_none() && r.pages.is_none() && declared(r);
    let mut resources = root.resources.iter().filter(asked).peekable();
    if resources.peek().is_none() {
        return;
    }
    let derives = (root.derives.iter())
        .map(|d| (d.name.as_str(), &d.expr))
        .collect();
    let tasks: Vec<&Task> = root
        .tasks
        .iter()
        .chain(&checked.expanded.framed_tasks)
        .collect();
    let moving = moving(root, file, &tasks);
    let mut said = BTreeSet::new();
    for resource in resources {
        let mut answer = Answer {
            root,
            file,
            derives: &derives,
            resource,
            inputs: Names::new(),
            read: RefCell::default(),
            tests: RefCell::default(),
        };
        let args = &resource.args[..resource.identity.unwrap_or(resource.args.len())];
        answer.inputs = args.iter().flat_map(|a| answer.names(a, &[])).collect();
        // Name what a person picks, such as an id, before the session's scope or token.
        let picked = answer.picked();
        let changing = |of: &Names| args.iter().find_map(|a| answer.changing(a, of));
        let Some(argument) = changing(&(&picked & &moving)).or_else(|| changing(&moving)) else {
            continue;
        };
        let mut found: Found = None;
        let mut keep = |new: (Use, Span, String)| {
            if found.as_ref().is_none_or(|old| new.0 < old.0) {
                found = Some(new);
            }
        };
        answer.requests(&declared, &mut keep);
        let mut sites = BTreeMap::new();
        answer.view(
            &root.view,
            Tests::default(),
            &mut Vec::new(),
            &mut sites,
            &mut keep,
        );
        answer.starts(&tasks, &mut sites);
        answer.actions(&sites, &picked, &mut keep);
        let Some((_, span, harm)) = found else {
            continue;
        };
        if said.insert(resource.span) {
            let name = authored(&resource.name);
            out.push(LowerError {
                id: "lower-stale-answer",
                message: format!(
                    "when `{argument}` changes, `{name}` still reads the answer for the earlier `{argument}` until the new one arrives, and for good if that request fails. {harm}"
                ),
                span,
            });
        }
    }
}

/// The names whose value the app changes: the router, a mutation's answer, a
/// state that an action assigns, and a resource. What only the clock or the
/// host's own facts move is left out.
fn moving(root: &Component, file: &File, tasks: &[&Task]) -> Names {
    let host = |r: &ResourceDecl| r.source.starts_with("exact") && r.source != "exactAccount";
    let mut moving: Names = file.routes.iter().map(|r| r.slot.clone()).collect();
    moving.extend(root.mutations.iter().map(|m| m.name.clone()));
    moving.extend(
        (root.resources.iter())
            .filter(|r| !host(r))
            .map(|r| r.name.clone()),
    );
    let mut handled = Names::new();
    for node in Node::walk(&root.view) {
        for value in node.exprs() {
            handled.extend(called(value).map(|(name, _)| name.to_owned()));
        }
    }
    let then = root.mutations.iter().flat_map(|m| m.continuations());
    handled.extend(then.map(|(name, _)| name.clone()));
    for action in &root.actions {
        let timer = !handled.contains(&action.name)
            && tasks
                .iter()
                .any(|t| t.timer.1 == action.name && t.kind != TaskKind::Change);
        assigned(&action.body, &mut |target, expr| {
            let clock = expr.walk().any(
                |e| matches!(e, Expr::Call(name, args, _) if name == "performanceNow" && args.is_empty()),
            );
            if !timer && !clock {
                moving.insert(target.to_owned());
            }
        });
    }
    moving
}

fn assigned<'a>(body: &'a [Stmt], visit: &mut impl FnMut(&'a str, &'a Expr)) {
    for s in body {
        match s {
            Stmt::Assign { target, expr, .. } => visit(target, expr),
            Stmt::If {
                then, otherwise, ..
            } => {
                assigned(then, visit);
                assigned(otherwise, visit);
            }
            Stmt::Match { some, none, .. } => {
                assigned(&some.1, visit);
                assigned(none, visit);
            }
            Stmt::MatchArms { arms, .. } => arms.iter().for_each(|a| assigned(&a.body, visit)),
            Stmt::Call { body, .. } => assigned(body, visit),
            _ => {}
        }
    }
}

/// The action a handler names, and what it passes.
fn called(handler: &Expr) -> Option<(&str, &[Expr])> {
    match handler {
        Expr::Ident(name, _) => Some((name, &[])),
        Expr::Call(name, args, _) => Some((name, args)),
        _ => None,
    }
}

fn status(name: &str) -> bool {
    matches!(name, "current" | "pending" | "failed" | "failure")
        || contract_types::page_status(name).is_some()
}

/// A built-in call that says something about its list or text without passing it on.
fn decides(name: &str) -> bool {
    matches!(
        name,
        "includes" | "startsWith" | "endsWith" | "some" | "every" | "indexOf"
    )
}

fn compares(op: BinOp) -> bool {
    use BinOp::*;
    matches!(op, Eq | Ne | Lt | Le | Gt | Ge | And | Or)
}

fn attr<'a>(attrs: &'a [Attr], name: &str) -> Option<&'a Expr> {
    attrs.iter().find(|a| a.name == name).map(|a| &a.value)
}

impl<'a> Answer<'a> {
    /// The first name in `arg` whose value the app changes.
    fn changing(&self, arg: &Expr, moving: &Names) -> Option<String> {
        arg.walk().find_map(|e| match e {
            Expr::Ident(name, _) => (self.names(e, &[]).iter().any(|n| moving.contains(n)))
                .then(|| authored(name).to_owned()),
            _ => None,
        })
    }

    /// The states, resources and other names that `e` reads, through derives and locals.
    fn names(&self, e: &Expr, locals: &[Local]) -> Names {
        let mut free = Names::new();
        collect_expr_idents(e, &mut Names::new(), &mut free);
        let mut names = Names::new();
        let mut seen = Names::new();
        let mut pending = Vec::new();
        for name in free {
            match locals.iter().rfind(|l| l.name == name) {
                Some(local) => names.extend(local.names.iter().cloned()),
                None => pending.push(name),
            }
        }
        while let Some(name) = pending.pop() {
            let Some(derive) = self.derives.get(name.as_str()) else {
                names.insert(name);
                continue;
            };
            if seen.insert(name) {
                let mut free = Names::new();
                collect_expr_idents(derive, &mut Names::new(), &mut free);
                pending.extend(free);
            }
        }
        names
    }

    /// `e` reads the answer itself, not one of its rows.
    fn reads(&self, e: &Expr, locals: &[Local]) -> bool {
        let whole: Vec<Local> = (locals.iter())
            .map(|l| Local {
                names: if l.row { Names::new() } else { l.names.clone() },
                ..l.clone()
            })
            .collect();
        self.names(e, &whole).contains(&self.resource.name)
    }

    fn function(&self, name: &str) -> Option<&'a FnDecl> {
        self.file.fns.iter().find(|f| f.name == name)
    }

    /// `e` is this resource, not a local of its name.
    fn is_answer(&self, e: &Expr, locals: &[Local]) -> bool {
        matches!(e, Expr::Ident(name, _) if *name == self.resource.name && !locals.iter().any(|l| l.name == *name))
    }

    /// The action that `handler` starts, also through a prop, and what it passes.
    fn started<'h>(&self, handler: &'h Expr, locals: &[Local]) -> Option<(&'a Action, &'h [Expr])> {
        let (name, args) = called(handler)?;
        let prop = locals.iter().rfind(|l| l.name == name);
        let name = prop.map_or(Some(name), |l| l.action.as_deref())?;
        let action = self.root.actions.iter().find(|a| a.name == name)?;
        Some((action, args))
    }

    /// The props and derives of `component` where it is used with `args`.
    fn props(
        &self,
        component: &Component,
        args: &[Attr],
        locals: &[Local],
        tests: Tests,
    ) -> Vec<Local> {
        let own = (component.props.iter().map(|p| &p.name))
            .chain(component.derives.iter().map(|d| &d.name))
            .chain(component.states.iter().map(|s| &s.name));
        // A name of the component is never one of the root's, whatever it holds.
        let own = own.map(String::as_str);
        let mut inner = self.bind(own, None, &[], tests, false);
        for prop in &component.props {
            let Some(value) = attr(args, &prop.name) else {
                continue;
            };
            let name = [prop.name.as_str()].into_iter();
            let mut bound = self.bind(name, Some(value), locals, tests, false);
            for local in &mut bound {
                local.action = self.started(value, locals).map(|(a, _)| a.name.clone());
            }
            inner.extend(bound);
        }
        for derive in &component.derives {
            let name = [derive.name.as_str()].into_iter();
            let bound = self.bind(name, Some(&derive.expr), &inner, tests, false);
            inner.extend(bound);
        }
        inner
    }

    /// `names` bound to `value`, or to something unknown.
    fn bind<'n>(
        &self,
        names: impl Iterator<Item = &'n str>,
        value: Option<&Expr>,
        locals: &[Local],
        tests: Tests,
        row: bool,
    ) -> Vec<Local> {
        let mut read = value.and_then(|v| self.read(v, locals, tests));
        if let Some(read) = &mut read {
            read.row |= row;
        }
        let tests = value.map_or(Tests::default(), |v| self.tests(v, locals));
        let reads = value.map_or(Names::new(), |v| self.names(v, locals));
        names
            .map(|name| Local {
                name: name.to_owned(),
                read: read.clone(),
                tests,
                names: reads.clone(),
                row,
                action: None,
            })
            .collect()
    }

    /// Every test of the answer in `e`, through derives and locals.
    fn tests(&self, e: &Expr, locals: &[Local]) -> Tests {
        let mut found = match e {
            Expr::Ident(name, _) => {
                if let Some(local) = locals.iter().rfind(|l| l.name == *name) {
                    return local.tests;
                }
                let Some((&name, derive)) = self.derives.get_key_value(name.as_str()) else {
                    return Tests::default();
                };
                if let Some(&known) = self.tests.borrow().get(name) {
                    return known;
                }
                self.tests.borrow_mut().insert(name, Tests::default());
                let tests = self.tests(derive, &[]);
                self.tests.borrow_mut().insert(name, tests);
                return tests;
            }
            Expr::Call(name, args, _)
                if status(name) && args.first().is_some_and(|a| self.is_answer(a, locals)) =>
            {
                return Tests {
                    current: name == "current",
                    pending: name == "pending",
                    failed: matches!(name.as_str(), "failed" | "failure"),
                };
            }
            Expr::OutcomeIs { subject, .. } if self.is_answer(subject, locals) => {
                return Tests::CURRENT;
            }
            Expr::EnumMatch {
                outcome: Some(o), ..
            } if o.name == self.resource.name => return Tests::CURRENT,
            Expr::Binary(BinOp::Eq | BinOp::Ne, a, b, _) => {
                let other = |e| {
                    let mut names = self.names(e, locals).into_iter();
                    names.any(|n| n != self.resource.name)
                };
                Tests {
                    current: self.reads(a, locals) && other(b) || self.reads(b, locals) && other(a),
                    ..Tests::default()
                }
            }
            Expr::Call(name, args, _)
                if (decides(name) || self.function(name).is_some()) && self.mixes(args, locals) =>
            {
                Tests::CURRENT
            }
            _ => Tests::default(),
        };
        let source = match e {
            Expr::Match { subject, .. } | Expr::EnumMatch { subject, .. } => Some(&**subject),
            Expr::Let { value, .. } => Some(&**value),
            _ => None,
        };
        let receiver = match e {
            Expr::Call(_, args, _) => args.first(),
            _ => None,
        };
        for (operand, binds) in e.scoped_operands() {
            let tests = match operand {
                Expr::Arrow { params, body, .. } => {
                    let params = params.iter().map(String::as_str);
                    let bound = self.bind(params, receiver, locals, Tests::default(), true);
                    self.tests(body, &[locals, &bound].concat())
                }
                _ if binds.is_empty() => self.tests(operand, locals),
                _ => {
                    let bound = self.bind(binds.iter(), source, locals, Tests::default(), false);
                    self.tests(operand, &[locals, &bound].concat())
                }
            };
            found = found.and(tests);
        }
        found
    }

    /// A call that gets both the answer and what it was asked with can compare them.
    fn mixes(&self, args: &[Expr], locals: &[Local]) -> bool {
        let answer = |a| self.reads(a, locals);
        let asked = |a| !answer(a) && !self.names(a, locals).is_disjoint(&self.inputs);
        args.iter().any(answer) && args.iter().any(asked)
    }

    /// An untested read whose data `e` passes on. A read that only decides, as in a
    /// comparison, passes nothing on.
    fn read(&self, e: &Expr, locals: &[Local], tests: Tests) -> Option<Read> {
        if tests.pass() {
            return None;
        }
        let each = |e: &Expr| e.operands().find_map(|e| self.read(e, locals, tests));
        match e {
            Expr::Ident(name, span) => {
                let through = |read: Read| Read {
                    span: *span,
                    via: Some(authored(name).to_owned()),
                    row: read.row,
                };
                if let Some(local) = locals.iter().rfind(|l| l.name == *name) {
                    return local.read.clone().map(through);
                }
                if *name == self.resource.name {
                    return Some(Read {
                        span: *span,
                        via: None,
                        row: false,
                    });
                }
                let (&name, derive) = self.derives.get_key_value(name.as_str())?;
                let key = (name, tests);
                if let Some(known) = self.read.borrow().get(&key) {
                    return known.clone().map(through);
                }
                self.read.borrow_mut().insert(key, None);
                let read = self.read(derive, &[], tests);
                self.read.borrow_mut().insert(key, read.clone());
                read.map(through)
            }
            Expr::Member(_, field, _) if field == "length" => None,
            Expr::OutcomeIs { .. } => None,
            Expr::Binary(op, ..) if compares(*op) => None,
            Expr::Ternary(cond, a, b, _) => {
                let within = tests.and(self.tests(cond, locals));
                self.read(a, locals, within)
                    .or_else(|| self.read(b, locals, within))
            }
            Expr::Match { subject, .. } | Expr::EnumMatch { subject, .. } => {
                if matches!(e, Expr::EnumMatch { outcome: Some(o), .. } if o.name == self.resource.name)
                {
                    return None;
                }
                let within = tests.and(self.tests(subject, locals));
                e.scoped_operands().skip(1).find_map(|(arm, binds)| {
                    let bound = self.bind(binds.iter(), Some(subject), locals, tests, false);
                    self.read(arm, &[locals, &bound].concat(), within)
                })
            }
            Expr::Let {
                name, value, body, ..
            } => {
                let bound = self.bind([&**name].into_iter(), Some(value), locals, tests, false);
                self.read(body, &[locals, &bound].concat(), tests)
            }
            Expr::Arrow { params, body, .. } => {
                let bound = self.bind(
                    params.iter().map(String::as_str),
                    None,
                    locals,
                    tests,
                    false,
                );
                self.read(body, &[locals, &bound].concat(), tests)
            }
            Expr::Call(name, args, _) => {
                let function = self.function(name);
                let answers_bool = function
                    .is_some_and(|f| matches!(&f.ret, TypeExpr::Named(t, _) if t == "bool"));
                if status(name)
                    || function.is_none() && decides(name)
                    || answers_bool
                    || function.is_some() && self.mixes(args, locals)
                    || self.looks_up(args, locals)
                {
                    return None;
                }
                each(e)
            }
            _ => each(e),
        }
    }

    /// `rows.filter(r => r.id == id)`: the row is found by its own identity.
    fn looks_up(&self, args: &[Expr], locals: &[Local]) -> bool {
        args.iter().any(|arg| {
            let Expr::Arrow { params, body, .. } = arg else {
                return false;
            };
            let of_row = |e: &Expr| {
                let mut free = Names::new();
                collect_expr_idents(e, &mut Names::new(), &mut free);
                params.iter().any(|p| free.contains(p))
            };
            body.walk().any(|e| match e {
                Expr::Binary(BinOp::Eq, a, b, _) => {
                    of_row(a) && !self.names(b, locals).is_empty()
                        || of_row(b) && !self.names(a, locals).is_empty()
                }
                _ => false,
            })
        })
    }

    /// `e` passes on the answer's own identity, so what goes with it stays the answer's.
    fn identified(&self, e: &Expr, locals: &[Local]) -> bool {
        e.walk().any(|e| match e {
            Expr::Member(of, field, _) => {
                (field == "id" || field.ends_with("Id") || field.ends_with("_id"))
                    && self.names(of, locals).contains(&self.resource.name)
            }
            Expr::Ident(name, _) if !locals.iter().any(|l| l.name == *name) => self
                .derives
                .get(name.as_str())
                .is_some_and(|d| matches!(d, Expr::Member(..)) && self.identified(d, &[])),
            _ => false,
        })
    }

    fn current(&self) -> String {
        format!("current({})", authored(&self.resource.name))
    }

    /// Where the repair reads the resource from when `here` is in another component.
    fn passed(&self, here: Span) -> String {
        let owner = (self.file.components.iter())
            .find(|c| c.resources.iter().any(|r| r.span == self.resource.span));
        let owner = owner.filter(|c| {
            !(c.actions.iter().map(|a| a.span))
                .chain(c.resources.iter().map(|r| r.span))
                .chain(Node::walk(&c.view).map(Node::span))
                .any(|span| span == here)
        });
        owner.map_or(String::new(), |c| {
            format!(
                ". `{}` declares `{}`, so pass `{}` from there",
                c.declared_name(),
                authored(&self.resource.name),
                self.current()
            )
        })
    }

    /// Another request that asks with the answer.
    fn requests(
        &self,
        declared: &impl Fn(&ResourceDecl) -> bool,
        keep: &mut impl FnMut((Use, Span, String)),
    ) {
        for r in &self.root.resources {
            if r.name == self.resource.name || r.each.is_some() || !declared(r) {
                continue;
            }
            let gate = r.gate.as_ref();
            let tests = gate.map_or(Tests::default(), |g| self.tests(g, &[]));
            // Only a gate that reads the answer asks too early, for the right thing.
            let Some(read) = r.args.iter().find_map(|a| self.read(a, &[], tests)) else {
                continue;
            };
            let (name, current) = (authored(&r.name), self.current());
            let remedy = match gate {
                Some(_) => format!("add `&& {current}` to the `when` of `{name}`"),
                None => format!("end `resource {name} = …` with `when {current}`"),
            };
            let through = through(&read);
            keep((
                Use::Asked,
                read.span,
                format!(
                    "`{name}` is then asked with the earlier answer{through}: {remedy}{}",
                    self.passed(r.span)
                ),
            ));
        }
    }

    /// The editable fields that show the answer, and what starts each action.
    fn view(
        &self,
        nodes: &'a [Node],
        tests: Tests,
        locals: &mut Vec<Local>,
        sites: &mut BTreeMap<&'a str, Vec<Site<'a>>>,
        keep: &mut impl FnMut((Use, Span, String)),
    ) {
        for node in nodes {
            let mut within = tests;
            let mut bound = None;
            match node {
                Node::Element { attrs, .. } => {
                    for name in ["disabled", "readonly", "inert", "aria-disabled"] {
                        if let Some(value) = attr(attrs, name) {
                            within = within.and(self.tests(value, locals));
                        }
                    }
                    self.field(node, within, locals, keep);
                    for handler in attrs
                        .iter()
                        .filter(|a| contract_types::is_handler(&a.name, &a.value))
                    {
                        let Some((action, args)) = self.started(&handler.value, locals) else {
                            continue;
                        };
                        // A lifted action's captures are the app's own reads. What the
                        // handler passes is what the person saw.
                        let params = (action.params.iter().zip(args))
                            .flat_map(|(p, arg)| {
                                let name = [p.name.as_str()].into_iter();
                                let mut held = self.bind(name, Some(arg), locals, within, false);
                                for local in &mut held {
                                    let captured = p.name.starts_with("@capture:");
                                    local.read.take_if(|r| r.row || !captured);
                                }
                                held
                            })
                            .collect();
                        sites.entry(action.name.as_str()).or_default().push(Site {
                            tests: within,
                            params,
                            task: None,
                        });
                    }
                }
                // A component that lowering keeps whole holds its own view.
                Node::Use { name, args, .. } => {
                    let used = self.file.components.iter().find(|c| c.name == *name);
                    if let Some(component) = used {
                        let mut inner = self.props(component, args, locals, tests);
                        self.view(&component.view, tests, &mut inner, sites, keep);
                    }
                }
                Node::When { cond, .. } => within = within.and(self.tests(cond, locals)),
                Node::Match { subject, .. } => {
                    within = within.and(self.tests(subject, locals));
                    bound = Some((subject, false));
                }
                Node::MatchArms {
                    subject, outcome, ..
                } => {
                    within = within.and(self.tests(subject, locals));
                    if (outcome.as_ref()).is_some_and(|o| o.name == self.resource.name) {
                        within = Tests::CURRENT;
                    }
                    bound = Some((subject, false));
                }
                Node::Each { list, .. } => {
                    within = within.and(self.tests(list, locals));
                    bound = Some((list, true));
                }
                Node::Let { value, .. } => bound = Some((value, false)),
                _ => {}
            }
            for (list, binds) in node.scoped_child_lists() {
                let depth = locals.len();
                if !binds.is_empty() {
                    let (value, row) = bound.unzip();
                    let row = row.unwrap_or(false);
                    locals.extend(self.bind(binds.iter(), value, locals, within, row));
                }
                self.view(list, within, locals, sites, keep);
                locals.truncate(depth);
            }
        }
    }

    fn field(
        &self,
        node: &'a Node,
        tests: Tests,
        locals: &[Local],
        keep: &mut impl FnMut((Use, Span, String)),
    ) {
        let Node::Element { tag, attrs, .. } = node else {
            return;
        };
        let text = match tag.as_str() {
            "textarea" => true,
            "input" => {
                !matches!(attr(attrs, "type"), Some(Expr::Str(kind, _)) if matches!(kind.as_str(), "checkbox" | "radio" | "range" | "hidden" | "button" | "submit"))
            }
            _ => false,
        };
        let edit = attr(attrs, "input").or_else(|| attr(attrs, "change"));
        let (true, Some(edit), Some(value)) = (text, edit, attr(attrs, "value")) else {
            return;
        };
        let Some(read) = self.read(value, locals, tests) else {
            return;
        };
        // A row's field edits that row, unless its action also reads what the answer was asked with.
        if read.row {
            let action = self.started(edit, locals).map(|(action, _)| action);
            let mut asks = false;
            if let Some(action) = action {
                self.body(
                    &action.body,
                    Tests::default(),
                    &mut Vec::new(),
                    &mut |s, locals, _| {
                        let values = match s {
                            Stmt::Assign { expr, .. } => std::slice::from_ref(expr),
                            Stmt::Send { args, .. } => args,
                            _ => &[],
                        };
                        asks |= (values.iter())
                            .any(|v| !self.names(v, locals).is_disjoint(&self.inputs));
                    },
                );
            }
            if !asks {
                return;
            }
        }
        let current = self.current();
        let remedy = match attr(attrs, "readonly") {
            Some(_) => format!("add `|| !{current}` to its `readonly`"),
            None => format!("write `readonly=(!{current})` on it"),
        };
        keep((
            Use::Edited,
            read.span,
            format!(
                "This field then offers the earlier answer{} for editing: {remedy}{}",
                through(&read),
                self.passed(node.span())
            ),
        ));
    }

    /// The tasks and the answers of mutations that start an action.
    fn starts(&self, tasks: &[&'a Task], sites: &mut BTreeMap<&'a str, Vec<Site<'a>>>) {
        for (name, _) in self.root.mutations.iter().flat_map(|m| m.continuations()) {
            sites.entry(name).or_default().push(Site {
                tests: Tests::default(),
                params: Vec::new(),
                task: None,
            });
        }
        for &task in tasks {
            let gate = task.gate.as_ref();
            let tests = gate.map_or(Tests::default(), |g| self.tests(g, &[]));
            // A key that reads the answer runs the task again for the new one, unless its
            // action closes the gate.
            let name = task.timer.1.as_str();
            let again = task.key.as_ref().is_some_and(|key| {
                let mut written = Names::new();
                for action in self.root.actions.iter().filter(|a| a.name == name) {
                    assigned(&action.body, &mut |target, _| {
                        written.insert(target.to_owned());
                    });
                }
                self.names(key, &[]).contains(&self.resource.name)
                    && gate.is_none_or(|g| self.names(g, &[]).is_disjoint(&written))
            });
            if !again {
                sites.entry(name).or_default().push(Site {
                    tests: tests
                        .and((task.key.as_ref()).map_or(Tests::default(), |k| self.tests(k, &[]))),
                    params: Vec::new(),
                    task: Some(task),
                });
            }
        }
    }

    /// Each statement of `body` with the locals and the tests around it.
    fn body(
        &self,
        body: &'a [Stmt],
        tests: Tests,
        locals: &mut Vec<Local>,
        visit: &mut impl FnMut(&'a Stmt, &[Local], Tests),
    ) {
        let depth = locals.len();
        for s in body {
            visit(s, locals, tests);
            match s {
                Stmt::Let { name, expr, .. } => {
                    let name = [name.as_str()].into_iter();
                    let bound = self.bind(name, Some(expr), locals, tests, false);
                    locals.extend(bound);
                }
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                    ..
                } => {
                    let within = tests.and(self.tests(cond, locals));
                    self.body(then, within, locals, visit);
                    self.body(otherwise, within, locals, visit);
                }
                Stmt::Match {
                    subject,
                    some,
                    none,
                    ..
                } => {
                    let within = tests.and(self.tests(subject, locals));
                    let mark = locals.len();
                    let name = [some.0.as_str()].into_iter();
                    let bound = self.bind(name, Some(subject), locals, tests, false);
                    locals.extend(bound);
                    self.body(&some.1, within, locals, visit);
                    locals.truncate(mark);
                    self.body(none, within, locals, visit);
                }
                Stmt::MatchArms {
                    subject,
                    outcome,
                    arms,
                    ..
                } => {
                    let own = (outcome.as_ref()).is_some_and(|o| o.name == self.resource.name);
                    let within = if own {
                        Tests::CURRENT
                    } else {
                        tests.and(self.tests(subject, locals))
                    };
                    for arm in arms {
                        let mark = locals.len();
                        let names = arm.pattern.bindings().iter().map(String::as_str);
                        let bound = self.bind(names, Some(subject), locals, within, false);
                        locals.extend(bound);
                        self.body(&arm.body, within, locals, visit);
                        locals.truncate(mark);
                    }
                }
                Stmt::Call { body, .. } => self.body(body, tests, locals, visit),
                _ => {}
            }
        }
        locals.truncate(depth);
    }

    /// The states an editable field shows: the answer kept in one is edited later.
    fn edited(&self) -> Names {
        Node::walk(&self.root.view)
            .filter_map(|node| match node {
                Node::Element { tag, attrs, .. }
                    if matches!(tag.as_str(), "input" | "textarea") =>
                {
                    attr(attrs, "value")
                }
                _ => None,
            })
            .flat_map(|value| self.names(value, &[]))
            .collect()
    }

    /// What the answer was asked with that a person picks: the route, and a state that is not
    /// only what a mutation answered, as a session's token is. What a press sends is on the
    /// screen, so it is wrong only beside another pick.
    fn picked(&self) -> Names {
        let mut picked: Names = (self.file.routes.iter()).map(|r| r.slot.clone()).collect();
        let mut answered = Names::new();
        for action in &self.root.actions {
            let each = &mut |s: &Stmt, locals: &[Local], _| {
                let Stmt::Assign { target, expr, .. } = s else {
                    return;
                };
                let names = self.names(expr, locals);
                let mutation = |n: &String| self.root.mutations.iter().any(|m| m.name == *n);
                if names.iter().any(mutation) {
                    answered.insert(target.clone());
                } else if !names.is_empty() {
                    picked.insert(target.clone());
                }
            };
            self.body(&action.body, Tests::default(), &mut Vec::new(), each);
        }
        let states = self.root.states.iter().map(|s| s.name.clone());
        picked.extend(states.filter(|s| !answered.contains(s)));
        picked.retain(|n| self.inputs.contains(n));
        picked
    }

    fn actions(
        &self,
        sites: &BTreeMap<&'a str, Vec<Site<'a>>>,
        picked: &Names,
        keep: &mut impl FnMut((Use, Span, String)),
    ) {
        let edited = std::cell::LazyCell::new(|| self.edited());
        let slot = self.file.routes.as_ref().map(|r| r.slot.as_str());
        for action in &self.root.actions {
            for site in sites.get(action.name.as_str()).into_iter().flatten() {
                let mut locals = site.params.clone();
                self.body(
                    &action.body,
                    site.tests,
                    &mut locals,
                    &mut |s, locals, tests| {
                        let (values, verb): (&[Expr], _) = match s {
                            Stmt::Send { args, .. } => (args, "sends"),
                            Stmt::Assign { target, expr, .. }
                                if site.task.is_some()
                                    || slot != Some(target) && edited.contains(target) =>
                            {
                                (std::slice::from_ref(expr), "writes")
                            }
                            _ => return,
                        };
                        let Some(read) = (values.iter()).find_map(|v| self.read(v, locals, tests))
                        else {
                            return;
                        };
                        let with = |inputs: &Names| {
                            (values.iter()).any(|v| !self.names(v, locals).is_disjoint(inputs))
                        };
                        let wrong = match (site.task, s) {
                            (Some(_), Stmt::Send { .. }) => with(&self.inputs),
                            (Some(_), _) => true,
                            (None, Stmt::Send { .. }) => with(picked),
                            (None, _) => !picked.is_empty(),
                        };
                        // Data under its own identity is right however late it is.
                        if !wrong || values.iter().any(|v| self.identified(v, locals)) {
                            return;
                        }
                        let current = self.current();
                        let remedy = match site.task {
                            Some(t) if t.gate.is_some() => {
                                format!(
                                    "add `&& {current}` to the `when` of `task {}`",
                                    authored(&t.name)
                                )
                            }
                            Some(t) => {
                                format!("give `task {}` a `when {current}`", authored(&t.name))
                            }
                            None => format!("put this under `if {current}:`"),
                        };
                        keep((
                            Use::Written,
                            read.span,
                            format!(
                                "`{}` then {verb} the earlier answer{}: {remedy}{}",
                                authored(&action.name),
                                through(&read),
                                self.passed(action.span)
                            ),
                        ));
                    },
                );
            }
        }
    }
}

fn through(read: &Read) -> String {
    (read.via.as_ref()).map_or(String::new(), |name| format!(" (through `{name}`)"))
}
