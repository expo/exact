//! The check of what a page leaves out, beside the server that shows the page (LLP 1243.001 D8).

use super::{DevServer, InputWatch};
use exact_diag::Diagnostic;
use exact_static_web::{WholeCache, WholeCheck};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::SystemTime,
};

/// A debug build needs the stack of a main thread for a deep page.
const STACK: usize = 8 * 1024 * 1024;

/// The errors, and the files that the check looked up.
type Found = (Vec<Diagnostic>, Vec<PathBuf>);

type Check = Box<dyn FnOnce(&mut WholeCache, &Arc<AtomicBool>) -> Found + Send>;

struct Running {
    /// The publication that the errors belong to.
    generation: u64,
    started: SystemTime,
    /// What the build of the page read.
    built: Vec<PathBuf>,
    stop: Arc<AtomicBool>,
    /// The check and its plan, until the thread begins with it.
    waiting: Arc<Mutex<Option<Check>>>,
    thread: JoinHandle<(WholeCache, Found)>,
}

#[derive(Default)]
pub(super) struct Checker {
    running: Option<Running>,
    /// A check that an edit stopped. The next one waits for its thread, so that no two hold their
    /// memory at once.
    stopped: Option<JoinHandle<(WholeCache, Found)>>,
    cache: WholeCache,
    /// What the last check looked up.
    read: Vec<PathBuf>,
    /// The last check that ended had errors.
    failed: bool,
}

impl Checker {
    pub(super) fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::Relaxed);
            running.waiting.lock().unwrap().take();
            self.stopped = Some(running.thread);
        }
        self.read.clear();
    }

    /// Stop, and wait for the thread, which reads the app and keeps staged sources in a temporary
    /// folder.
    pub(super) fn end(&mut self) {
        self.stop();
        let _ = self.stopped.take().map(JoinHandle::join);
    }

    /// Run `check`, if there is one, for the page of `generation`.
    pub(super) fn start(
        &mut self,
        generation: u64,
        started: SystemTime,
        built: &[PathBuf],
        check: Option<impl FnOnce(&mut WholeCache, &Arc<AtomicBool>) -> Found + Send + 'static>,
    ) {
        self.stop();
        let Some(check) = check else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let (before, mut cache) = (self.stopped.take(), std::mem::take(&mut self.cache));
        let stopped = Arc::clone(&stop);
        let waiting = Arc::new(Mutex::new(Some(Box::new(check) as Check)));
        let next = Arc::clone(&waiting);
        let run = move || {
            if let Some(before) = before {
                cache = before.join().map(|(cache, _)| cache).unwrap_or_default();
            }
            let check = next.lock().unwrap().take();
            let found = check.map_or_else(Found::default, |check| check(&mut cache, &stopped));
            (cache, found)
        };
        let thread = thread::Builder::new().stack_size(STACK).spawn(run);
        self.running = Some(Running {
            generation,
            started,
            built: built.to_vec(),
            stop,
            waiting,
            thread: thread.expect("a thread for the check starts"),
        });
    }

    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// An edit of a translation changes no more than the words, so the check holds for it too.
    /// Returns what only the check has read.
    pub(super) fn keep_for(&mut self, generation: u64) -> Vec<PathBuf> {
        if let Some(running) = &mut self.running {
            running.generation = generation;
        }
        self.read.clone()
    }

    fn ended(&self) -> Option<u64> {
        let running = self.running.as_ref()?;
        running.thread.is_finished().then_some(running.generation)
    }

    /// The result of the check for `generation`, once it has ended.
    fn take(&mut self, generation: u64) -> Option<Ended> {
        if self.ended()? != generation {
            return None;
        }
        let running = self.running.take()?;
        let (cache, (errors, read)) = running
            .thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        self.cache = cache;
        self.read.clone_from(&read);
        let paths = [running.built, read].concat();
        let repaired = std::mem::replace(&mut self.failed, !errors.is_empty()) && !self.failed;
        Some(Ended {
            errors,
            paths,
            started: running.started,
            repaired,
        })
    }
}

struct Ended {
    errors: Vec<Diagnostic>,
    paths: Vec<PathBuf>,
    started: SystemTime,
    /// The check before this one had errors, and this one has none.
    repaired: bool,
}

/// What the check found in the parts that the served page leaves out.
#[derive(Clone, Debug)]
pub(super) struct Findings {
    /// Names them for a page that shows some already.
    pub(super) id: u64,
    pub(super) text: String,
}

impl DevServer {
    pub(super) fn check_omitted(
        &mut self,
        check: Option<WholeCheck>,
        built: &[PathBuf],
        started: SystemTime,
    ) {
        // A page that leaves nothing out has passed in full, which ends the errors told before it.
        let check = (check.is_some() || self.omitted.failed).then(|| {
            |cache: &mut WholeCache, stop: &Arc<AtomicBool>| {
                check.map_or_else(Found::default, |check| check.run(cache, stop))
            }
        });
        self.omitted.start(self.generation, started, built, check);
    }

    /// The generation whose check has ended and is not reported yet. Look for saves after this and
    /// before [`Self::tell_checked`], so that no error is from before a save.
    pub fn checked(&self) -> Option<u64> {
        self.omitted.ended()
    }

    pub fn tell_checked(&mut self, generation: Option<u64>, inputs: &mut InputWatch) {
        let report = generation.and_then(|generation| self.report_checked(generation, inputs));
        if let Some(report) = report {
            eprintln!("{report}");
        }
    }

    /// Give the page what the check of `generation` found, and return it for the terminal. A newer
    /// build replaces it.
    fn report_checked(&mut self, generation: u64, inputs: &mut InputWatch) -> Option<String> {
        if generation != self.generation {
            return None;
        }
        let ended = self.omitted.take(generation)?;
        inputs.observe_checked(ended.paths, ended.started);
        let revision = self.state.active.lock().unwrap().revision.clone();
        if ended.errors.is_empty() {
            return ended.repaired.then(|| {
                format!("exact dev (web): what the page leaves out has no errors now ({revision})")
            });
        }
        let mut errors = ended.errors;
        super::super::explain_shapes(&self.app, "web", &mut errors);
        let errors: Vec<_> = errors.iter().map(exact_diag::render).collect();
        let text = errors.join("\n\n");
        let report = format!(
            "exact dev (web): check failed ({revision}). The page leaves out these parts and still runs.\n{text}"
        );
        self.show_findings(Some(Findings {
            id: generation,
            text,
        }));
        Some(report)
    }

    pub(super) fn show_findings(&self, findings: Option<Findings>) {
        let mut active = self.state.active.lock().unwrap();
        if active.findings.is_some() || findings.is_some() {
            Arc::make_mut(&mut active).findings = findings;
            self.state.changed.notify_all();
        }
    }
}

#[cfg(test)]
#[path = "omitted_tests.rs"]
mod tests;
