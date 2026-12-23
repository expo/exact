//! Which routes a finished publication loads separately (LLP 1177.022.000).
//!
//! A route's own nodes are those its selection includes and no other route's does. The
//! emitted view of a node carries its key, so the check reads the published files: the
//! script each document holds and the modules its first load names. It asks no splitter
//! what it moved.
use crate::plan::Plan;
use crate::regions::{self, RouteTargets};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, Vec<u8>>;

/// Why a route does not load separately.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Kept {
    /// No node belongs to this route alone.
    NoView,
    /// Every published document opens the route.
    AlwaysOpen,
    /// Another document holds a view that the build cannot tie to a route.
    Untraced,
    /// Another route's first load carries the view.
    Carried {
        /// The document that carries it, or that loads the file that does.
        document: String,
        /// The module that holds the view, when it is not the document itself.
        #[serde(skip_serializing_if = "Option::is_none")]
        module: Option<String>,
        /// One of the nodes found there.
        #[serde(skip)]
        node: usize,
    },
}

/// The rules that keep an unsplit app whole, from whichever splitter has fewer.
pub(crate) fn blocked(plan: &Plan, split: bool, app: &[(bool, &'static str)]) -> Vec<&'static str> {
    if split {
        return Vec::new();
    }
    let mut shared: Vec<&str> = app.iter().filter(|r| r.0).map(|r| r.1).collect();
    let links = crate::region_tx::blockers(plan);
    let mut data = regions::data_blockers(plan);
    for (blocks, rule) in [
        (
            plan.facts.replies.enabled(),
            "The page has a live Markdown reader",
        ),
        (
            crate::routes::split::selected(plan),
            "The routes draw in split panes",
        ),
        (
            !crate::drawing::Drawings::can_share_data(plan),
            "The app has a drawing, world, motion, media or module surface",
        ),
    ] {
        if blocks {
            data.push(rule);
        }
    }
    let fewest = if data.len() < links.len() {
        data
    } else {
        links
    };
    shared.extend(fewest);
    shared
}

pub(crate) const ROUTE_TESTS: &str =
    "Fewer than two conditionals test top(nav).name, and an else does not count";
pub(crate) const WEIGHT: &str = "The routes' views are too small to repay the loader";

#[derive(Default, Serialize)]
pub(crate) struct Loading {
    pub separate: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub not_separate: BTreeMap<String, Kept>,
    /// Why no splitter took the app, when one of its routes is carried by another's page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<&'static str>,
}

impl Loading {
    /// The routes another route's page carries, for the build's text.
    pub(crate) fn carried(&self) -> impl Iterator<Item = &str> {
        self.not_separate
            .iter()
            .filter(|(_, kept)| matches!(kept, Kept::Carried { .. }))
            .map(|(name, _)| name.as_str())
    }
}

/// What a route's name selects: the arm of each conditional it settles, and the nodes left.
struct Drawn {
    arms: BTreeMap<u32, usize>,
    nodes: BTreeSet<usize>,
}

/// What each published route draws, by route index.
fn drawn(plan: &Plan, documents: &[(String, String)]) -> Result<BTreeMap<usize, Drawn>, String> {
    let samples = regions::samples(plan, documents);
    let published = samples
        .iter()
        .enumerate()
        .filter_map(|(index, sample)| Some((index, (*sample)?.0)));
    if !RouteTargets::any(plan) {
        let nothing = || Drawn {
            arms: BTreeMap::new(),
            nodes: BTreeSet::new(),
        };
        return Ok(published.map(|(route, _)| (route, nothing())).collect());
    }
    let mut targets = RouteTargets::default();
    let mut runners = BTreeMap::new();
    for (index, url) in published {
        let runner = plan.boot(url).map_err(|d| d.message)?;
        targets.observe(plan, &runner);
        runners.insert(index, runner);
    }
    Ok(runners
        .into_iter()
        .map(|(index, runner)| {
            let mut arms = regions::selection(plan, &runner);
            arms.extend(targets.excluded(plan.str(plan.routes[index].name)));
            let mut selected = plan.selection();
            selected.facts.route_arms = Some(arms.clone());
            let nodes = selected
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| regions::included(&selected, n.parent, n.arm))
                .map(|(id, _)| id)
                .collect();
            (index, Drawn { arms, nodes })
        })
        .collect())
}

/// A route's own nodes, and those its name guards beside a test the build cannot settle for
/// another route, as in `open && top(nav).name == "admin"`.
fn owned(
    plan: &Plan,
    drawn: &BTreeMap<usize, Drawn>,
    route: usize,
) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let name = plan.str(plan.routes[route].name);
    let tests: BTreeSet<u32> = (0..plan.regions.len())
        .filter(|&id| {
            plan.regions[id].kind == exact_plan::RegionKind::When
                && regions::mentions(plan, id, name)
        })
        .map(|id| id as u32)
        .collect();
    let guards = |node: usize| {
        let row = plan.node(exact_plan::NodesId(node as u32));
        let mut at = (row.parent, row.arm);
        std::iter::from_fn(move || loop {
            if let Some(arm) = at.1 {
                let region = plan.arm(arm).region;
                let row = plan.region(region);
                at = (row.parent, row.arm);
                return Some(region.0);
            }
            let row = plan.node(at.0?);
            at = (row.parent, row.arm);
        })
    };
    let (mut own, mut unsettled) = (BTreeSet::new(), BTreeSet::new());
    for &node in &drawn[&route].nodes {
        let mut others = drawn
            .iter()
            .filter(|(r, other)| **r != route && other.nodes.contains(&node))
            .peekable();
        if others.peek().is_none() {
            own.insert(node);
        } else if !tests.is_empty()
            && others.any(|(_, other)| {
                guards(node).any(|id| tests.contains(&id) && !other.arms.contains_key(&id))
            })
        {
            unsettled.insert(node);
        }
    }
    (own, unsettled)
}

/// The nodes whose view `script` spells: `key:'n12'`, `$prior?.key??'n12'` and `kept('n12',`.
fn keys(script: &str) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    for (at, _) in script.match_indices("'n") {
        let before = &script[..at];
        if !["key:", "key??", "kept(", "kept)("]
            .iter()
            .any(|form| before.ends_with(form))
        {
            continue;
        }
        let rest = &script[at + 2..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if rest[digits..].starts_with('\'') {
            found.extend(rest[..digits].parse::<usize>());
        }
    }
    found
}

/// The files a script or document fetches as it runs: `import("…")`, `verifiedRegion("…"`,
/// the press loader it declares and a script's `src="…"`. A loader that waits for a visit takes its path from a table instead.
fn loads<'a>(text: &'a str, html: bool) -> impl Iterator<Item = &'a str> {
    let after = |mark: &'static str| {
        text.match_indices(mark)
            .filter_map(move |(at, _)| text[at + mark.len()..].split('"').next())
    };
    let sources = html
        .then(|| {
            text.match_indices("<script").filter_map(|(at, _)| {
                let tag = text[at..].split('>').next()?;
                tag.split_once(" src=\"")?.1.split('"').next()
            })
        })
        .into_iter()
        .flatten();
    after("import(\"")
        .chain(after("verifiedRegion(\""))
        .chain(after("const regionPress=\""))
        .chain(sources)
        .map(|path| path.trim_start_matches('/'))
}

/// One script of a first load: the document's own, or a module's.
struct Part<'a> {
    module: Option<&'a str>,
    nodes: BTreeSet<usize>,
}

/// Each document's own script and the modules its first load names, with the nodes each
/// can draw.
struct Reader<'a> {
    files: &'a Files,
    modules: BTreeMap<&'a str, (BTreeSet<usize>, Vec<&'a str>)>,
}

impl<'a> Reader<'a> {
    fn module(&mut self, path: &'a str) -> Option<&(BTreeSet<usize>, Vec<&'a str>)> {
        if !self.modules.contains_key(path) {
            let text = std::str::from_utf8(self.files.get(path)?).ok()?;
            let read = (keys(text), loads(text, false).collect());
            self.modules.insert(path, read);
        }
        self.modules.get(path)
    }

    /// The document, then each module under its path.
    fn first_load(&mut self, file: &'a str) -> Vec<Part<'a>> {
        let Some(html) = self
            .files
            .get(file)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .filter(|html| html.contains("<script"))
        else {
            return Vec::new();
        };
        let mut out = vec![Part {
            module: None,
            nodes: keys(html),
        }];
        let mut pending: Vec<&str> = loads(html, true).collect();
        let mut seen = BTreeSet::new();
        while let Some(path) = pending.pop() {
            if !seen.insert(path) {
                continue;
            }
            if let Some((nodes, next)) = self.module(path) {
                pending.extend(next);
                let nodes = nodes.clone();
                out.push(Part {
                    module: Some(path),
                    nodes,
                });
            }
        }
        out
    }
}

/// Reads the outcome for every authored route from the finished files, or `None` for an app
/// with fewer than two.
pub(crate) fn read(
    plan: &Plan,
    documents: &[(String, String)],
    files: &Files,
    wrote_notfound: bool,
    blocked: impl FnOnce() -> Vec<&'static str>,
) -> Result<Option<Loading>, String> {
    let authored = |i: usize| !(wrote_notfound && plan.routes[i].notfound);
    if (0..plan.routes.len()).filter(|&i| authored(i)).count() < 2 {
        return Ok(None);
    }
    let drawn = drawn(plan, documents)?;
    let mut reader = Reader {
        files,
        modules: BTreeMap::new(),
    };
    let fallback = plan.route_index().fallback();
    // A route with parameters or a query also has a shell under its number.
    let shell = |file: &str| {
        let index = file.strip_prefix("routes/")?.strip_suffix(".html")?;
        index
            .parse()
            .ok()
            .filter(|&i: &usize| i < plan.routes.len())
    };
    let shells = files
        .keys()
        .filter(|file| !documents.iter().any(|(_, at)| at == *file))
        .filter_map(|file| Some((shell(file)?, file.as_str())));
    let first_loads: Vec<_> = documents
        .iter()
        .filter_map(|(url, file)| Some((plan.route_pattern(url).or(fallback)?, file.as_str())))
        .chain(shells)
        .map(|(route, file)| (route, file, reader.first_load(file)))
        .collect();
    let everywhere: BTreeSet<usize> = files
        .iter()
        .filter(|(path, _)| path.ends_with(".html") || path.starts_with("regions/"))
        .filter_map(|(_, bytes)| std::str::from_utf8(bytes).ok())
        .flat_map(keys)
        .collect();
    let mut loading = Loading::default();
    for &route in drawn.keys().filter(|&&i| authored(i)) {
        let name = plan.str(plan.routes[route].name);
        let (own, unsettled) = owned(plan, &drawn, route);
        match kept(plan, route, &own, &unsettled, &first_loads, &everywhere) {
            Some(why) => drop(loading.not_separate.insert(name.into(), why)),
            None => loading.separate.push(name.into()),
        }
    }
    if loading.carried().next().is_some() {
        loading.blocked_by = blocked();
    }
    Ok(Some(loading))
}

/// Refuses the publication when a route `web_routes.separate` names does not load separately.
pub(crate) fn require(
    plan: &Plan,
    map: &contract::SourceMap,
    app: &std::path::Path,
    loading: Option<&Loading>,
) -> Result<(), Box<exact_diag::Diagnostic>> {
    let Some((name, kept)) = plan.facts.route_options.separate.iter().find_map(|name| {
        let kept = loading.and_then(|l| l.not_separate.get(name));
        let separate = loading.is_some_and(|l| l.separate.contains(name));
        (!separate).then_some((name, kept))
    }) else {
        return Ok(());
    };
    let mut why = format!("Route {name:?} does not load separately. ");
    let mut fix = format!("Remove {name:?} from web_routes.separate");
    match kept {
        None => why.push_str("The build publishes no page for it."),
        Some(Kept::NoView) => {
            why.push_str("No part of the view is drawn for this route alone.");
            fix = format!("Draw its view in its own `if top(nav).name == {name:?}`");
        }
        Some(Kept::AlwaysOpen) => {
            why.push_str("Every other route is its child, so every page opens it.");
        }
        Some(Kept::Untraced) => {
            why.push_str("Another page holds a view the build cannot tie to a route.");
            fix = format!("Test the route alone, `if top(nav).name == {name:?}`, and nest any other condition inside it");
        }
        Some(Kept::Carried {
            document, module, ..
        }) => {
            match module {
                Some(module) => {
                    why.push_str(&format!("{document} first loads its view in {module}."))
                }
                None => why.push_str(&format!("{document} carries its view.")),
            }
            let rules = &loading.expect("a carried route was read").blocked_by;
            for rule in rules {
                why.push_str(&format!(" {rule}."));
            }
            fix = if rules.is_empty() || rules.contains(&ROUTE_TESTS) {
                format!("Draw its whole view in one `if top(nav).name == {name:?}`, not in an else")
            } else {
                format!("Remove what blocks the split, or remove {name:?} from web_routes.separate")
            };
        }
    }
    let mut diagnostic = crate::diagnostic::refusal(crate::diagnostic::NOT_SEPARATE, why, fix);
    if let Some(Kept::Carried { node, .. }) = kept {
        diagnostic.range = crate::provenance::range(map, *node, app).ok();
    }
    Err(diagnostic.into())
}

type FirstLoad<'a> = (usize, &'a str, Vec<Part<'a>>);

fn kept(
    plan: &Plan,
    route: usize,
    own: &BTreeSet<usize>,
    unsettled: &BTreeSet<usize>,
    first_loads: &[FirstLoad],
    everywhere: &BTreeSet<usize>,
) -> Option<Kept> {
    let name = plan.str(plan.routes[route].name);
    if own.is_empty() && unsettled.is_empty() {
        return Some(Kept::NoView);
    }
    let opens = |at: usize| regions::data_split::chain(plan, at).contains(&name);
    let others: Vec<_> = first_loads.iter().filter(|(at, ..)| !opens(*at)).collect();
    if others.is_empty() {
        return Some(Kept::AlwaysOpen);
    }
    for (_, document, parts) in &others {
        for part in parts {
            if let Some(&node) = own.intersection(&part.nodes).next() {
                return Some(Kept::Carried {
                    document: (*document).into(),
                    module: part.module.map(str::to_owned),
                    node,
                });
            }
        }
    }
    // A node drawn under a computed key is in no list of keys, so one that is missing could be
    // in any script that draws a view.
    let hidden = !own.is_subset(everywhere);
    others
        .iter()
        .flat_map(|(_, _, parts)| parts)
        .any(|part| hidden && !part.nodes.is_empty() || !part.nodes.is_disjoint(unsettled))
        .then_some(Kept::Untraced)
}

#[cfg(test)]
#[path = "route_loading_tests.rs"]
mod tests;
