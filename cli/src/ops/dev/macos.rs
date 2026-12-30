use super::*;

pub(super) struct MacosRunner {
    pub(super) store: Option<preview::Store>,
    pub(super) data_dir: Option<PathBuf>,
    pub(super) sharing: Option<Sharing>,
    pub(super) listener: Option<tempfile::TempDir>,
    pub(super) preview: Option<String>,
    app: PathBuf,
    pub(super) cache_dir: PathBuf,
    pub(super) generation: u64,
    pub(super) current_bundle: Option<PathBuf>,
    running: Option<MacosDigest>,
    pub(super) child: Option<Child>,
    pub(super) active: bool,
}

/// What a generation is, and apart from it the library of `app.rs`.
#[derive(PartialEq)]
struct MacosDigest {
    host: String,
    code: Option<String>,
}

impl MacosDigest {
    fn of(bundle: &Path) -> Option<Self> {
        let code = fs::read(bundle.join(app_code::BUNDLED)).ok();
        Some(Self {
            host: digest_without(bundle, Path::new(app_code::BUNDLED))?,
            code: code.map(|bytes| exact_toolchain::digest(&bytes)),
        })
    }
}

fn stage_preview(dir: &Path, preview: &build::Preview) -> Result<(), String> {
    let display = serde_json::to_vec(&preview.launch.display).map_err(|e| e.to_string())?;
    fs::write(dir.join("preview.json"), display)
        .and_then(|_| fs::write(dir.join("next.sites"), &preview.sites))
        .and_then(|_| fs::rename(dir.join("next.sites"), dir.join("app.sites")))
        .map_err(|e| e.to_string())
}

impl MacosRunner {
    pub(super) fn new(app: PathBuf) -> Self {
        let cache_dir = dev_cache(&app, "dev-macos");
        Self {
            app,
            cache_dir,
            sharing: None,
            listener: None,
            preview: None,
            store: None,
            data_dir: None,
            generation: 0,
            current_bundle: None,
            running: None,
            child: None,
            active: false,
        }
    }

    pub(super) fn launch(&mut self, inputs: &mut InputWatch) -> Result<(), BuildError> {
        self.active = true;
        if self.sharing.is_some() && self.is_running() {
            self.share();
            return Ok(());
        }
        self.reload(inputs)
    }

    pub(super) fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    pub(super) fn share(&mut self) {
        if let Some(sharing) = &mut self.sharing {
            sharing.opened(listener_socket(&self.listener));
        }
    }

    /// Non-destructive staged reload (`LLP 1258.002` D2, `P13`): stamp, sign, and launch the
    /// next generation bundle BEFORE terminating the running app or deleting the prior bundle.
    pub(super) fn reload(&mut self, inputs: &mut InputWatch) -> Result<(), BuildError> {
        self.rebuild(inputs, false)
    }

    pub(super) fn rebuild(
        &mut self,
        inputs: &mut InputWatch,
        reset: bool,
    ) -> Result<(), BuildError> {
        if !self.active {
            return Ok(());
        }
        eprintln!("exact dev (macOS): stamping and launching native AppKit host...");
        let next_gen = self.generation + 1;
        let mut paths = Vec::new();
        // Two launchers for the same app share a build cache.
        let generation = self.preview.as_ref().map_or(next_gen, |name| {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            (std::process::id(), name, next_gen).hash(&mut hash);
            hash.finish()
        });
        let product = build::build_dev_launch(
            &self.app,
            &self.cache_dir,
            Some(generation),
            Some(&mut paths),
            self.preview.as_deref(),
        );
        inputs.observe(SourceTarget::Macos, paths, product.is_ok());
        let (mut product, preview) = product?;
        let candidate = preview::prepare(
            &self.app,
            preview.as_ref().and_then(|p| p.launch.setup.as_deref()),
            self.store.as_ref(),
            reset,
            self.data_dir.is_some(),
        )
        .inspect_err(|_| Self::prune_generation_bundle(&self.cache_dir, &product.bundle))?;
        let built = MacosDigest::of(&product.bundle);
        if !reset
            && candidate.is_none()
            && self.is_running()
            && built.is_some()
            && built == self.running
        {
            Self::prune_generation_bundle(&self.cache_dir, &product.bundle);
            if let (Some(preview), Some(dir)) = (&preview, &self.listener) {
                let open = fs::read(dir.path().join("preview.json")).ok();
                stage_preview(dir.path(), preview)?;
                // The host also has to read the new source positions after an edit to a comment.
                ios::preview(dir.path(), &preview.launch.display).map_err(|e| e.to_string())?;
                if open != fs::read(dir.path().join("preview.json")).ok() {
                    eprintln!("exact dev (macOS): updated the open preview");
                    return Ok(());
                }
            }
            eprintln!("exact dev (macOS): nothing in the app changed, so it keeps running");
            return Ok(());
        }
        let folder = self
            .data_dir
            .as_deref()
            .map(checked_directory)
            .transpose()
            .inspect_err(|_| Self::prune_generation_bundle(&self.cache_dir, &product.bundle))?;
        // macOS checks a program that it has not run yet for half a second. After an edit to
        // app.rs alone, the same program starts again beside the new library.
        if let (false, Some(running), Some(new)) = (reset, &self.running, &built) {
            let swaps = running.host == new.host && running.code.is_some() && new.code.is_some();
            let bundle = self.current_bundle.clone().filter(|_| swaps);
            if let Some(bundle) = bundle {
                let from = product.bundle.join(app_code::BUNDLED);
                fs::rename(&from, bundle.join(app_code::BUNDLED))
                    .map_err(|e| format!("{}: {e}", from.display()))?;
                Self::prune_generation_bundle(&self.cache_dir, &product.bundle);
                let program = product.executable.strip_prefix(&product.bundle);
                product.executable = bundle.join(program.expect("a program in its bundle"));
                product.bundle = bundle;
            }
        }
        let mut command = Command::new(&product.executable);
        command.env_remove(DATA_DIR);
        if let Some(store) = candidate.as_ref().or(self.store.as_ref()) {
            command.env(DATA_DIR, store.folder.path());
        } else if let Some(folder) = folder {
            command.env(DATA_DIR, folder);
        }
        let listener = make_listener(self.sharing.is_some() || preview.is_some())
            .map_err(|e| e.to_string())?;
        if let (Some(preview), Some(dir)) = (&preview, &listener) {
            stage_preview(dir.path(), preview)?;
        }
        if let Some(socket) = listener_socket(&listener) {
            command.arg("--host-socket").arg(socket);
        }
        let child = match command
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                if self.current_bundle.as_ref() != Some(&product.bundle) {
                    Self::prune_generation_bundle(&self.cache_dir, &product.bundle);
                }
                return Err(format!("launch {}: {e}", product.executable.display()).into());
            }
        };
        let pid = child.id();
        // New generation is live: now stop the old process and clean up its generation directory.
        let prev_child = self.child.replace(child);
        let prev_bundle = self.current_bundle.replace(product.bundle.clone());
        self.listener = listener;
        self.share();
        self.generation = next_gen;
        self.running = built;
        if let Some(mut old) = prev_child {
            let _ = old.kill();
            let _ = old.wait();
        }
        if candidate.is_some() {
            self.store = candidate;
        }
        if let Some(old_bundle) = prev_bundle {
            if old_bundle != product.bundle {
                Self::prune_generation_bundle(&self.cache_dir, &old_bundle);
            }
        }
        eprintln!(
            "exact dev (macOS): running {} [pid {pid}]",
            product.bundle.display()
        );
        Ok(())
    }

    fn prune_generation_bundle(cache_dir: &Path, bundle: &Path) {
        if let Some(parent) = bundle.parent() {
            if parent != cache_dir
                && parent.parent() == Some(cache_dir)
                && parent
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with("app-gen-"))
            {
                let _ = fs::remove_dir_all(parent);
                return;
            }
        }
        if bundle.parent() == Some(cache_dir)
            && bundle
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with("ExactDevHost.app.gen-"))
        {
            let _ = fs::remove_dir_all(bundle);
        }
    }

    pub(super) fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for MacosRunner {
    fn drop(&mut self) {
        self.stop();
        if let (Some(_), Some(bundle)) = (&self.preview, &self.current_bundle) {
            Self::prune_generation_bundle(&self.cache_dir, bundle);
        }
    }
}
