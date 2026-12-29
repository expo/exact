//! The two compiles of a program whose target leaves out arms of `exactPage().platform`
//! conditions (LLP 1258.003 D4).

use super::*;
use contract_syntax::Expr;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(test)]
static TEST_FORCE_SERIAL: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
static TEST_WORKER_FIRED: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static TEST_RETRIED_COUNT: AtomicUsize = AtomicUsize::new(0);

/// The program for one target, from a whole program that a language check accepted.
pub(crate) struct CheckedSelection {
    target: Option<String>,
    manifest: Vec<u8>,
    whole: File,
    file: Box<File>,
}

/// Compile a loaded program. When its target leaves out some arms, the whole program is compiled
/// first, for no host: that checks every arm as a check without a host does (LLP 1258.003 D4).
/// `exact check` checks and then admits in one session: its check is the compile for no host, and
/// its admission takes the selected program from it. A target that refuses only the selected
/// program compiles the whole one: a route can name a scroller of an arm that is left out.
/// What only the target warns about comes from the admission then.
#[allow(clippy::too_many_arguments)]
pub(super) fn compile_loaded_lowered_with_holes(
    cx: &mut CompileCx<'_>,
    path: &Path,
    app_root: &Path,
    file: File,
    mut sources: sources::Sources,
    target: Target<'_>,
    mut warned: Option<&mut Vec<CompileError>>,
    holes_out: Option<&mut TypedHoles>,
    refused: &mut sources::Refused,
) -> Result<(LoweredPlan, Option<SourceMap>), Vec<CompileError>> {
    let checked = cx.checked.take();
    let admitting = checked.is_some();
    cx.selected = sources.selected.take();
    if cx.selected.is_none() {
        return compile_loaded_once(
            cx, path, app_root, file, sources, target, warned, holes_out, refused,
        );
    }
    let checking = holes_out.is_some();
    let known = checked.filter(|checked| {
        !checking
            && checked.target == cx.page_target
            && checked.manifest == sources.manifest_bytes
            && checked.whole == file
    });
    let mut early = None;
    let selected = if let Some(known) = known {
        cx.selected = None;
        known.file
    } else {
        let (capture, surfaces, profile, port, tier, _) = target;
        // The last plan and the design server's state belong to the selected program.
        let kept = (cx.cache.take(), cx.retention.take());
        // Retry can change the inferred types. Only the first attempt may overlap;
        // discard its speculative output if the whole program has to retry.
        let can_parallel = !checking;
        #[cfg(test)]
        let can_parallel = can_parallel && !TEST_FORCE_SERIAL.load(Ordering::SeqCst);
        let whole = if can_parallel {
            let (mut sel_cache, sel_ret) = kept;
            let orig_ret = sel_ret.clone();
            let orig_plan_hits = sel_cache.as_deref().map(|c| c.stats().plan_hits);
            let sel_sources = sources.clone();
            let sel_warn = warned.is_some() || admitting;
            let sel_policy = cx.policy.clone();
            let sel_overlays = cx.contract_overlays.clone();
            let sel_design_overlay = cx.design_overlay.clone();
            let sel_preview = cx.preview.clone();
            let sel_design_app = cx.design_app.clone();
            let sel_verification_entry = cx.verification_entry.clone();
            let sel_page_target = cx.page_target.clone();
            let sel_hostless = cx.hostless;
            let sel_authored_test = cx.authored_test;
            let sel_observe = cx.observed_paths.is_some();
            let (tx, rx) = std::sync::mpsc::sync_channel::<Box<File>>(1);
            let (whole, worker_out) = std::thread::scope(|s| {
                // Match `stack::with_compiler_stack` (8 MiB) so deep component trees never
                // overflow the default 2 MiB Rust worker thread stack.
                let worker = std::thread::Builder::new()
                    .name("contract-selected".into())
                    .stack_size(8 * 1024 * 1024)
                    .spawn_scoped(s, move || {
                    let Ok(ready) = rx.recv() else {
                        return (None, sel_cache, sel_ret);
                    };
                    #[cfg(test)]
                    TEST_WORKER_FIRED.fetch_add(1, Ordering::SeqCst);
                    let mut own = Vec::new();
                    let mut observed = Vec::new();
                    let mut sel_cx = CompileCx {
                        contract_overlays: sel_overlays,
                        design_overlay: sel_design_overlay,
                        preview: sel_preview,
                        design_app: sel_design_app,
                        policy: sel_policy,
                        cache: sel_cache.as_deref_mut(),
                        retention: sel_ret,
                        authored_test: sel_authored_test,
                        hostless: sel_hostless,
                        page_target: sel_page_target,
                        verification_entry: sel_verification_entry,
                        observed_paths: sel_observe.then_some(&mut observed),
                        ..CompileCx::empty()
                    };
                    let res = compile_loaded_once(
                        &mut sel_cx,
                        path,
                        app_root,
                        *ready,
                        sel_sources,
                        target,
                        sel_warn.then_some(&mut own),
                        None,
                        &mut sources::Refused::default(),
                    );
                    let ret = sel_cx.retention.take();
                    drop(sel_cx);
                    (Some((res, own, observed)), sel_cache, ret)
                })
                .expect("spawn selected compiler worker");
                // Ensure the sender is dropped on panic as well as normal exit so `rx.recv()`
                // never deadlocks when `std::thread::scope` joins the worker.
                struct DropSender<'a, 'b>(&'a mut CompileCx<'b>);
                impl Drop for DropSender<'_, '_> {
                    fn drop(&mut self) {
                        self.0.selected_ready_tx = None;
                    }
                }
                cx.selected_ready_tx = Some(tx);
                cx.selected_retried = false;
                let whole = {
                    let guard = DropSender(cx);
                    compile_loaded_once(
                        guard.0,
                        path,
                        app_root,
                        file.clone(),
                        sources.clone(),
                        (capture, surfaces, profile, port, tier, None),
                        warned.as_deref_mut(),
                        holes_out,
                        refused,
                    )
                };
                let out = match worker.join() {
                    Ok(out) => out,
                    Err(payload) => std::panic::resume_unwind(payload),
                };
                (whole, out)
            });
            let (maybe_early, c, r) = worker_out;
            cx.cache = c;
            #[cfg(test)]
            if cx.selected_retried {
                TEST_RETRIED_COUNT.fetch_add(1, Ordering::SeqCst);
            }
            if cx.selected_retried || whole.is_err() {
                cx.retention = orig_ret;
                if let Some(cache) = cx.cache.as_deref_mut() {
                    // Discard any speculative lowered plan/hints written by the worker when
                    // whole retried or failed.
                    if maybe_early.is_some() {
                        cache.lowered = None;
                    }
                    if let Some(hits) = orig_plan_hits {
                        cache.set_plan_hits(hits);
                    }
                }
                early = None;
            } else {
                cx.retention = r;
                early = maybe_early;
            }
            whole
        } else {
            let whole = compile_loaded_once(
                cx,
                path,
                app_root,
                file.clone(),
                sources.clone(),
                (capture, surfaces, profile, port, tier, None),
                warned.as_deref_mut(),
                holes_out,
                refused,
            );
            (cx.cache, cx.retention) = kept;
            whole
        };
        // The compile for the target gives this advice, or not when the target refuses `delete=`.
        if let Some(warned) = warned.as_deref_mut().filter(|_| cx.page_target.is_some()) {
            warned.retain(|warning| warning.id != "lower-row-delete-button");
        }
        let selected = cx.selected.take().expect("only this function takes it");
        if checking {
            if whole.is_ok() && refused.data_words.is_empty() {
                cx.checked = Some(CheckedSelection {
                    target: cx.page_target.clone(),
                    manifest: sources.manifest_bytes,
                    whole: file,
                    file: selected,
                });
            }
            return whole;
        }
        whole?;
        selected
    };
    let mut own = Vec::new();
    let (refuse_whole, mut took_whole) = (cx.refuse_whole, false);
    let early_res = early.map(|(res, early_own, obs)| {
        if let Some(paths) = &mut cx.observed_paths {
            paths.extend(obs);
        }
        own = early_own;
        res
    });
    let mut compile = |file, sources, own: &mut Vec<CompileError>| {
        compile_loaded_once(
            cx,
            path,
            app_root,
            file,
            sources,
            target,
            (warned.is_some() || admitting).then_some(own),
            None,
            &mut sources::Refused::default(),
        )
    };
    let first = early_res.unwrap_or_else(|| compile(*selected, sources.clone(), &mut own));
    let result = first.or_else(|errors| {
        if refuse_whole {
            return Err(errors);
        }
        own.clear();
        let mut sources = sources;
        sources.select_map_layers(&file);
        let whole = compile(file, sources, &mut own).inspect(|_| took_whole = true);
        whole.map_err(|_| errors)
    });
    cx.took_whole = took_whole;
    // Leaving out an arm adds no list steps. The compile of the whole program names their limits,
    // and a check groups them by input.
    own.retain(|warning| warning.id != "lower-termination-bound");
    if let Some(warned) = warned {
        own.retain(|warning| !warned.contains(warning));
        warned.append(&mut own);
    } else {
        cx.target_warnings = own;
    }
    result
}

/// [`declare_inferred_types`] from the whole program, for a reader that does not lower it.
pub(crate) fn infer_selected_types(
    selected: &mut File,
    whole: &File,
    strings: Option<std::sync::Arc<contract_types::strings::Strings>>,
) {
    let style = contract_lower::tags::style;
    if let Ok(checked) = contract_types::check_all_for_verification(whole, style, strings) {
        declare_inferred_types(selected, &checked);
    }
}

/// Write the types that `checked` inferred into the declarations of `selected` that name none. An
/// arm that is left out can hold the only call or write that settles one.
pub(super) fn declare_inferred_types(selected: &mut File, checked: &contract_types::Checked<'_>) {
    let written = |ty: &contract_types::Ty, span| {
        let ty = Some(ty).filter(|ty| ty.is_complete())?;
        previews::ty_to_type_expr(ty, span)
    };
    // The types of the root follow its expansion, which has the router before its states.
    let root = std::iter::once(&checked.expanded.root);
    let components = root.chain(checked.file.components.iter().skip(1));
    for (component, types) in components.zip(&checked.types.components) {
        let mut owners = selected.components.iter_mut();
        let Some(owner) = owners.find(|c| c.name == component.name) else {
            continue;
        };
        for (action, params) in component.actions.iter().zip(&types.actions) {
            let Some(own) = owner.actions.iter_mut().find(|a| a.name == action.name) else {
                continue;
            };
            for (param, ty) in own.params.iter_mut().zip(params) {
                param.ty = param.ty.take().or_else(|| written(ty, param.span));
            }
        }
        for (state, ty) in component.states.iter().zip(&types.slots) {
            let empty = matches!(&state.expr, Expr::None(_))
                || matches!(&state.expr, Expr::List(items, _) if items.is_empty());
            let own = owner.states.iter_mut().find(|s| s.name == state.name);
            if let (Some(own), Some(ty)) = (own.filter(|_| empty), written(ty, state.span)) {
                own.expr = Expr::Typed(Box::new(state.expr.clone()), ty, state.span);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static SERIAL_LOCK: Mutex<()> = Mutex::new(());

    fn run_target(
        path: &Path,
        source: &str,
        target: &str,
        force_serial: bool,
    ) -> (Result<exact_plan::Plan, Vec<CompileError>>, Vec<CompileError>, usize) {
        TEST_FORCE_SERIAL.store(force_serial, Ordering::SeqCst);
        TEST_WORKER_FIRED.store(0, Ordering::SeqCst);
        let mut session = crate::CompileSession::new();
        session.set_contract_overlay(path, source);
        let mut warnings = Vec::new();
        let res = session.with_cx(|cx| {
            cx.page_target = Some(target.to_owned());
            super::compile_publication_in(
                cx,
                path,
                None,
                contract_lower::CaptureSites::Publication { omissions: false },
                false,
                Some(target),
                Some(&mut warnings),
                None,
            )
            .map(|(lowered, _)| match lowered {
                contract_lower::LoweredPlan::Ordinary(plan) => plan,
                contract_lower::LoweredPlan::Collection(..) => panic!("unexpected collection"),
            })
        });
        let fired = TEST_WORKER_FIRED.load(Ordering::SeqCst);
        TEST_FORCE_SERIAL.store(false, Ordering::SeqCst);
        (res, warnings, fired)
    }

    fn diag_sig(errors: &[CompileError]) -> Vec<(String, String, u32, u32)> {
        errors
            .iter()
            .map(|e| (e.id.clone(), e.message.clone(), e.span.line, e.span.col))
            .collect()
    }

    #[test]
    fn parallel_selected_worker_fires_and_matches_serial() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state chosen = none
  action pick:
    chosen = some("one")
  view:
    column:
      if page.platform == "web":
        button "Pick" press=pick
        text "Web"
      else:
        text "Native"
        match chosen:
          case some(v):
            text v
          case none:
            text "Empty"
"#;
        let path = Path::new("app.contract");
        let (par_res, par_warn, fired) = run_target(path, source, "ios", false);
        let par_plan = par_res.expect("parallel compile succeeded");
        assert_eq!(fired, 1, "parallel selected worker must fire once");
        let (ser_res, ser_warn, ser_fired) = run_target(path, source, "ios", true);
        assert_eq!(ser_fired, 0);
        let ser_plan = ser_res.expect("serial compile succeeded");
        assert_eq!(par_plan.page_platform(), Some("ios"));
        assert_eq!(par_plan.strings, ser_plan.strings);
        assert_eq!(diag_sig(&par_warn), diag_sig(&ser_warn));
    }

    #[test]
    fn parallel_selected_no_deadlock_when_whole_fails_before_types() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Fails in type checking (`type-unknown-name`), before `declare_inferred_types` sends.
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state flag = missing
  view:
    column:
      if page.platform == "web":
        text "Web"
      else:
        text "Native"
"#;
        let path = Path::new("app.contract");
        let run_admit = |force_serial: bool| {
            TEST_FORCE_SERIAL.store(force_serial, Ordering::SeqCst);
            TEST_WORKER_FIRED.store(0, Ordering::SeqCst);
            let mut session = crate::CompileSession::new();
            session.set_contract_overlay(path, source);
            let mut files = BTreeMap::new();
            let res = session.check_target(path, Some("ios"), &mut files);
            let fired = TEST_WORKER_FIRED.load(Ordering::SeqCst);
            TEST_FORCE_SERIAL.store(false, Ordering::SeqCst);
            (res, fired)
        };
        let (par_res, fired) = run_admit(false);
        let par_err = match par_res {
            Err(e) => e,
            Ok(_) => panic!("expected type error, got Ok (fired={fired})"),
        };
        assert_eq!(fired, 0, "worker must unblock cleanly without firing on type error");
        let (ser_res, _) = run_admit(true);
        let ser_err = ser_res.err().expect("serial type error in dropped arm must fail");
        assert_eq!(diag_sig(&par_err), diag_sig(&ser_err));
        assert_eq!(par_err[0].id, "type-unknown-name");
    }

    #[test]
    fn parallel_selected_matches_serial_on_target_only_refusal() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Whole program succeeds; selected android compile refuses `toolbarPlacement="search"`.
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state all = false
  action toggle:
    all = !all
  view:
    column:
      if page.platform == "android":
        input id="q" type="search" aria-label="Find"
        button "All" aria-pressed=all aria-controls="q" toolbarPlacement="search" press=toggle
"#;
        let path = Path::new("app.contract");
        let run_admit = |force_serial: bool| {
            TEST_FORCE_SERIAL.store(force_serial, Ordering::SeqCst);
            TEST_WORKER_FIRED.store(0, Ordering::SeqCst);
            let mut session = crate::CompileSession::new();
            session.set_contract_overlay(path, source);
            let mut files = BTreeMap::new();
            let res = session.check_target(path, Some("android"), &mut files);
            let fired = TEST_WORKER_FIRED.load(Ordering::SeqCst);
            TEST_FORCE_SERIAL.store(false, Ordering::SeqCst);
            (res, fired)
        };
        let (par_res, fired) = run_admit(false);
        assert_eq!(fired, 1, "worker must fire for target-only refusal");
        let (ser_res, _) = run_admit(true);
        let par_err = par_res.err().expect("android target must refuse search placement");
        let ser_err = ser_res.err().expect("serial android target must refuse search placement");
        assert_eq!(diag_sig(&par_err), diag_sig(&ser_err));
    }

    #[test]
    fn parallel_selected_overlaps_on_parted_slot_and_matches_serial() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Realistic component pattern: wrapper with `children` inside `if` triggers `inlines_shared_calls`.
        let parted_slot = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  view:
    column:
      Panel(open=true):
        if page.platform == "web":
          text "Web"
        else:
          text "Native"

component Panel(open: bool):
  slot
  view:
    if open:
      column:
        children
"#;
        let path = Path::new("app.contract");
        let (res, warn, fired) = run_target(path, parted_slot, "ios", false);
        let par_plan = res.expect("parallel parted-slot compile succeeded");
        assert_eq!(fired, 1, "parted slot should now overlap on first try");
        let (ser_res, ser_warn, _) = run_target(path, parted_slot, "ios", true);
        let ser_plan = ser_res.expect("serial parted-slot compile succeeded");
        assert_eq!(par_plan.strings, ser_plan.strings);
        assert_eq!(diag_sig(&warn), diag_sig(&ser_warn));
    }

    #[test]
    fn parallel_selected_no_extra_compile_when_parted_slot_fails_types() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // `inlines_shared_calls=true` AND type error: worker must never fire on either try.
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state bad = missing
  view:
    column:
      Panel(open=true):
        if page.platform == "web":
          text "Web"
        else:
          text "Native"

component Panel(open: bool):
  slot
  view:
    if open:
      column:
        children
"#;
        let path = Path::new("app.contract");
        let (par_res, par_warn, fired) = run_target(path, source, "ios", false);
        assert_eq!(fired, 0, "failed parted-slot compile must not launch extra worker work");
        let (ser_res, ser_warn, _) = run_target(path, source, "ios", true);
        assert_eq!(diag_sig(&par_res.unwrap_err()), diag_sig(&ser_res.unwrap_err()));
        assert_eq!(diag_sig(&par_warn), diag_sig(&ser_warn));
    }

    #[test]
    fn parallel_selected_cache_reuse_and_observed_paths_match_serial() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  view:
    column:
      if page.platform == "web":
        text "Web"
      else:
        text "Native"
"#;
        let path = Path::new("app.contract");
        let run_twice = |force_serial: bool| {
            TEST_FORCE_SERIAL.store(force_serial, Ordering::SeqCst);
            TEST_WORKER_FIRED.store(0, Ordering::SeqCst);
            let mut session = crate::CompileSession::for_target(Some("ios"));
            session.set_contract_overlay(path, source);
            let mut obs1 = Vec::new();
            let p1 = session
                .observe_source_paths(|s| s.compile_path(path))
                .0
                .expect("first compile");
            let (_, paths1) = session.observe_source_paths(|s| s.compile_path(path));
            obs1.extend(paths1);
            let hits = session.cache_stats().plan_hits;
            let fired = TEST_WORKER_FIRED.load(Ordering::SeqCst);
            TEST_FORCE_SERIAL.store(false, Ordering::SeqCst);
            (p1.strings, obs1, hits, fired)
        };
        let (par_str, par_obs, par_hits, par_fired) = run_twice(false);
        let (ser_str, ser_obs, ser_hits, ser_fired) = run_twice(true);
        assert_eq!(par_fired, 2, "worker fires on both compiles");
        assert_eq!(ser_fired, 0);
        assert_eq!(par_str, ser_str);
        assert_eq!(par_obs, ser_obs, "observed paths must match serial");
        assert_eq!(par_hits, ser_hits, "warm plan_hits must match serial");
        assert!(par_hits >= 1, "second compile must hit lowered plan cache");
    }

    #[test]
    fn parallel_selected_retries_keyed_call_and_matches_serial_errors() {
        let _guard = SERIAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Triggers `lower-component-key` during whole lowering, exercising `or_keyed` retry
        // after `declare_inferred_types` has already run on try 1.
        let source = r#"type Page = { platform: string }

component App:
  resource page = exactPage() as shape Page
  state selected = 1
  view:
    column:
      if page.platform == "web":
        text "Web"
      else:
        text "Native"
        Card() key=selected

component Card:
  view:
    scroll:
      text "x"
"#;
        let path = Path::new("app.contract");
        TEST_RETRIED_COUNT.store(0, Ordering::SeqCst);
        let (par_res, par_warn, _fired) = run_target(path, source, "ios", false);
        let retried = TEST_RETRIED_COUNT.load(Ordering::SeqCst);
        assert_eq!(retried, 1, "keyed-call failure must exercise or_keyed retry path");
        let (ser_res, ser_warn, _) = run_target(path, source, "ios", true);
        match (par_res, ser_res) {
            (Err(pe), Err(se)) => {
                assert_eq!(diag_sig(&pe), diag_sig(&se));
                assert!(pe.iter().any(|e| e.id == "lower-component-key"), "{pe:?}");
            }
            other => panic!("expected lower-component-key error, got {:?}", other.0.is_ok()),
        }
        assert_eq!(diag_sig(&par_warn), diag_sig(&ser_warn));
    }
}
