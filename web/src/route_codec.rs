//! Compile the plan's typed URL codec and static redirects. Guards run after
//! slot initialization so the same URL reader works at cold entry (LLP 1212 D4).

use crate::control_emission::{choose, pick, select};
use crate::events::Template;
use crate::plan::Plan;
use crate::resource::{comma, quote};
use serde_json::{json, Value as Json};

/// Single-hop static redirect from a disjoint source pattern to a declared target route.
#[derive(Clone)]
pub(crate) struct StaticRedirect {
    from_pattern: String,
    to_route: String,
    param_map: Vec<(String, String)>,
    status: u16,
}

/// One route row in the compiled codec IR.
#[derive(Clone)]
pub(crate) struct RouteSpec {
    pub name: String,
    pattern: String,
    parent: Option<u32>,
    stack_parent: Option<u32>,
    tab: bool,
    notfound: bool,
    presentation: exact_plan::RoutePresentation,
    query_names: Vec<String>,
    required_queries: Vec<String>,
    identity_defaults: Vec<[String; 2]>,
    types: serde_json::Map<String, Json>,
    static_pages: Option<Vec<String>>,
}

impl RouteSpec {
    pub(crate) fn path_params(&self) -> impl Iterator<Item = &str> {
        let pattern = if self.notfound { "" } else { &self.pattern };
        pattern.split('/').filter_map(|part| part.strip_prefix(':'))
    }
}

#[derive(Clone)]
pub(crate) struct CodecSpec {
    pub routes: Vec<RouteSpec>,
    shared_queries: Vec<String>,
    numbered_queries: Vec<String>,
    preserve_query_order: bool,
    reserve_literals: bool,
    identity_queries: Vec<String>,
    pub redirects: Vec<StaticRedirect>,
    has_splits: bool,
    has_open_window: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Options {
    pub(crate) external_paths: contract_syntax::ExternalPaths,
    pub(crate) client_shell: bool,
    pub(crate) sheets: std::collections::BTreeSet<String>,
    pub(crate) slide: bool,
    preserve_query_order: bool,
    pub(crate) reserve_literals: bool,
    pub(crate) stack_hash: bool,
    numbered_queries: Vec<String>,
    /// Routes the author requires to load separately (LLP 1177.022.000 D3).
    pub(crate) separate: Vec<String>,
}

pub(crate) fn read_options(plan: &mut Plan, manifest: &Json) -> Result<(), String> {
    let opts = &manifest["web_routes"];
    plan.facts.route_options.external_paths = contract::external_paths(manifest)?;
    plan.facts.route_options.preserve_query_order = opts["preserve_query_order"] == true;
    plan.facts.route_options.client_shell = opts["client_shell"] == true;
    plan.facts.route_options.slide = opts["transition"] == "slide";
    if plan.facts.route_options.client_shell && plan.router.is_none() {
        return Err("web_routes.client_shell requires a router at /".into());
    }
    plan.facts.route_options.separate = contract::separate_routes(manifest, plan)?;
    plan.facts.route_options.reserve_literals = opts["reserved_literals"] == true;
    if plan.facts.route_options.reserve_literals {
        if let Some(why) = contract::reserved_literals_refusal(plan) {
            return Err(why.into());
        }
    }
    if let Some(names) = opts["numbered_queries"].as_array() {
        for name in names {
            let base = name.as_str().unwrap_or_default();
            if !plan.query_params.iter().any(|q| plan.str(q.name) == base)
                || plan.route_params.iter().any(|p| plan.str(p.name) == base)
            {
                return Err(format!("Unknown or scoped numbered query {name}"));
            }
            plan.facts.route_options.numbered_queries.push(base.into());
        }
    }
    Ok(())
}

impl CodecSpec {
    /// Build a codec specification from a compiled [`Plan`].
    pub(crate) fn from_plan(plan: &Plan) -> Self {
        let query_name = |q: &exact_plan::QueryParamsRow| plan.str(q.name).to_owned();
        let shared_queries = plan.query_params.iter().map(query_name).collect();
        let stack_parent = super::stack_parent(plan);
        let mut routes: Vec<_> = plan
            .routes
            .iter()
            .map(|r| RouteSpec {
                name: plan.str(r.name).to_owned(),
                pattern: plan.str(r.pattern).to_owned(),
                parent: r.parent.map(|p| p.0),
                stack_parent: stack_parent(r),
                tab: r.tab,
                notfound: r.notfound,
                presentation: r.presentation,
                query_names: Vec::new(),
                required_queries: Vec::new(),
                identity_defaults: Vec::new(),
                types: serde_json::Map::new(),
                static_pages: plan.route_static_pages(r),
            })
            .collect();
        let mut identity_queries = Vec::new();
        for p in &plan.route_params {
            use exact_plan::RouteParamKind::*;
            let row = &mut routes[p.route.0 as usize];
            let name = plan.str(p.name);
            if p.is_query {
                row.query_names.push(name.to_owned());
                if p.required {
                    row.required_queries.push(name.to_owned());
                }
                if p.identity {
                    if !identity_queries.iter().any(|q| q == name) {
                        identity_queries.push(name.to_owned());
                    }
                    row.identity_defaults
                        .push([name.to_owned(), plan.str(p.default_value).to_owned()]);
                }
            }
            let descriptor = match p.kind {
                Text => continue,
                SafeUint => json!("u"),
                SafeInt => json!("i"),
                Bool => json!("b"),
                Enum => json!(plan
                    .str(p.enum_values)
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()),
            };
            row.types.insert(name.to_owned(), descriptor);
        }
        let redirects = plan
            .redirects
            .iter()
            .filter_map(|rd| {
                let target = plan.routes.get(rd.to_route.0 as usize)?;
                let param_map = plan
                    .str(rd.param_map)
                    .split(',')
                    .filter_map(|pair| pair.split_once('='))
                    .map(|(d, s)| (d.to_owned(), s.to_owned()))
                    .collect();
                Some(StaticRedirect {
                    from_pattern: plan.str(rd.from_pattern).to_owned(),
                    to_route: plan.str(target.name).to_owned(),
                    param_map,
                    status: rd.status as u16,
                })
            })
            .collect();
        Self {
            routes,
            shared_queries,
            preserve_query_order: plan.facts.route_options.preserve_query_order,
            reserve_literals: plan.facts.route_options.reserve_literals,
            numbered_queries: plan.facts.route_options.numbered_queries.clone(),
            identity_queries,
            redirects,
            has_splits: !plan.route_splits.is_empty(),
            has_open_window: crate::route_window::enabled(plan),
        }
    }

    pub(crate) fn param_names(&self) -> Vec<String> {
        self.param_names_by(|name| name)
    }

    pub(super) fn param_names_by<'a, K: Eq + std::hash::Hash>(
        &'a self,
        mut key: impl FnMut(&'a str) -> K,
    ) -> Vec<String> {
        use std::collections::HashSet;
        #[cfg(test)]
        use std::hash::{BuildHasherDefault, DefaultHasher};

        #[cfg(not(test))]
        let mut seen = HashSet::new();
        #[cfg(test)]
        let mut seen = HashSet::<_, BuildHasherDefault<DefaultHasher>>::default();
        self.routes
            .iter()
            .flat_map(RouteSpec::path_params)
            .filter(|name| seen.insert(key(name)))
            .map(str::to_owned)
            .collect()
    }

    fn all_query_names(&self) -> Vec<String> {
        let mut names = self.shared_queries.clone();
        for name in self.routes.iter().flat_map(|r| &r.query_names) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    fn has_route_scoped_queries(&self) -> bool {
        self.routes.iter().any(|r| !r.query_names.is_empty())
    }

    pub(crate) fn has_typed_params(&self) -> bool {
        self.routes.iter().any(|r| !r.types.is_empty())
    }
}

pub(crate) fn prelude_encodes(plan: &Plan) -> bool {
    let mut routes = plan.routes.iter();
    !plan.query_params.is_empty()
        || plan.route_params.iter().any(|p| p.is_query)
        || !plan.redirects.is_empty()
        || crate::route_window::enabled(plan)
        || super::tab_contexts(plan)
        || routes.any(|r| r.notfound || parameterized(plan.str(r.pattern)))
}

pub(crate) fn parameterized(pattern: &str) -> bool {
    pattern.split('/').any(|p| p.starts_with(':'))
}

pub(crate) fn split_parts(pattern: &str, notfound: bool) -> Vec<&str> {
    if notfound || pattern == "/" {
        Vec::new()
    } else {
        pattern.trim_start_matches('/').split('/').collect()
    }
}

pub(crate) fn pattern_literals(pattern: &str) -> Vec<Option<String>> {
    pattern
        .split('/')
        .map(|part| (!part.starts_with(':')).then(|| exact_location::decode_url(part, false)))
        .collect()
}

/// Whether the page that a guard names takes the refused address as `next`.
fn takes_next(plan: &Plan, guard: &exact_plan::RouteGuardsRow) -> bool {
    let next = |id| plan.str(id) == "next";
    (plan.route_params.iter()).any(|p| p.route == guard.redirect_to && p.is_query && next(p.name))
        || plan.query_params.iter().any(|q| next(q.name))
}

/// Whether `routePart` keeps the fragment of the opening address for a guard that decides later.
pub(crate) fn keeps_part(plan: &Plan) -> bool {
    crate::resource::sources::guards_wait(plan)
        && plan.route_guards.iter().any(|g| takes_next(plan, g))
}

/// Emit standalone guard admission (`routeGuards`, `routeAdmit`, `routeGuardEnforce`)
/// compiled from full plan predicate bytecode (`plan.route_guards[].predicate`), placed
/// after slot and `resources` declarations in `mutation.rs` so `routeURL` stays pure and
/// free of TDZ (`LLP 1212` D1/D4, `LLP 1212.001` D1/D2/D3).
pub(crate) fn emit_guards(plan: &Plan, reached: &[u32]) -> Result<String, String> {
    let new = guards_new(plan, reached);
    assert_eq!(new, old::emit_guards(plan, reached));
    new
}
fn guards_new(plan: &Plan, reached: &[u32]) -> Result<String, String> {
    if plan.route_guards.is_empty() {
        return Ok(String::new());
    }
    // The tab that the author put a page into; a page beside the tabs opens in any of them.
    let tab_of = |index| {
        std::iter::once(index)
            .chain(super::declared_ancestors(plan, index))
            .find(|&i| plan.routes[i].tab)
            .map(|i| plan.str(plan.routes[i].name))
    };
    let mut by_route = std::collections::BTreeMap::<&str, Vec<String>>::new();
    for g in &plan.route_guards {
        let target = g.redirect_to.0 as usize;
        let predicate = crate::expr::expr(plan, g.predicate)?;
        let resources = comma(plan.route_guard_resources(g).iter());
        let rule = format!(
            "[()=>({predicate})===true,{},{},[{resources}]{}]",
            quote(plan.str(plan.routes[target].pattern)),
            u8::from(takes_next(plan, g)),
            tab_of(target).map_or(String::new(), |name| format!(",{}", quote(name))),
        );
        let route = plan.str(plan.routes[g.route.0 as usize].name);
        by_route.entry(route).or_default().push(rule);
    }
    let rows = by_route
        .iter()
        .map(|(name, rules)| format!("[{},[{}]]", quote(name), rules.join(",")));
    let hold_slot = plan
        .route_hold_slot()
        .and_then(|id| reached.binary_search(&id.0).ok())
        .map(|idx| format!("s{idx}=v;"));
    let settles = crate::resource::sources::guards_wait(plan);
    let reset = super::operations(plan).reset;
    let refusals = super::refusable_tabs(plan);
    let source = select(
        include_str!("route-guards.js"),
        &[
            // A refused first page of another tab resets the router, unless the page that its guard
            // names is open and every other tab stands on its first page. One such page is enough:
            // guards that name two pages would otherwise take turns. The refusal signals the other
            // windows. After a signal sent or heard (`routeRefused`) they know, so a page that is
            // still refused sends no other.
            ("signals", refusals && reset),
            ("fences", reset),
            // A reading of the browser has arrived once its row carries a sequence number.
            ("reads", crate::resource::sources::guards_read(plan)),
            ("part", keeps_part(plan)),
            ("settles", settles),
            ("refusals", refusals),
            // `next` names the page that the visitor asked for, also where a page below it or
            // another tab is the refused one. The page that a guard names can have a guard that
            // reads the router, so `routeGuardEnforce` asks again once that page is open.
            (
                "next",
                plan.route_guards.iter().any(|g| takes_next(plan, g)),
            ),
            ("tabs", plan.routes.iter().any(|row| row.tab)),
            // The compact router has one tab and does not name it.
            ("expanded", super::expanded(plan)),
            // What opens over a refused first page is no sheet, since that page no longer shows.
            // A modal page that is open already stays what it is.
            ("sheets", super::split::declared_sheets(plan)),
        ],
    );
    // A message of another window can arrive before the slots and the guard table exist. Hoist
    // only the binding of `routeAdmit`, so its `typeof` check waits for this assignment.
    let mut js = String::new();
    js.push_script(&source);
    Ok(js
        .replace("/*hold.slot*/", &hold_slot.unwrap_or_default())
        .replace("/*guard.rows*/", &comma(rows)))
}

/// Emit the complete per-app compiled URL prelude directly from `plan`.
pub(crate) fn emit_for_plan(plan: &Plan) -> String {
    emit_codec(&CodecSpec::from_plan(plan))
}

/// Compile a [`CodecSpec`] directly into a compact JavaScript route codec module.
pub(crate) fn emit_codec(spec: &CodecSpec) -> String {
    emit(spec, false)
}

// Only the opening address is observed. Live sessions also read the route
// hierarchy and parameter names when the lists are empty.
pub(crate) fn opening(plan: &Plan) -> String {
    super::emit_url_prelude(plan, || emit(&CodecSpec::from_plan(plan), true))
}

fn emit(spec: &CodecSpec, opening: bool) -> String {
    let new = emit_new(spec, opening);
    assert_eq!(new, old::emit(spec, opening));
    new
}
#[path = "route_codec_old.rs"]
mod old;
pub(super) fn emit_new(spec: &CodecSpec, opening: bool) -> String {
    let param_names = spec.param_names();
    let query_names = spec.all_query_names();
    let has_path_params = !param_names.is_empty();
    let has_queries = !query_names.is_empty();
    let has_fallback = spec.routes.iter().any(|r| r.notfound);
    let has_scoped_queries = spec.has_route_scoped_queries();
    let has_typed = spec.has_typed_params();
    let has_redirects = !spec.redirects.is_empty();
    let has_identity_queries = !spec.identity_queries.is_empty();

    let tab_contexts: Vec<&str> = spec
        .routes
        .iter()
        .filter(|r| r.tab && !r.notfound && r.path_params().next().is_none())
        .filter(|r| r.required_queries.is_empty())
        .map(|r| r.name.as_str())
        .collect();
    let destinations = spec.routes.iter().filter(|r| !r.notfound && !r.tab).count();
    let has_tab_contexts = tab_contexts.len() >= 2 && destinations > 0;
    let share_contexts = has_tab_contexts && destinations > 1;
    let rows: Vec<Json> = spec
        .routes
        .iter()
        .map(|r| {
            let parts = split_parts(&r.pattern, r.notfound);
            let canonical = exact_location::url::canonical(&r.pattern);
            let spell = split_parts(&canonical, r.notfound);
            let mut row = json!({
                "name": r.name,
                "parts": parts,
            });
            if !opening {
                row["parent"] = json!(r.stack_parent);
            }
            if r.notfound {
                row["notfound"] = json!(r.notfound);
            }
            if has_tab_contexts && !r.notfound && !r.tab {
                if !share_contexts {
                    row["contexts"] = json!(tab_contexts);
                }
                let default = super::locations::ancestor_tab(
                    &tab_contexts,
                    r.parent,
                    spec.routes.len(),
                    |idx| {
                        let row = spec.routes.get(idx as usize)?;
                        Some((&row.name, row.parent))
                    },
                );
                if share_contexts || default.is_some() {
                    row["defaultContext"] = json!(default);
                }
            }
            use exact_plan::RoutePresentation::*;
            match r.presentation {
                Push => {}
                Sheet => row["presentation"] = json!("sheet"),
                FullScreen => row["presentation"] = json!("fullscreen"),
                ModalOnCompact => row["presentation"] = json!("modalOnCompact"),
            }
            if r.pattern.contains('%') {
                row["literals"] = json!(pattern_literals(&r.pattern[1..]));
            }
            if spell != parts {
                row["spell"] = json!(spell);
            }
            if has_scoped_queries {
                let mut names: Vec<_> = r.query_names.iter().chain(&spec.shared_queries).collect();
                names.sort_unstable();
                names.dedup();
                row["queries"] = json!(names);
                if !r.required_queries.is_empty() {
                    row["req"] = json!(r.required_queries);
                }
            }
            if !r.types.is_empty() {
                row["types"] = json!(r.types);
            }
            if spec.has_splits {
                let mut anc = Vec::new();
                let mut cur = r.parent;
                for _ in 0..spec.routes.len() {
                    let Some(pi) = cur else {
                        break;
                    };
                    anc.push(pi);
                    cur = spec.routes.get(pi as usize).and_then(|pr| pr.parent);
                }
                if !anc.is_empty() {
                    row["anc"] = json!(anc);
                }
            }
            if !r.identity_defaults.is_empty() {
                row["idQ"] = json!(r.identity_defaults);
            }
            if let Some(pages) = &r.static_pages {
                row["pages"] = json!(pages);
            }
            row
        })
        .collect();
    let has_spelling = rows.iter().any(|row| row.get("spell").is_some());
    // Test the capture marker before decoding. An escaped colon is literal.
    let has_escapes = spec.routes.iter().any(|r| r.pattern.contains('%'));
    let has_static_pages = spec.routes.iter().any(|r| r.static_pages.is_some());

    let mut data = json!({"routeRows": rows});
    let mut keys = vec!["routeRows"];
    if !opening || has_path_params {
        keys.push("paramNames");
        data["paramNames"] = json!(param_names);
    }
    if has_queries {
        keys.push("queryNames");
        data["queryNames"] = json!(query_names);
    }
    if has_redirects {
        let redirect_rows: Vec<Json> = spec
            .redirects
            .iter()
            .map(|rd| {
                let parts = split_parts(&rd.from_pattern, false);
                json!([parts, rd.to_route, rd.param_map, rd.status])
            })
            .collect();
        keys.push("routeRedirects");
        data["routeRedirects"] = Json::Array(redirect_rows);
    }

    if has_identity_queries {
        keys.push("identityQueries");
        data["identityQueries"] = json!(spec.identity_queries);
    }

    let mut js = format!("const {{{}}}=", keys.join(","));
    js.push_str(&crate::sanitize::escape_inline_script(&data.to_string()));
    js.push(';');
    js.push_script(include_str!("route-url-input.js"));
    let encodes = has_path_params
        || has_queries
        || has_fallback
        || has_redirects
        || has_identity_queries
        || spec.has_open_window
        || tab_contexts.len() >= 2;
    js.push_if(encodes, super::ROUTE_ENCODER.trim_end());
    let numbered = !spec.numbered_queries.is_empty();
    let codec = select(
        include_str!("route-codec.js"),
        &[
            ("reserved", spec.reserve_literals && has_path_params),
            ("spelling", has_spelling),
            ("static-pages", has_static_pages),
            ("escaped", has_escapes),
            ("fallback", has_fallback),
            ("literal-first", has_typed && has_path_params),
            ("path-params", has_path_params),
            ("numbered", numbered),
            ("keep-order", spec.preserve_query_order),
            ("redirects", has_redirects),
            ("opening", opening),
            ("shared-contexts", share_contexts),
            ("contexts", has_tab_contexts),
            ("suffixed", has_queries || has_tab_contexts),
            ("queries", has_queries),
            ("scoped", has_scoped_queries),
            // Without queries only path parameters can remain, and only names need sorting.
            ("names-only", !has_queries && !has_typed),
            ("typed", has_typed),
        ],
    );
    let names = |names: Json| crate::sanitize::escape_inline_script(&names.to_string());
    let query_list = choose(has_scoped_queries, "kept", "ordered");
    js.push_script(
        &codec
            .replace("/*query.list*/", query_list)
            .replace("/*numbered.names*/", &names(json!(spec.numbered_queries)))
            .replace("/*context.names*/", &names(json!(tab_contexts))),
    );
    js
}

#[cfg(test)]
#[path = "route_codec_tests.rs"]
pub(super) mod tests;
