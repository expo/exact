//! Projects each route of a publication to its document. A release build of
//! many routes splits them across threads; each thread owns a plan and census
//! built from the publication's, and the results merge in route order.

use super::*;
use crate::diagnostic::refusal;
use std::collections::BTreeSet;

/// What every route of one publication reads.
#[derive(Clone, Copy)]
pub(crate) struct Shared<'a> {
    pub(crate) options: &'a Build,
    pub(crate) map: &'a contract::SourceMap,
    pub(crate) app: &'a Path,
    pub(crate) routes: &'a [(String, String)],
    pub(crate) shells: &'a BTreeSet<String>,
    pub(crate) all_tabs: &'a tab_keys::Selection,
    pub(crate) control_mode_css: &'a BTreeMap<(String, usize), String>,
    pub(crate) viewport_meta: &'a Result<String, Diagnostic>,
    pub(crate) preview_head: &'a str,
    pub(crate) app_head: &'a str,
    pub(crate) fonts: &'a str,
    pub(crate) title: &'a str,
    pub(crate) lang: &'a str,
    pub(crate) pointer_local_insets: u32,
    pub(crate) edit_measure: bool,
    pub(crate) client_shell: bool,
    pub(crate) cache_session: bool,
    pub(crate) routed: bool,
    pub(crate) drag: bool,
    pub(crate) literal_mode: bool,
    pub(crate) base_live: bool,
    pub(crate) style_candidate: bool,
    pub(crate) development_view: bool,
    pub(crate) snapshot_data: bool,
    pub(crate) tx_split: bool,
    pub(crate) release_single_session: bool,
    pub(crate) request_regions: bool,
    pub(crate) literal_regions: bool,
    pub(crate) baked_stack: bool,
    pub(crate) control_paired_paint: bool,
}

/// What projecting routes publishes, merged in route order.
#[derive(Default)]
pub(crate) struct Out {
    pub(crate) files: BTreeMap<String, Vec<u8>>,
    pub(crate) statuses: BTreeMap<String, u16>,
    pub(crate) tabs_by_document: BTreeMap<String, tab_keys::Script>,
    pub(crate) document_files: BTreeSet<String>,
    pub(crate) route_records: Vec<native_route::RouteRecord>,
    pub(crate) readonly_sites: BTreeSet<usize>,
    pub(crate) control_needs: BTreeMap<String, control::Needs>,
    pub(crate) elements: BTreeMap<String, exact_diag::Range>,
    pub(crate) region_links: BTreeMap<String, Vec<String>>,
    pub(crate) activations: BTreeMap<String, std::ops::Range<usize>>,
    pub(crate) region_scripts: BTreeMap<String, regions::Document>,
    pub(crate) long_list_hints: BTreeMap<String, list_hint::Hint>,
    pub(crate) tx_docs: Vec<region_tx::TxDoc>,
}

/// What only the sequential projection reads.
pub(crate) struct Alone<'a, 'p> {
    pub(crate) snapshot: Option<&'a snapshot::Snapshot>,
    pub(crate) without_drawing: Option<&'a plan::Plan<'p>>,
    pub(crate) readers: &'a mut markup::row::Readers,
}

/// Caches that hold for one plan across its routes.
#[derive(Default)]
pub(crate) struct Caches {
    tabs: BTreeMap<BTreeMap<u32, usize>, tab_keys::Selection>,
    list_hints: list_hint::Cache,
    tx_routes: activation_cache::TxRouteCache,
}

pub(crate) fn project(
    shared: &Shared<'_>,
    plan: &plan::Plan<'_>,
    census: &mut census::Census,
    docs: &[(String, String)],
    alone: Alone<'_, '_>,
    caches: &mut Caches,
    out: &mut Out,
) -> Result<(), Box<Diagnostic>> {
    let Shared {
        options,
        map,
        app,
        routes,
        shells,
        all_tabs,
        control_mode_css,
        viewport_meta,
        preview_head,
        app_head,
        fonts,
        title,
        lang,
        pointer_local_insets,
        edit_measure,
        client_shell,
        cache_session,
        routed,
        drag,
        literal_mode,
        base_live,
        style_candidate,
        development_view,
        snapshot_data,
        tx_split,
        release_single_session,
        request_regions,
        literal_regions,
        baked_stack,
        control_paired_paint,
    } = *shared;
    let Alone {
        snapshot,
        without_drawing,
        readers,
    } = alone;
    let Caches {
        tabs: tab_cache,
        list_hints: list_hint_cache,
        tx_routes: tx_route_cache,
    } = caches;
    let Out {
        files,
        statuses,
        tabs_by_document,
        document_files,
        route_records,
        readonly_sites,
        control_needs,
        elements,
        region_links,
        activations,
        region_scripts,
        long_list_hints,
        tx_docs,
    } = out;
    let timed = || edit_measure.then(edit_timing::start).flatten();
    for (url, file) in docs {
        census.css_sheet.next_doc();
        census.mode_css.clone_from(&control_mode_css);
        let pattern_shell = shells.contains(file) || file == "404.html";
        census.defer_route_links = pattern_shell && census.shared_region_url;
        census.pattern_cover = pattern_shell || !plan.query_params.is_empty() && !url.contains('?');
        census.defer_cover = !routed || request_regions && (!baked_stack || census.pattern_cover);
        census.ink_order = "";
        let previous = census
            .refusals
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let starting = timed();
        let runner = plan.boot(url);
        if starting.is_some() {
            edit_timing::finish(
                starting,
                "boot route",
                json!({"route":url,"nodes":plan.nodes.len()}),
            );
        }
        let projecting = timed();
        let mut own_selection = false;
        let (mut page, route_proof, route_draws, tx_route_name) = runner
            .and_then(|mut runner| {
                if !readers.is_empty() {
                    let bake = markup::row::Bake::prepare(&plan, &runner, std::mem::take(readers))
                        .map_err(projection::unsupported)?;
                    census.row_markup = Some(std::rc::Rc::new(bake));
                }
                if let Some(snapshot) = &snapshot {
                    if snapshot_data {
                        admission::snapshot_data(&plan, &runner, url, map, &app)?;
                    }
                    runner = snapshot.settle(&plan, url, census)?;
                    if snapshot_data && options.development {
                        for id in 0..plan.resources.len() {
                            census.record(format!("resource {id}"), "build");
                        }
                    }
                }
                if census.data_regions {
                    census.route_targets.observe(&plan, &runner);
                }
                let route_draws = plan.facts.drawings.on_route(&plan, &runner)
                    || plan.facts.worlds.on_route(&plan, &runner);
                let proof = (!client_shell
                    && routed
                    && options.fragment.is_none()
                    && census.embed.is_none()
                    && (!options.development || all_tabs.script.is_some())
                    && snapshot.is_none()
                    && !window_mode::enabled(&plan)
                    && !route_draws)
                    .then(|| native_route::prove(&plan, map, &app, url, Some(&runner)));
                let native = proof.as_ref().is_some_and(native_route::Proof::is_static);
                census.native = native && !options.development;
                census.mixed |= census.native;
                let independent = census.native || !routed && !options.development;
                let drawless_plan = without_drawing.filter(|_| independent && !route_draws);
                let document_plan = drawless_plan.unwrap_or(plan);
                census.drawings.clone_from(&document_plan.facts.drawings);
                let base_live = drawless_plan.map_or(base_live, |plan| {
                    (drag || resource::live(plan, snapshot.is_some())) && !literal_mode
                });
                let publishes_runtime = !routed
                    || routes::varies(document_plan, url)
                    || resource::sources::platforms(&plan)
                    || window_mode::enabled(&plan);
                let activates = !census.native && publishes_runtime;
                let grouped = grouped::selected(document_plan);
                let can_change_route = (all_tabs.script.is_some() || grouped)
                    && plan.router.is_some()
                    && !native
                    && publishes_runtime
                    && base_live
                    && (routes::input(&plan) || request_regions)
                    && (!request_regions
                        || pattern_shell
                        || regions::continues(&plan, &runner).map_err(projection::unsupported)?);
                let mut route_arms: Option<BTreeMap<u32, usize>> = None;
                let current;
                let tabs = if all_tabs.script.is_some() && plan.router.is_some() {
                    if can_change_route && !tx_split {
                        all_tabs
                    } else {
                        let arms =
                            route_arms.get_or_insert_with(|| regions::selection(&plan, &runner));
                        current = tab_cache
                            .entry(arms.clone())
                            .or_insert_with(|| tab_keys::select_arms(&plan, arms.clone()))
                            .clone();
                        &current
                    }
                } else {
                    all_tabs
                };
                census.authored_tab_keys.clone_from(&tabs.authored);
                // Sibling templates share the first installed listener.
                let script = if tx_split {
                    tabs.script.and(all_tabs.script)
                } else {
                    tabs.script
                };
                if let Some(script) = script {
                    tabs_by_document.insert(file.clone(), script);
                }
                let mut projection_plan = plan::Plan::for_projection(&plan, runner.plan());
                projection_plan.facts.embed_non_doc.set(
                    census
                        .embed
                        .as_ref()
                        .is_some_and(|e| e.history != route_embed::HistoryMode::Document),
                );
                let live_page = development_view || activates && base_live;
                let tx_route_name = region_tx::TxDoc::prepare_projection_plan(
                    tx_split,
                    release_single_session,
                    &plan,
                    &runner,
                    url,
                    live_page,
                    activates,
                    base_live,
                    options.development,
                    census,
                    !region_scripts.is_empty(),
                    &mut route_arms,
                    tx_route_cache,
                    &mut projection_plan,
                    &mut own_selection,
                );
                let mut page = projection::project_plan(
                    projection_plan,
                    &runner,
                    map,
                    &app,
                    &routes,
                    census,
                    (
                        live_page,
                        style_candidate && (development_view || activates && snapshot.is_none()),
                    ),
                )?;
                if census.shared_region_url && pattern_shell && page.activation_view.is_some() {
                    page.region_draft = Some(
                        regions::Draft::settled(&plan, &runner).map_err(projection::unsupported)?,
                    );
                }
                if grouped {
                    let writes_router = (options.development || activates && base_live)
                        && document_plan
                            .router
                            .is_some_and(|id| active::writable(document_plan).contains(&id.0));
                    // The development surface can open any declared route in place.
                    let development_open = options.development && document_plan.router.is_some();
                    page.grouped_style = grouped::document_sheet(
                        document_plan,
                        &runner,
                        can_change_route || writes_router || development_open,
                    );
                }
                if !options.development && options.fragment.is_none() {
                    let arms = route_arms.get_or_insert_with(|| regions::selection(&plan, &runner));
                    list_hint::collect_cached(
                        &plan,
                        arms,
                        map,
                        &app,
                        file,
                        list_hint_cache,
                        long_list_hints,
                    );
                }
                Ok((page, proof, route_draws, tx_route_name))
            })
            .map_err(|mut d| {
                if file == "404.html" {
                    d.message = format!("Authored notfound route: {}", d.message);
                }
                d
            })?;
        if projecting.is_some() {
            edit_timing::finish(
                projecting,
                "project route",
                json!({
                    "route":url,"scratch_html":page.html.len(),"ranges":page.elements.len(),
                    "sites":census.sites.len(),"style_records":census.styles.len()
                }),
            );
        }
        let comparing = timed();
        if file == "404.html" {
            for (key, d) in &mut census.refusals {
                if !previous.contains(key) {
                    d.message = format!("Authored notfound route: {}", d.message);
                }
            }
        }
        if let Some(status) = page.head.status {
            statuses.insert(file.clone(), status);
        }
        let root_css = if page.root_height {
            projection::styles::ROOT_CHAIN
        } else if routes::joined(&plan) {
            "html,body{height:100%}"
        } else {
            ""
        };
        let paint_scheme =
            page.paired_paint || control_paired_paint || census.edit_scheme != "light dark";
        if paint_scheme && census.edit_scripts.is_some() {
            census.paired_documents.insert(file.clone());
        }
        let scheme = (paint_scheme || !page.grouped_style.is_empty()).then_some(census.edit_scheme);
        let mode_css = census.mode_css.values().cloned().collect::<String>();
        if census.edit_scripts.is_some() && !mode_css.is_empty() {
            census.edit_mode_css.insert(file.clone(), mode_css.clone());
        }
        let viewport = if page.viewport_activation {
            resource::sources::paint_guard(
                census.fragment.is_none(),
                page.viewport_reads
                    .as_ref()
                    .unwrap_or_else(|| plan.viewport_reads()),
                page.autofocus,
            )
            .map_err(|why| {
                refusal(
                    diagnostic::STATIC,
                    why,
                    "Preserve the platform activation guard",
                )
            })?
        } else {
            String::new()
        };
        page.host_head.push_str(&preview_head);
        app_head.clone_into(&mut page.app_head);
        let viewport_meta = viewport_meta.as_ref().map_err(Clone::clone)?;
        if let Some(scripts) = &mut census.edit_scripts {
            scripts.route(
                file,
                [
                    &viewport,
                    viewport_meta,
                    &page.request_head.html,
                    &page.shape_data,
                    page.edit_activation.as_deref().unwrap_or(&page.activation),
                ],
                tabs_by_document.get(file).copied(),
            );
        }
        use projection::styles::{html_css, local_insets, HtmlCss};
        let (pointer, sizes) = census.pointer.sheets();
        let mut layout_css =
            census.layout_defaults.css() + html_css(&mode_css, HtmlCss::StyleElement).as_ref();
        census.css_sheet.apply_doc(
            &mut layout_css,
            page.covered,
            !page.drag_style.is_empty(),
            !census.sites.is_empty(),
            census.paint.is_some(),
        );
        plan.facts.replies.style(&mut layout_css);
        for rule in census.control_paint.values() {
            layout_css.push_str(html_css(rule, HtmlCss::StyleElement).as_ref());
        }
        layout_css.push_str(html_css(pointer, HtmlCss::StyleElement).as_ref());
        layout_css.push_str(html_css(&page.part_style, HtmlCss::StyleElement).as_ref());
        let sheets = if census.embed.is_none() && census.fragment.is_none() {
            routes::split::sheet_style(&plan)
        } else {
            ""
        };
        layout_css.push_str(sheets);
        layout_css.push_str(html_css(&page.animation_style, HtmlCss::StyleElement).as_ref());
        layout_css.push_str(html_css(&page.grouped_style, HtmlCss::StyleElement).as_ref());
        layout_css.push_str(html_css(&page.drag_style, HtmlCss::StyleElement).as_ref());
        if page.destructive_ink {
            let button_scheme =
                (scheme.is_none() && census.scheme_cookie.is_none()).then_some(census.edit_scheme);
            layout_css.push_str(&projection::props::destructive::stylesheet(button_scheme));
        }
        let insets = census.local_insets
            | pointer_local_insets
            | projection::styles::reads_local_inset(&page.grouped_style);
        if insets != 0 {
            let selector = options.fragment.as_ref().map_or(":root", |_| ":scope");
            local_insets(&mut layout_css, selector, insets, !sheets.is_empty());
        }
        let cover = page.covered || census.embed.is_some() && routes::joined(&plan);
        let route_css = if cover && page.split_style.is_empty() {
            output::covering_css(output::plan_has_tabpanel(&plan))
        } else {
            &page.split_style
        };
        let mut root_css = format!("{root_css}{layout_css}{route_css}{fonts}");
        if let Some(scheme) = scheme {
            output::append_scheme(&mut root_css, scheme);
        }
        let editable_sheet = census.edit_scripts.is_some() && options.fragment.is_none();
        if editable_sheet {
            census.edit_sheets.insert(file.clone(), root_css.clone());
        }
        if census.edit_only {
            if comparing.is_some() {
                edit_timing::finish(
                    comparing,
                    "collect script parts and viewport policy",
                    json!({"route":url}),
                );
            }
            continue;
        }
        if !viewport.is_empty() {
            page.html.insert_str(0, &viewport);
        }
        let html = if let Some(embed) = &census.embed {
            embed_build::bundle_module(&plan, &page, &root_css, embed, census.app_id.as_deref())
        } else if let Some(root) = &options.fragment {
            embed_build::fragment_document(root, scheme, &mode_css, &layout_css, &page.html)
        } else {
            output::open_document(
                title,
                lang,
                &page,
                (census.ink_order, &root_css, sizes),
                viewport_meta,
                editable_sheet,
            )
        };

        if !options.development && options.fragment.is_none() && snapshot.is_none() {
            route_records.push(native_route::RouteRecord::new(
                url.clone(),
                file.clone(),
                route_proof,
                route_draws,
                window_mode::enabled(&plan),
                &page,
                !viewport.is_empty(),
            ));
        }
        if page
            .control_hooks
            .as_ref()
            .is_some_and(|h| h.event_dispatch().is_some())
        {
            readonly_sites.extend(page.control_needs.readonly_sites());
        }
        if page.control_needs.early_input.is_some() || !page.control_needs.union.is_empty() {
            control_needs.insert(file.clone(), page.control_needs);
        }
        for (path, range) in page.elements {
            elements.insert(format!("{url}#{path}"), range);
        }
        if !page.region_links.is_empty() {
            region_links.insert(file.clone(), page.region_links);
        }
        if (page.activation_module || cache_session) && !page.activation.is_empty() {
            activations.insert(file.clone(), html.len() - page.activation.len()..html.len());
        }
        if census.split_regions {
            if let Some(view) = page.activation_view {
                region_scripts.insert(
                    file.clone(),
                    regions::Document {
                        cold: page.cold,
                        rebind_controls: page.rebind_controls,
                        activation: html.len() - page.activation.len()..html.len(),
                        shape_bytes: if literal_regions {
                            page.shape_data.len()
                        } else {
                            0
                        },
                        view,
                        edits: page.region_edits,
                        sites: page.region_sites,
                        covered: page.covered,
                        pattern_shell,
                        deferred_href: page.deferred_href,
                        draft: page.region_draft,
                        own_selection,
                        early_controls: page
                            .control_hooks
                            .as_ref()
                            .is_some_and(|hooks| hooks.activates_early()),
                    },
                );
            }
        }
        region_tx::TxDoc::record(
            tx_docs,
            tx_route_name,
            &page.activation,
            url,
            file,
            tabs_by_document.contains_key(file),
        );
        if census.embed.is_none() {
            document_files.insert(file.clone());
        }
        files.insert(file.clone(), html.into_bytes());
    }
    Ok(())
}

/// How many threads project the routes: one unless a release build has 16 or
/// more routes and nothing that carries state from one route to the next.
pub(crate) fn threads(
    plan: &plan::Plan<'_>,
    census: &census::Census,
    shared: &Shared<'_>,
    readers: bool,
    snapshot: bool,
) -> usize {
    // The seeds that rebuild routing state count it in the publication's own cells.
    #[cfg(test)]
    if census.publication_work.disable_parallel_routes
        || census.publication_work.rebuild_router
        || census.publication_work.rebuild_evaluation_router
        || census.publication_work.rebuild_location_table
        || census.publication_work.rebuild_view_index
        || census.scan_route_patterns
        || census.omit.is_some()
    {
        return 1;
    }
    let sequential = shared.routes.len() < 16
        || shared.edit_measure
        || shared.options.development
        || shared.options.fragment.is_some()
        || census.embed.is_some()
        || snapshot
        || !readers
        || census.edit_scripts.is_some()
        || census.paint.is_some()
        || census.shadow_edit.is_some()
        || census.shared_region_url
        || census.data_regions
        || plan.facts.drawings.enabled()
        || shared.viewport_meta.is_err();
    if sequential {
        return 1;
    }
    std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(8)
        .min(shared.routes.len() / 4)
}

/// Projects the routes on `threads` threads, each over a contiguous run of routes.
pub(crate) fn project_parallel(
    shared: &Shared<'_>,
    plan: &plan::Plan<'_>,
    census: &mut census::Census,
    threads: usize,
    out: &mut Out,
) -> Result<(), Box<Diagnostic>> {
    let plan_config = plan.worker_config();
    let census_config = census.worker_config();
    let raw: &exact_plan::Plan = plan;
    let routing = plan.shared_routing();
    let checked_locations = plan
        .locations
        .expect("a publication plan checks its locations")
        .checked(plan);
    #[cfg(all(test, debug_assertions))]
    let work = &census.publication_work.routing;
    let chunk = shared.routes.len().div_ceil(threads);
    let results = std::thread::scope(|scope| {
        let handles = shared
            .routes
            .chunks(chunk)
            .enumerate()
            .map(|(thread, docs)| {
                let (plan_config, census_config) = (&plan_config, &census_config);
                let (routing, checked_locations) = (&routing, &checked_locations);
                scope.spawn(move || {
                    let mut plan = plan_config.build(raw);
                    #[cfg(all(test, debug_assertions))]
                    if let Some(work) = work {
                        work.projection_threads
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        plan.facts.publication_work = std::rc::Rc::new(census::PublicationWork {
                            routing: Some(work.clone()),
                            ..Default::default()
                        });
                    }
                    let router_cache = routing.router_cache();
                    plan.router_cache = Some(&router_cache);
                    plan.facts.snapshot_index = routing.index();
                    plan.facts.view = routing.view();
                    let locations = routes::CheckedLocations::checked(checked_locations.clone());
                    plan.locations = Some(&locations);
                    let mut census = census_config.build(thread);
                    let alone = Alone {
                        snapshot: None,
                        without_drawing: None,
                        readers: &mut Default::default(),
                    };
                    let mut part = Out::default();
                    project(
                        shared,
                        &plan,
                        &mut census,
                        docs,
                        alone,
                        &mut Caches::default(),
                        &mut part,
                    )?;
                    Ok((part, census.into_worker_delta()))
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a route projection thread panicked"))
            .collect::<Vec<Result<_, Box<Diagnostic>>>>()
    });
    for (index, result) in results.into_iter().enumerate() {
        let (part, mut delta) = result?;
        let sheet = std::mem::take(&mut delta.css_sheet);
        census.css_sheet.merge(sheet, index * chunk);
        census.merge_worker(delta);
        out.merge(part);
    }
    Ok(())
}

impl Out {
    fn merge(&mut self, part: Self) {
        self.files.extend(part.files);
        self.statuses.extend(part.statuses);
        self.tabs_by_document.extend(part.tabs_by_document);
        self.document_files.extend(part.document_files);
        self.route_records.extend(part.route_records);
        self.readonly_sites.extend(part.readonly_sites);
        self.control_needs.extend(part.control_needs);
        self.elements.extend(part.elements);
        self.region_links.extend(part.region_links);
        self.activations.extend(part.activations);
        self.region_scripts.extend(part.region_scripts);
        self.long_list_hints.extend(part.long_list_hints);
        self.tx_docs.extend(part.tx_docs);
    }
}
