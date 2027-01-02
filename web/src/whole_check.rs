//! The check of the arms that a constant condition leaves out of the published plan. A build runs it
//! first. `exact dev` runs it beside the page that it serves (LLP 1243.001 D8).

use crate::build_prepare::{Compiled, ResolveInput};
use crate::provisional::Findings;
use crate::{
    assets, bindings, census::Census, drawing, module_edit, prepare_for, Build, CheckJobs,
    ColdEntries, Provisional,
};
use exact_diag::Diagnostic;
use exact_js_ts_build::AppBundleCache;
use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicBool, Arc};

/// The settings that the check takes from its build.
pub(crate) struct Check<'a> {
    pub(crate) jobs: &'a CheckJobs,
    pub(crate) assets: Option<Arc<assets::Cache>>,
    pub(crate) outer_fit: bool,
    /// The plan is the one before its constant conditions were settled.
    pub(crate) may_retry: bool,
    pub(crate) cold_entries: ColdEntries,
    pub(crate) drawing_transport: drawing::Transport,
}

/// The site of a development session and the bundle of its `app.ts`.
type Kept<'a> = (
    &'a mut Option<module_edit::Cache>,
    &'a mut Option<AppBundleCache>,
);

impl Check<'_> {
    pub(crate) fn run(
        &self,
        options: &Build,
        whole: &Compiled,
        (site, bundle): Kept<'_>,
        installed: &mut Option<contract::SourceMap>,
        lookup: &mut ResolveInput,
    ) -> Result<(), Vec<Diagnostic>> {
        let jobs = self.jobs;
        // Each pass resolves its own imports. The checked bundle key includes the browser
        // condition, declarations and exports, so equal requirements need only one build.
        let mut check = |whole, findings: Option<Findings>| {
            let mut census = Census::default();
            census.dev_site = site.take();
            if census.dev_site.is_some() {
                census.app_bundle = bundle.take();
            }
            census.check_only = true;
            census.unpublished = true;
            census.dev_previews = true;
            census.jobs = jobs.clone();
            census.asset_cache.clone_from(&self.assets);
            census.outer_fit = self.outer_fit;
            if let Some(findings) = findings {
                census.findings = Arc::new(findings);
            }
            let checked = prepare_for(
                options,
                &mut census,
                None,
                self.cold_entries,
                self.drawing_transport,
                Some((whole, &mut *installed)),
                None,
                lookup,
            );
            *site = census.dev_site.take();
            if site.is_some() {
                *bundle = census.app_bundle.take();
            }
            (checked.map(drop), census)
        };
        // Only slots and derives owned by an arm can move on a second check.
        let plan = &whole.0;
        let may_retry = self.may_retry
            && (plan.slots.iter().any(|s| s.owner.is_some())
                || plan.derives.iter().any(|d| d.owner.is_some()));
        let heard = jobs.progress || jobs.listen.is_some() || jobs.stop.is_some();
        let findings = (may_retry || heard).then(|| Findings::new(jobs, may_retry));
        let (checked, first) = check(whole, findings);
        let Err(errors) = checked else {
            return Ok(());
        };
        if !may_retry || first.findings.go_on().is_err() {
            return Err(errors);
        }
        // The page can depend on state that its emitted plan has outside the condition.
        let mut lifted = whole.clone();
        if !bindings::lift_constant_arms(&mut lifted.0) {
            return Err(errors);
        }
        if let Some(listen) = &jobs.listen {
            listen(Provisional::Again(errors.len()));
        }
        let (documents, whole, passed) = first.findings.recheck();
        drop(first);
        let rechecking = contract_syntax::progress::phase_for(jobs.progress, "web_recheck", || {
            [
                ("findings", errors.len()),
                ("documents", documents.len()),
                ("whole", usize::from(whole)),
            ]
        });
        let again = Findings::again(jobs, documents, whole, passed);
        let cleared = check(&lifted, Some(again)).0.is_ok();
        rechecking.end(|| [("cleared", usize::from(cleared))]);
        if !cleared {
            return Err(errors);
        }
        if let Some(listen) = &jobs.listen {
            listen(Provisional::Cleared);
        }
        Ok(())
    }
}

/// What the checks of one development session keep for the next one.
#[derive(Default)]
pub struct WholeCache {
    site: module_edit::Cache,
    bundle: AppBundleCache,
}

/// The check that [`crate::DevSession::build_page`] leaves to its caller. It holds the whole plan.
pub struct WholeCheck {
    pub(crate) options: Build,
    pub(crate) plan: Arc<Compiled>,
    pub(crate) assets: Arc<assets::Cache>,
    pub(crate) jobs: Option<NonZeroUsize>,
}

/// Half of the threads that a build limited to `jobs` could use, and at least one.
fn beside(jobs: Option<NonZeroUsize>, available: usize) -> NonZeroUsize {
    let build = CheckJobs {
        limit: jobs,
        ..CheckJobs::default()
    };
    NonZeroUsize::new(build.workers(available).count / 2).unwrap_or(NonZeroUsize::MIN)
}

impl WholeCheck {
    /// The errors of the whole plan, and the files that the check looked up. It works on at most
    /// half of the threads that the build could use. Once `stop` is set it ends soon, and the
    /// result means nothing.
    pub fn run(
        self,
        cache: &mut WholeCache,
        stop: &Arc<AtomicBool>,
    ) -> (Vec<Diagnostic>, Vec<PathBuf>) {
        let available = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let jobs = CheckJobs {
            limit: Some(beside(self.jobs, available)),
            stop: Some(stop.clone()),
            ..CheckJobs::default()
        };
        let check = Check {
            jobs: &jobs,
            assets: Some(self.assets),
            outer_fit: false,
            may_retry: true,
            cold_entries: ColdEntries::Automatic,
            drawing_transport: drawing::Transport::Worker,
        };
        let large = self.plan.0.nodes.len() > crate::build_prepare::LARGE_PLAN;
        let mut site = Some(std::mem::take(&mut cache.site));
        let mut bundle = Some(std::mem::take(&mut cache.bundle));
        let mut paths = BTreeSet::new();
        let mut lookup = |path: &Path| {
            paths.insert(path.to_owned());
            path.symlink_metadata()?;
            path.canonicalize()
        };
        let checked = check.run(
            &self.options,
            &self.plan,
            (&mut site, &mut bundle),
            &mut None,
            &mut lookup,
        );
        cache.site = site.unwrap_or_default();
        cache.bundle = bundle.unwrap_or_default();
        if let Ok(app) = self.options.app.canonicalize() {
            paths.extend(cache.bundle.scripts(&app));
        }
        drop(self.plan);
        if large {
            exact_op::memory::release();
        }
        (
            checked.err().unwrap_or_default(),
            paths.into_iter().collect(),
        )
    }
}

#[cfg(test)]
#[path = "whole_check_tests.rs"]
mod tests;
