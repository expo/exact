//! How a page's script takes over the published document and runs its first turn.
use super::*;
use std::fmt::Write;

/// Where the closing stage finds what this one wrote.
pub(super) struct Boot {
    pub opening: String,
    pub asks: usize,
    pub adopt: usize,
}

/// The end of a start that pauses in the document's own script, before it draws the view (`draw`)
/// and again before its first turn. A page starts at once behind the first-paint guard, when the
/// address, the history or a saved state asks for something else than the document shows, when a
/// guard refuses it, or when a person has used it.
///
/// Input ends the pause: the page starts inside the first event, above every listener of the app,
/// so that event and those after it meet a page that listens. Nothing is held for later. A field can
/// change with no press or key before it, as when the browser fills it in, and it has changed by
/// the first event. If the start put the field back, that event goes on with the person's value. If
/// the start kept it, it has delivered it too, and the event stops.
///
/// The layout of a pause can put the pointer over an element, which hears so only once. So a page
/// that hears `hovers` does not pause where a pointer can hover.
fn paused(guards: bool, hovers: bool, forget: &str, draw: &str) -> String {
    // The recorder ends with the start, also with one that failed.
    let (open, close) = match forget {
        "" => ("", String::new()),
        forget => ("try{", format!("}}finally{{{forget}}}")),
    };
    format!(
        concat!(
            "if(coldMatch&&!document.querySelector('style[data-exact-viewport-pending]'){allowed}",
            "&&!r._log?.length&&!r._picks?.size&&!r.querySelector(':focus'){still}){{",
            "{late}let rows;const ears=new AbortController(),signal=ears.signal,",
            "later=run=>globalThis.scheduler?.postTask?scheduler.postTask(run):setTimeout(run),",
            "start=e=>{{if(signal.aborted)return;ears.abort();const n=e?.target,value=n?.value,checked=n?.checked,edit=/^(input|change)$/.test(e?.type);",
            "{open}activate(rows??{draw});{close}",
            "if((edit||e?.type==='click')&&n.checked!==checked)n.checked=checked;",
            "else if(edit&&value!==undefined)if(n.value!==value)n.value=value;else e.stopPropagation();}};",
            "for(const type of ['pointerdown','mousedown','touchstart','keydown','beforeinput','input','change','submit','click','focusin','visibilitychange'])",
            "document.addEventListener(type,start,{{capture:true,signal}});",
            "addEventListener('pagehide',start,{{signal}});",
            "later(()=>{{if(signal.aborted)return;rows={draw};later(start);}});",
            "}}else activate({draw});",
        ),
        allowed = pick(guards, "&&!r._refused"),
        late = pick(!forget.is_empty(), "r._late=1;"),
        open = open,
        close = close,
        still = pick(hovers, "&&!matchMedia('(any-hover:hover)').matches"),
        draw = draw,
    )
}

pub(super) fn activate(
    plan: &Plan,
    (page, census): (&mut Page, &Census),
    (head, js): (&mut String, &mut String),
    controls: &crate::control::Hooks,
    build: Build,
    (instance_slots, adoption_inputs): (
        &crate::routes::InstanceSlots,
        &crate::viewport_list::Adoption,
    ),
    first: Option<&First>,
    (published, boot_validation): (String, &str),
    locals: bool,
    tools: &str,
) -> Checked<Boot> {
    let Build {
        development,
        routed,
        startup,
        launch,
        platform,
        data_module,
        cold_patch,
        cooperative,
        guards,
        focus,
        persisted,
        component_keys,
        restore_controls,
        fast_adopt,
        ..
    } = build;
    // A guard may read a derive, so the caches and the scopes above must exist.
    let foreign = plan.facts.embed_non_doc.get();
    let waits = crate::resource::sources::guards_wait(plan);
    let part = crate::routes::codec::keeps_part(plan);
    let opening = guards.then(|| crate::routes::requests::guard_opening(foreign, waits, part));
    let mut opening = opening.unwrap_or_default();
    let answers = crate::request_answers::enabled(plan, census);
    let asks = js.len();
    let views = guards && data_module && plan.facts.route_options.client_shell;
    if answers {
        let reader = crate::request_answers::reader(plan, js, views);
        let read = crate::request_answers::READ;
        opening = format!("{read}{opening}{}", pick(guards, read));
        if views {
            js.push_str(&reader);
        } else {
            opening.insert_str(0, &reader);
        }
    }
    if views {
        js.push_str(&crate::routes::requests::opening_views(
            plan, startup, answers,
        ));
    }
    js.push_if(!startup, &opening);
    if plan.facts.tx_split {
        page.boot.writer.relative_to(js.len());
        js.push_str(crate::region_tx::TX_BOOT_MARK);
    }
    let adopt = js.len();
    let projection = adoption_inputs.projection(plan, published);
    let isolated = !cold_patch
        && (!projection.is_empty() || adoption_inputs.initialize || adoption_inputs.restore_window);
    let defer = isolated
        && platform
        && !adoption_inputs.structural
        && !startup
        && !cooperative
        && !routed
        && !controls.activates_early();
    let mut adoption = crate::routes::requests::adopt(plan, answers);
    if isolated {
        let capture = locals.then_some(instance_slots);
        adoption_inputs.wire(plan, (head, js), &projection, defer, capture)?;
        if adoption_inputs.window {
            adoption.patch("adopt(r,view());", "publishedView(adopt);")?;
        } else {
            adoption.patch("view()", "publishedView()")?;
        }
    }
    if guards {
        adoption = crate::routes::requests::unless_refused(&adoption, development);
    }
    let traversal = if data_module && routed {
        crate::routes::requests::EARLY_TRAVERSAL
    } else {
        ("", "")
    };
    if startup {
        page.boot.startup = Some(crate::routes::requests::startup_activation(
            js,
            &adoption,
            launch,
            development,
            crate::route_scroll::places(plan),
            restore_controls,
            page.cold.actions(),
            crate::control::large_presses::forget(page.cold),
            data_module,
            &opening,
            first,
            locals,
            controls,
            traversal,
            tools,
        ));
    } else {
        if !boot_validation.is_empty() {
            let _ = write!(js, "try{{{boot_validation}}}catch(error){{verdict='CommitRefused';turn.error=error;return;}}");
        }
        // Calls share definition keys in the markup until adoption stamps instance keys. So do rows.
        // Without adoption the first turn makes a row again and moves the elements after it, and
        // what a person did there is lost: text, choices, focus. Adoption goes by position, so the
        // first view must be the published one. Restored state changes that view, and a resource
        // counts as pending in the document but not in the first view.
        page.adopts = page.stamp_keys
            && !cold_patch
            && plan.router.is_none()
            && plan.resources.is_empty()
            && !persisted
            && census.fragment.is_none()
            && census.embed.is_none();
        if !cold_patch
            && !component_keys
            && !page.adopts
            && !isolated
            && page.cold.actions()
            && !page.cold.queued
            && !page.deferred_href
            && !crate::projection::nodes::controlled(plan)
            && !focus
            && !platform
            && !crate::world::active_surface_runtime(plan)
            && !routed
        {
            js.push_str("if(r._log?.length");
            js.push_if(development, "||globalThis.exactSessionCold");
            js.push(')');
        }
        if let Some(first) = first {
            js.push_str(traversal.0);
            crate::tx_opt::emit_cold_boot(js, controls, page.cold.actions(), first, traversal.1);
        } else {
            if fast_adopt {
                js.push_str("const coldMatch=!location.search&&!location.hash");
                js.push_if(routed, "&&!(globalThis.navigation?navigation.currentEntry?.getState():history.state)?.router");
                js.push_if(
                    persisted,
                    "&&PERSIST_SLOTS.every(row=>row.saved===persistSnapshot(row.initial))",
                );
                js.push(';');
            }
            if cooperative {
                js.push_str("function activate(rows){const queued=turn.boot;turn.boot=null;if(hidden||!r.isConnected)return false;");
                js.push_if(guards, "if(!r._refused)");
                js.push_str("adopt(r,rows);");
            } else if defer {
                // With no queued press, the first live view can stamp the
                // published rows without running the initializers twice.
                js.push_if(
                    development,
                    "if(globalThis.exactSessionCold)publishedView();",
                );
                js.push_if(development && page.cold.actions(), "else ");
                js.push_if(page.cold.actions(), "if(r._log?.length)publishedView();");
            } else {
                js.push_str(&adoption);
            }
            js.push_if(
                fast_adopt && plan.facts.mounted_refs && focus,
                "mountedReferences([]);",
            );
            js.push_if(plan.facts.worlds.enabled(), "worldStart();");
            js.push_str(traversal.0);
            controls.boot_turn(
                js,
                development,
                platform,
                page.cold.actions(),
                locals,
                traversal.1,
            );
            js.push_if(locals, "publishedLocals=null;");
            if cooperative {
                // The route loader owns the pauses of a shared module and keeps capturing presses
                // until it calls the continuation with the prepared descriptors.
                let view = if isolated { "publishedView" } else { "view" };
                js.push_str("for(const body of queued)turn(body);");
                js.push_str(tools);
                js.push_str("}turn.boot=[];");
                let refused = pick(guards, "r._refused?null:");
                let draw = format!("{refused}{view}()");
                if data_module {
                    write!(js, "const resume=activate.bind(null,{draw});").unwrap();
                    js.push_str(
                        "if(document.currentScript)resume();else return [coldMatch,resume];",
                    );
                } else {
                    let hovers = crate::events::hover(plan)
                        || page.tooltip
                        || crate::tooltip::has_interest(plan);
                    let forget = crate::control::large_presses::forget(page.cold);
                    js.push_str(&paused(guards, hovers, forget, &draw));
                    page.boot.paused = true;
                }
            }
        }
        js.push_if(!cooperative, tools);
        js.push_str("})();</script>");
    }
    Ok(Boot {
        opening,
        asks,
        adopt,
    })
}
