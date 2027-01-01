//! What a check knows before it ends: the findings so far, and the documents that a second check
//! has to project again (LLP 1243.001 D4).

use crate::census::{Census, Records, RefusalKey};
use crate::plan::Plan;
use exact_diag::Diagnostic;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What a check tells while it runs. A later step can still clear every finding.
pub enum Provisional<'a> {
    Finding(&'a Diagnostic),
    /// The check looks whether this many findings also hold where a constant condition is left out.
    Again(usize),
}

pub type Listen = Arc<dyn Fn(Provisional<'_>) + Send + Sync>;

/// The findings of one projection of a plan. Its workers share them.
#[derive(Default)]
pub(crate) struct Findings {
    listen: Option<Listen>,
    again: Option<Again>,
    seen: Mutex<Seen>,
    projected: AtomicUsize,
}

#[derive(Default)]
struct Seen {
    sites: BTreeSet<RefusalKey>,
    /// Each element that uses a line reports what is wrong with it, and a reader wants it once.
    places: BTreeSet<(String, String, String, usize)>,
    /// The refused documents, with the number of their refusals.
    refused: BTreeMap<String, usize>,
    /// Documents that follow a refused one on their thread. Their scripts were not printed.
    unfinished: BTreeSet<String>,
    /// A step failed, so later documents and checks did not run.
    stopped: bool,
}

/// A second check wants only to know whether anything is still refused.
struct Again {
    /// The files of the documents to project, or every document.
    files: Option<Vec<String>>,
    first: Arc<Accounted>,
    refused: AtomicBool,
    unaccounted: AtomicBool,
}

/// What the documents of the first check account for.
pub(crate) struct Accounted {
    emitted: Records,
    scripted: BTreeSet<usize>,
    mixed: bool,
    local_turn: bool,
}

impl Accounted {
    pub(crate) fn of(census: Census) -> Arc<Self> {
        Arc::new(Self {
            emitted: census.emitted,
            scripted: census.scripted,
            mixed: census.mixed,
            local_turn: census.local_turn,
        })
    }
}

impl Findings {
    pub(crate) fn new(jobs: &crate::CheckJobs) -> Self {
        Self {
            listen: jobs.listen.clone(),
            ..Self::default()
        }
    }

    pub(crate) fn again(files: Option<Vec<String>>, first: Arc<Accounted>) -> Self {
        Self {
            again: Some(Again {
                files,
                first,
                refused: AtomicBool::new(false),
                unaccounted: AtomicBool::new(false),
            }),
            ..Self::default()
        }
    }

    pub(crate) fn is_again(&self) -> bool {
        self.again.is_some()
    }

    /// Whether this check leaves out documents, and so every step after the projection.
    pub(crate) fn is_partial(&self) -> bool {
        self.again.as_ref().is_some_and(|a| a.files.is_some())
    }

    pub(crate) fn projected(&self) -> usize {
        self.projected.load(Relaxed)
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Before the same plan is projected in another form. What was told stays told.
    pub(crate) fn restart(&self) {
        let mut seen = self.seen();
        seen.refused.clear();
        seen.unfinished.clear();
        seen.stopped = false;
        self.projected.store(0, Relaxed);
        if let Some(again) = &self.again {
            again.refused.store(false, Relaxed);
            again.unaccounted.store(false, Relaxed);
        }
    }

    /// The documents to project, in the order to do it.
    pub(crate) fn select<'r>(&self, routes: &'r [(String, String)]) -> Cow<'r, [(String, String)]> {
        let Some(files) = self.again.as_ref().and_then(|a| a.files.as_ref()) else {
            return Cow::Borrowed(routes);
        };
        let routes: BTreeMap<_, _> = routes.iter().map(|route| (&route.1, route)).collect();
        let wanted = files.iter().filter_map(|file| routes.get(file).copied());
        wanted.cloned().collect()
    }

    /// Another thread has the answer of this second check.
    pub(crate) fn ended(&self) -> bool {
        (self.again.as_ref()).is_some_and(|again| again.refused.load(Relaxed))
    }

    /// Tell what was refused before the first document. A second check ends there.
    pub(crate) fn before_documents(
        &self,
        census: &Census,
        plan: &Plan,
        map: &contract::SourceMap,
        app: &Path,
    ) -> Result<(), Box<Diagnostic>> {
        self.sites(census, plan, map, app, None);
        self.end_again(census, !census.refusals.is_empty())
    }

    /// Account for a projected document, which raised `census.refused` from `before`.
    pub(crate) fn document(
        &self,
        census: &Census,
        before: usize,
        plan: &Plan,
        map: &contract::SourceMap,
        app: &Path,
        (url, file): &(String, String),
    ) -> Result<(), Box<Diagnostic>> {
        self.projected.fetch_add(1, Relaxed);
        let refusals = census.refused - before;
        if refusals > 0 {
            self.sites(census, plan, map, app, Some(url));
            self.seen().refused.insert(file.clone(), refusals);
        } else if !census.refusals.is_empty() {
            self.seen().unfinished.insert(file.clone());
        }
        self.end_again(census, refusals > 0)
    }

    /// Account for a document whose projection failed.
    pub(crate) fn failed(&self, d: &Diagnostic, (url, file): &(String, String)) {
        if let Some(again) = &self.again {
            again.refused.store(true, Relaxed);
            return;
        }
        let mut seen = self.seen();
        seen.refused.insert(file.clone(), 1);
        self.tell(&mut seen, d, Some(url));
    }

    fn end_again(&self, census: &Census, refused: bool) -> Result<(), Box<Diagnostic>> {
        let (Some(again), true) = (&self.again, refused) else {
            return Ok(());
        };
        again.refused.store(true, Relaxed);
        let refusal = census.refusals.values().next().expect("a refusal");
        Err(Box::new(refusal.clone()))
    }

    fn sites(
        &self,
        census: &Census,
        plan: &Plan,
        map: &contract::SourceMap,
        app: &Path,
        url: Option<&str>,
    ) {
        if self.again.is_some() {
            return;
        }
        let mut seen = self.seen();
        let new = (census.refusals.iter()).filter(|(key, _)| seen.sites.insert((*key).clone()));
        let new: BTreeMap<_, _> = new.map(|(k, d)| (k.clone(), d.clone())).collect();
        if new.is_empty() || !self.heard() {
            return;
        }
        let new = Census {
            refusals: new,
            ..Census::default()
        };
        for d in new.diagnostics(plan, map, app) {
            self.tell(&mut seen, &d, url);
        }
    }

    fn heard(&self) -> bool {
        self.listen.is_some() || contract_syntax::progress::asked()
    }

    fn tell(&self, seen: &mut Seen, d: &Diagnostic, url: Option<&str>) {
        if let Some(at) = &d.range {
            let place = (d.id.clone(), d.message.clone(), at.file.clone(), at.start);
            if !seen.places.insert(place) {
                return;
            }
        }
        if let Some(listen) = &self.listen {
            listen(Provisional::Finding(d));
        }
        if contract_syntax::progress::asked() {
            let mut row = serde_json::json!({"finding": d.id, "message": d.message});
            if let Some(actual) = &d.actual {
                row["actual"] = actual.as_str().into();
            }
            if let Some(at) = &d.range {
                row["file"] = at.file.as_str().into();
                row["line"] = at.line.into();
                row["column"] = at.column.into();
            }
            if let Some(url) = url {
                row["page"] = url.into();
            }
            let row = row.to_string();
            contract_syntax::progress::write(&row[1..row.len() - 1]);
        }
    }

    /// The step that `prepare` ended with failed.
    pub(crate) fn stop(&self) {
        self.seen().stopped = true;
    }

    /// The documents that a second check has to project, those with the most refusals first, and
    /// whether it has to look at the whole site after them.
    pub(crate) fn recheck(&self, census: &Census) -> (Vec<String>, bool) {
        let seen = self.seen();
        let mut refused: Vec<_> = seen.refused.iter().collect();
        refused.sort_by_key(|(_, refusals)| std::cmp::Reverse(**refusals));
        let refused = refused.into_iter().map(|(file, _)| file);
        let rest = (seen.unfinished.iter()).filter(|file| !seen.refused.contains_key(*file));
        // A refusal that no document has comes from a step that reads the finished site.
        let elsewhere = census.refusals.keys().any(|key| !seen.sites.contains(key));
        let files = refused.chain(rest).cloned().collect();
        (files, seen.stopped || elsewhere)
    }

    /// Whether the documents of a second check, with those that passed the first one, account for
    /// the whole plan.
    pub(crate) fn accounted(&self) -> bool {
        (self.again.as_ref()).is_some_and(|again| !again.unaccounted.load(Relaxed))
    }
}

/// Account for the plan after a second check of some documents.
pub(crate) fn account(
    census: &mut Census,
    plan: &Plan,
    live: bool,
    routes: &[(String, String)],
    map: &contract::SourceMap,
    app: &Path,
) {
    let findings = census.findings.clone();
    let Some(again) = &findings.again else {
        return;
    };
    let first = &again.first;
    for (key, classes) in &first.emitted {
        census.emitted.entry(key.clone()).or_insert(*classes);
    }
    census.scripted.extend(&first.scripted);
    census.mixed |= first.mixed;
    let live = live || census.local_turn || first.local_turn;
    if census.finish(plan, live, routes, map, app).is_err() {
        again.unaccounted.store(true, Relaxed);
    }
}
