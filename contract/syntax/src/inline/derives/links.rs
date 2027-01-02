//! A chain of derives too long to write out at each read.
//!
//! [`resolved_derives`] writes a derive's dependencies out where they are read, up to the depth
//! that later passes can walk. Past it, some derives of the chain become links: each instance
//! holds a link once, in a view `let` around its view, and the derives after it read it by name.
//! A `let` runs only where something reads it, so a link that traps does so only there. An
//! instance has one `let` for each link, whatever the number of its readers.
use super::*;
use std::rc::Rc;

/// The depth and size at which a value becomes a link. A value keeps the rest of
/// [`MAX_DERIVE_DEPTH`] for the props that a call shares in it and for its readers.
const LINK_DEPTH: usize = 64;
const LINK_NODES: usize = 1_024;

/// The most links that read one another. Each is a call at run time, where 64 can nest; the
/// rest is for the derives that read the last link and the props under the first.
const MAX_LINKED_CALLS: usize = 48;

/// The most calls of links that reading one value makes.
const MAX_LINK_READS: usize = 4_096;

/// The name of the `let` that holds the link `name` of instance `n`.
pub(in crate::inline) fn link_name(name: &str, n: u32) -> String {
    format!("{LINK}{}", crate::inline::lifted(name, n))
}

const LINK: &str = "@link:";

/// The derive and instance of a link's `let` (`d64#2`), or `None` for another name.
pub fn linked(name: &str) -> Option<&str> {
    name.strip_prefix(LINK)
}

/// A link of an instance: the component that declares it, its derive, and whether its value can
/// skip a link that it reads.
pub(in crate::inline) type Origin<'a> = (usize, &'a Binding, bool);

/// Refuse what the expansion lifted out of a view and could run a link that it skips, or takes
/// too many expressions to hold its links.
pub(in crate::inline) fn refuse_skipped(
    root: &Component,
    tasks: &[crate::ast::Task],
    links: &BTreeMap<String, Origin<'_>>,
    file: &crate::ast::File,
    errors: &mut Vec<SyntaxError>,
) {
    if links.is_empty() {
        return;
    }
    let mut check = |e: &Expr| {
        let held = || {
            e.walk().filter_map(|e| match e {
                Expr::Let { name, .. } => links.get(name),
                _ => None,
            })
        };
        let refusal = if let Some(&(c, d, _)) = held().find(|(.., open)| *open) {
            skips(&file.components[c], d)
        } else if let Some(&(c, d, _)) = held().last().filter(|_| held_nodes(e) > MAX_DERIVE_NODES)
        {
            too_large(&file.components[c], d)
        } else {
            return;
        };
        if !(errors.iter()).any(|e| e.id == refusal.id && e.span == refusal.span) {
            errors.push(refusal);
        }
    };
    root.states.iter().for_each(|b| check(&b.expr));
    // The wrapper of a callback holds the props that the action captures.
    let actions = root.actions.iter().flat_map(|a| a.exprs());
    actions.for_each(&mut check);
    for task in root.tasks.iter().chain(tasks) {
        let inputs = task.gate.iter().chain(&task.key).chain([&task.timer.0]);
        inputs.for_each(&mut check);
    }
    for r in &root.resources {
        let list = r
            .each
            .iter()
            .flat_map(|each| [&each.list].into_iter().chain(&each.key));
        let next = r.pages.iter().map(|pages| &pages.next);
        (r.args.iter().chain(&r.gate).chain(next).chain(list)).for_each(&mut check);
    }
}

/// The refusal of a read outside the view that can skip a link.
pub(in crate::inline) fn skips(c: &Component, d: &Binding) -> SyntaxError {
    SyntaxError {
        id: "syntax-derive-depth",
        message: format!(
            "a state, an action or a request reads `{}`, whose derives in `{}` nest more than {MAX_DERIVE_DEPTH} levels under a condition: read it in the view, shorten the chain or lift shared derives to the parent",
            d.name, c.name
        ),
        span: d.span,
    }
}

/// The refusal of a read outside the view whose links take too many expressions.
fn too_large(c: &Component, d: &Binding) -> SyntaxError {
    SyntaxError {
        id: "syntax-derive-size",
        message: format!(
            "a state, an action or a request reads `{}`, whose derives in `{}` expand past {MAX_DERIVE_NODES} expressions: read it in the view, shorten the chain or lift shared derives to the parent",
            d.name, c.name
        ),
        span: d.span,
    }
}

/// The parts of `e` that hold links.
fn held_nodes(e: &Expr) -> usize {
    match e {
        Expr::Let { name, .. } if linked(name).is_some() => e.walk().count(),
        _ => e.operands().map(held_nodes).sum(),
    }
}

/// Which of the view `let`s `links` something in `body` reads, through later ones too.
pub(in crate::inline) fn read_by(body: &[Node], links: &[(String, Expr)]) -> Vec<bool> {
    let mut names = BTreeSet::new();
    if !links.is_empty() {
        let exprs = Node::walk(body).flat_map(Node::exprs);
        exprs.for_each(|e| expr_reads(e, &mut names));
    }
    let mut read = vec![false; links.len()];
    for (at, (name, value)) in links.iter().enumerate().rev() {
        if names.contains(name.as_str()) {
            read[at] = true;
            expr_reads(value, &mut names);
        }
    }
    read
}

/// The label `text` of an element around the view `let`s `links`. It reads them from outside.
pub fn merge_links(text: Expr, links: &[(String, Expr)]) -> Result<Expr, SyntaxError> {
    let text = crate::inline::use_node::with_lets(text, links);
    let refuse = |id, name: &str, why: &str| {
        let name = linked(name).unwrap_or(name);
        let name = name.split('#').next().unwrap_or(name);
        let message = format!("the label of a merged element reads `{name}`, whose derives {why}: shorten the chain, or compute the value in the root component and pass the result");
        err(id, message, text.span())
    };
    for e in text.walk() {
        if let Expr::Let { name, body, .. } = e {
            if linked(name).is_some() && !reads_of(body, name).1 {
                let why = format!("nest more than {MAX_DERIVE_DEPTH} levels under a condition");
                return refuse("syntax-derive-depth", name, &why);
            }
        }
    }
    match links
        .last()
        .filter(|_| held_nodes(&text) > MAX_DERIVE_NODES)
    {
        Some((name, _)) => {
            let why = format!("expand past {MAX_DERIVE_NODES} expressions");
            refuse("syntax-derive-size", name, &why)
        }
        None => Ok(text),
    }
}

/// The derives of a component that something outside the derives needs.
pub(in crate::inline) struct Resolved<'a> {
    /// What the view reads. A link reads as its own name.
    pub(in crate::inline) view: Vec<(&'a Binding, Expr)>,
    /// The links, each after those that it reads.
    pub(in crate::inline) links: Vec<Link<'a>>,
    /// What states, actions and requests read, which are outside the view and its `let`s.
    /// Without links it is empty, and `view` serves them too.
    pub(in crate::inline) outside: Vec<(&'a Binding, Expr)>,
    /// With links, the derives that have several readers. Only those need a body to share.
    pub(in crate::inline) shared: BTreeSet<&'a str>,
}

pub(in crate::inline) struct Link<'a> {
    pub(in crate::inline) derive: &'a Binding,
    pub(in crate::inline) value: Expr,
    /// Whether the value can skip a link that it reads.
    pub(in crate::inline) open: bool,
}

impl<'a> Resolved<'a> {
    fn whole(view: Vec<(&'a Binding, Expr)>) -> Self {
        Self {
            view,
            links: Vec::new(),
            outside: Vec::new(),
            shared: BTreeSet::new(),
        }
    }

    /// Every derive without a value, after a refusal.
    pub(in crate::inline) fn absent(c: &'a Component) -> Self {
        let derives = c.derives.iter();
        Self::whole(
            derives
                .map(|d| (d, crate::inline::absent(d.span)))
                .collect(),
        )
    }
}

/// The derives of `c`, written out whole if they fit the limits and else through links.
pub(in crate::inline) fn resolve(c: &Component) -> Result<Rc<Resolved<'_>>, SyntaxError> {
    let resolved = match resolved_derives(c) {
        Ok(view) => Resolved::whole(view),
        Err(e) if matches!(e.id, "syntax-derive-depth" | "syntax-derive-size") => {
            link(c, LINK_DEPTH, LINK_NODES)?
        }
        Err(e) => return Err(e),
    };
    Ok(Rc::new(resolved))
}

struct Chain<'a> {
    c: &'a Component,
    indices: HashMap<&'a str, usize>,
    /// By derive: its value, in which it reads links by name.
    values: Vec<Option<Expr>>,
    /// The links, each after those that it reads.
    links: Vec<usize>,
    /// By derive: whether it is a link, and whether its value needs every link that it reads.
    is_link: Vec<bool>,
    closes: Vec<bool>,
    /// By derive: the calls that nest and the calls that run when something reads it as a link.
    calls: Vec<(usize, usize)>,
}

/// The derives of `c`, in which each value as deep as `most_depth` or as large as `most_nodes`
/// is a link.
pub(in crate::inline) fn link(
    c: &Component,
    most_depth: usize,
    most_nodes: usize,
) -> Result<Resolved<'_>, SyntaxError> {
    let indices: HashMap<_, _> = (c.derives.iter().enumerate())
        .map(|(i, d)| (d.name.as_str(), i))
        .collect();
    let mut fresh = 0;
    let bodies: Vec<Expr> = (c.derives.iter())
        .map(|d| freshen(&d.expr, &mut fresh))
        .collect();
    let reads: Vec<BTreeSet<usize>> = (bodies.iter())
        .map(|body| {
            let mut out = BTreeSet::new();
            dependencies(body, &indices, &mut out);
            out
        })
        .collect();
    let n = c.derives.len();
    let (mut order, mut state) = (Vec::with_capacity(n), vec![0u8; n]);
    for i in 0..n {
        visit(i, c, &reads, &mut state, &mut order)?;
    }
    let mut rank = vec![0; n];
    for (at, &i) in order.iter().enumerate() {
        rank[i] = at;
    }
    let (in_view, outside) = read_outside_derives(c, &indices);
    let read = |i: usize| {
        let name = c.derives[i].name.as_str();
        in_view.contains(name) || outside.contains(name)
    };
    let mut reachable: Vec<bool> = (0..n).map(read).collect();
    for &i in order.iter().rev() {
        if reachable[i] {
            reads[i].iter().for_each(|&d| reachable[d] = true);
        }
    }
    let mut chain = Chain {
        c,
        indices,
        values: vec![None; n],
        links: Vec::new(),
        is_link: vec![false; n],
        closes: vec![true; n],
        calls: vec![(0, 0); n],
    };
    let names: Vec<_> = c.derives.iter().map(|d| d.name.as_str()).collect();
    // What a derive reads, with each link as a value of its own.
    let mut summaries = vec![Summary::new(n); n];
    for &i in order.iter().filter(|&&i| reachable[i]) {
        let value = loop {
            summaries[i] = summarize(&bodies[i], &chain.indices, &summaries);
            let cx = Cx {
                component: &c.name,
                indices: &chain.indices,
                names: &names,
                summaries: &summaries,
                source: Source::Derives {
                    bodies: &bodies,
                    rank: &rank,
                    is_link: &chain.is_link,
                },
            };
            match cx.place(&bodies[i], &mut Vec::new(), true, 0, &mut 0) {
                Ok(value) => break value,
                // Its own parts take the room: what it reads stands apart.
                Err(e) => {
                    let inner: Vec<_> = (reads[i].iter().copied())
                        .filter(|&d| !chain.is_link[d])
                        .collect();
                    if inner.is_empty() {
                        return Err(e);
                    }
                    for d in inner {
                        chain.add(d)?;
                        summaries[d] = Summary::new(n);
                    }
                    // A value that reads one of these no longer reads what is under it.
                    for &k in order[..rank[i]].iter().filter(|&&k| reachable[k]) {
                        if !chain.is_link[k] {
                            summaries[k] = summarize(&bodies[k], &chain.indices, &summaries);
                        }
                    }
                }
            }
        };
        let (depth, nodes) = extent(&value);
        chain.values[i] = Some(value);
        if depth >= most_depth || nodes >= most_nodes {
            chain.add(i)?;
            summaries[i] = Summary::new(n);
        }
    }
    let mut closed = Vec::new();
    for (i, d) in c.derives.iter().enumerate() {
        if outside.contains(d.name.as_str()) {
            closed.push((d, chain.closed(i)?));
        }
    }
    let value = |i: usize| {
        chain.values[i]
            .clone()
            .expect("a needed derive has a value")
    };
    let view = (0..n).filter(|&i| reachable[i]).map(|i| {
        let d = &c.derives[i];
        (
            d,
            if chain.is_link[i] {
                Expr::Ident(d.name.clone(), d.span)
            } else {
                value(i)
            },
        )
    });
    let links = chain.links.iter().map(|&i| Link {
        derive: &c.derives[i],
        value: value(i),
        open: !chain.closes[i],
    });
    Ok(Resolved {
        view: view.collect(),
        links: links.collect(),
        outside: closed,
        shared: shared_bodies(c, &reads, &reachable, &in_view),
    })
}

/// The reachable derives that the view or several others read.
fn shared_bodies<'a>(
    c: &'a Component,
    reads: &[BTreeSet<usize>],
    reachable: &[bool],
    in_view: &BTreeSet<&str>,
) -> BTreeSet<&'a str> {
    let mut readers = vec![0; reads.len()];
    let needed = reads.iter().zip(reachable).filter(|(_, &needed)| needed);
    needed
        .flat_map(|(reads, _)| reads)
        .for_each(|&d| readers[d] += 1);
    let names = c.derives.iter().map(|d| d.name.as_str()).zip(readers);
    names
        .filter(|&(name, readers)| readers > 1 || in_view.contains(name))
        .map(|(name, _)| name)
        .collect()
}

impl Chain<'_> {
    /// Make derive `i`, which has its value, a link.
    fn add(&mut self, i: usize) -> Result<(), SyntaxError> {
        let (d, value) = (&self.c.derives[i], self.values[i].as_ref());
        let value = value.expect("a derive is placed after those that it reads");
        let needs = Needs::of(self, value);
        let (mut nested, mut run) = (0, 0usize);
        for (&at, need) in &needs.0 {
            nested = nested.max(self.calls[at].0);
            run = run.saturating_add(self.calls[at].1.saturating_mul(need.reads));
        }
        if nested >= MAX_LINKED_CALLS {
            return err(
                "syntax-derive-depth",
                format!(
                    "the chain of derives in `{}` is too long at `{}`: shorten it or lift shared derives to the parent",
                    self.c.name, d.name
                ),
                d.span,
            );
        }
        if run >= MAX_LINK_READS {
            return err(
                "syntax-derive-size",
                format!(
                    "reading `{}` in `{}` runs the derives before it more than {MAX_LINK_READS} times: reduce repeated conditional reads or lift shared derives to the parent",
                    d.name, self.c.name
                ),
                d.span,
            );
        }
        self.closes[i] = (needs.0.iter()).all(|(&at, need)| need.always && self.closes[at]);
        self.calls[i] = (nested + 1, run + 1);
        self.links.push(i);
        self.is_link[i] = true;
        Ok(())
    }

    /// The link that `e` names.
    fn link_read(&self, e: &Expr) -> Option<usize> {
        let Expr::Ident(name, _) = e else {
            return None;
        };
        let at = *self.indices.get(name.as_str())?;
        self.is_link[at].then_some(at)
    }

    /// The value of derive `i` with each link that it needs in a `let` around it. Those run
    /// before the value, so it must need each of them on every path.
    fn closed(&self, i: usize) -> Result<Expr, SyntaxError> {
        let d = &self.c.derives[i];
        let value = |at: usize| {
            self.values[at]
                .as_ref()
                .expect("a needed derive has a value")
        };
        let mut body = value(i).clone();
        let mut needed = Needs::of(self, &body);
        let mut nodes = extent(&body).1;
        for &link in self.links.iter().rev().filter(|&&link| link != i) {
            let Some(need) = needed.0.get(&link) else {
                continue;
            };
            if !need.always {
                return Err(skips(self.c, d));
            }
            let value = value(link);
            // A link stands after every one that it reads, so `needed` is complete here.
            needed.add(self, value, true, &mut Vec::new());
            nodes += extent(value).1 + 1;
            if nodes > MAX_DERIVE_NODES {
                return Err(too_large(self.c, d));
            }
            body = Expr::Let {
                name: self.c.derives[link].name.clone(),
                value: Box::new(value.clone()),
                span: body.span(),
                body: Box::new(body),
            };
        }
        Ok(body)
    }
}

/// How an expression reads a link.
#[derive(Default)]
struct Need {
    reads: usize,
    /// Whether every path reads it.
    always: bool,
}

/// The links that an expression reads.
#[derive(Default)]
struct Needs(HashMap<usize, Need>);

impl Needs {
    fn of(chain: &Chain<'_>, e: &Expr) -> Self {
        let mut needs = Self::default();
        needs.add(chain, e, true, &mut Vec::new());
        needs
    }

    /// Add the reads of `e`, except those of the `bound` links, which a `let` read already.
    fn add(&mut self, chain: &Chain<'_>, e: &Expr, always: bool, bound: &mut Vec<usize>) {
        if let Some(at) = chain.link_read(e).filter(|at| !bound.contains(at)) {
            let need = self.0.entry(at).or_default();
            need.reads += 1;
            need.always |= always;
        }
        let mut part = |e: &Expr, runs: bool| self.add(chain, e, always && runs, bound);
        match e {
            Expr::Let {
                name, value, body, ..
            } => {
                part(value, true);
                let link = chain.indices.get(name.as_str());
                let link = link.copied().filter(|&at| chain.is_link[at]);
                bound.extend(link);
                self.add(chain, body, always, bound);
                bound.truncate(bound.len() - usize::from(link.is_some()));
            }
            Expr::Binary(BinOp::And | BinOp::Or, a, b, _) => {
                part(a, true);
                part(b, false);
            }
            Expr::Ternary(c, a, b, _) => {
                part(c, true);
                part(a, false);
                part(b, false);
            }
            Expr::Match {
                subject,
                some,
                none,
                ..
            } => {
                part(subject, true);
                part(some, false);
                part(none, false);
            }
            Expr::EnumMatch { subject, .. } => {
                part(subject, true);
                // A gate too: the operands that are left out here run on some paths.
                e.operands()
                    .filter(|x| !std::ptr::eq(*x, &**subject))
                    .for_each(|x| part(x, false));
            }
            Expr::Arrow { body, .. } => part(body, false),
            _ => e.operands().for_each(|x| part(x, true)),
        }
    }
}

/// The depth and the number of parts of a placed value, whose depth is bounded.
fn extent(e: &Expr) -> (usize, usize) {
    e.operands().fold((1, 1), |(depth, nodes), x| {
        let (d, n) = extent(x);
        (depth.max(d + 1), nodes + n)
    })
}
