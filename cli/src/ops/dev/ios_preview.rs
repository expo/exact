//! The dev loop owns publication. The compiler sees only one generation at a time.
use super::*;
use std::sync::mpsc::{self, Receiver, Sender};

struct Completed {
    started: SystemTime,
    paths: Vec<PathBuf>,
    revision: Option<IosRevision>,
}

pub(super) struct Worker {
    jobs: Sender<String>,
    results: Receiver<Completed>,
    thread: JoinHandle<()>,
    pub(super) generation: u64,
    busy: bool,
    ready: Option<IosRevision>,
}

impl Worker {
    fn start(app: PathBuf) -> io::Result<Self> {
        let (jobs, requests) = mpsc::channel::<String>();
        let (send, results) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("ios-preview".into())
            .spawn(move || {
                let mut compiler = contract::CompileSession::new();
                for id in requests {
                    let started = SystemTime::now();
                    let (revision, mut paths) = compiler
                        .observe_source_paths(|compiler| compile_ios_revision(compiler, &app, &id));
                    paths.extend(exact_js_ts_build::calls::watch_inputs(&app));
                    if send
                        .send(Completed {
                            started,
                            paths,
                            revision,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs,
            results,
            thread,
            generation: 0,
            busy: false,
            ready: None,
        })
    }

    pub(super) fn stop(self) {
        drop(self.jobs);
        let _ = self.thread.join();
    }
}

impl DevServer {
    /// Register imports before the scan so a save during compilation can invalidate the result.
    pub fn collect_ios(&mut self, inputs: &mut InputWatch) {
        let Some(worker) = &mut self.ios else { return };
        if !worker.busy {
            return;
        }
        match worker.results.try_recv() {
            Ok(done) => self.receive_ios(inputs, done),
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                eprintln!(
                    "exact dev: iOS compiler stopped. Restart the server to resume previews."
                );
                self.stop_ios();
                self.ios_enabled = false;
            }
        }
    }

    #[cfg(test)]
    pub(super) fn wait_ios(&mut self, inputs: &mut InputWatch) {
        let Some(worker) = self.ios.as_ref().filter(|worker| worker.busy) else {
            return;
        };
        let done = worker
            .results
            .recv_timeout(Duration::from_secs(90))
            .unwrap();
        self.receive_ios(inputs, done);
    }

    fn receive_ios(&mut self, inputs: &mut InputWatch, done: Completed) {
        let worker = self.ios.as_mut().unwrap();
        worker.busy = false;
        if worker.generation == self.generation {
            inputs.observe_preview(done.paths, done.revision.is_some(), done.started);
            worker.ready = done.revision;
        }
    }

    pub(super) fn stop_ios(&mut self) {
        if let Some(worker) = self.ios.take() {
            worker.stop();
        }
    }

    /// After the scan only the newest successful build can start or publish.
    pub fn advance_ios(&mut self) {
        if !self.ios_enabled
            || !self
                .state
                .ios_requested
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return;
        }
        if self.ios.is_none() {
            match Worker::start(self.app.clone()) {
                Ok(worker) => self.ios = Some(Box::new(worker)),
                Err(err) => {
                    eprintln!("exact dev: cannot start iOS compiler ({err}). Restart the server to retry.");
                    self.ios_enabled = false;
                    return;
                }
            }
        }
        let worker = self.ios.as_mut().unwrap();
        if worker.busy {
            return;
        }
        if worker.generation != self.generation {
            worker.ready = None;
            worker.generation = self.generation;
            worker.busy = true;
            let _ = worker
                .jobs
                .send(format!("{}-{}", self.run_id, self.generation));
        } else if let Some(ios) = worker.ready.take() {
            let mut active = self.state.active.lock().unwrap();
            let revisions = &mut Arc::make_mut(&mut active).ios_revisions;
            if self.force_ios
                || revisions.last().is_none_or(|prev| {
                    prev.plan != ios.plan || prev.ibc != ios.ibc || prev.sites != ios.sites
                })
            {
                revisions.push(Arc::new(ios));
                if revisions.len() > 4 {
                    revisions.remove(0);
                }
                self.state.changed.notify_all();
            }
        }
    }
}

pub(super) fn compile_ios_revision(
    compiler: &mut contract::CompileSession,
    app: &Path,
    revision: &str,
) -> Option<IosRevision> {
    let app_dir = app.canonicalize().ok()?;
    let entry = app_dir.join("app.contract");
    match compiler.compile_path_ported_for_target(&entry, "ios") {
        Ok(contract::PortCompiled::Ordinary(ios_plan, ios_map)) => {
            let (ios_plan, ios_map) =
                exact_apple_tool::build::admit_ios_revision(&entry, ios_plan, ios_map)
                    .inspect_err(|err| {
                        eprintln!("exact dev: skipped iOS revision {revision} ({err})")
                    })
                    .ok()?;
            let plan = ios_plan.encode();
            let sites = ios_map
                .development_table(&plan, &app_dir)
                .inspect_err(|err| eprintln!("exact dev: skipped iOS revision {revision} ({err})"))
                .ok()?;
            match exact_apple_tool::build::resolve_app_bytecode(
                &app_dir, &ios_plan, &ios_map, true, false,
            ) {
                Ok(ibc) => Some(IosRevision {
                    revision: revision.to_owned(),
                    plan,
                    sites,
                    ibc,
                }),
                Err(err) => {
                    eprintln!("exact dev: skipped iOS revision {revision} ({err})");
                    None
                }
            }
        }
        Ok(_) => None,
        Err(errs) => {
            eprintln!(
                "exact dev: skipped iOS revision {revision} ({} errors)",
                errs.len()
            );
            None
        }
    }
}
