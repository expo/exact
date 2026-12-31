//! Bundles the browser scripts of a module with esbuild or Bun. Both leave the names, the comments
//! and the graph that the publisher reads.
use super::*;
use exact_js_ts_build::Tools;
use std::{fs, process::Command};

/// Bun's command line cannot resolve an import to a generated file, so this script calls its API.
const BUN: &str = include_str!("bun-build.mjs");
/// How the graph names a file that the `browser` field of a package turns off. No such file exists.
const DISABLED: &str = "(disabled):";

#[derive(Clone, Copy)]
pub(super) enum Entry<'a> {
    /// Relative to the app.
    File(&'a str),
    /// A generated script that imports from the app's directory. The graph names it `<stdin>`.
    Source(&'a Path),
}

pub(super) struct Job<'a> {
    pub entry: Entry<'a>,
    /// The name of the script without its extension.
    pub name: &'a str,
    /// The name of a WebAssembly file without its extension.
    pub wasm: &'a str,
    /// Imports that a generated file answers.
    pub alias: Vec<(&'a str, &'a Path)>,
    /// An import that stays in the output.
    pub external: Option<&'a str>,
    /// Keep lazy imports in files of their own.
    pub splitting: bool,
    /// Shorten names and drop comments. The publisher cannot read such a script.
    pub minify: bool,
    pub out: &'a Path,
    pub graph: &'a Path,
}

/// esbuild, for scripts of a browser.
fn esbuild(tools: &Tools, dir: &Path) -> Command {
    let mut command = Command::new(tools.bundler());
    command.current_dir(dir).args([
        "--format=esm",
        "--platform=browser",
        "--target=es2020",
        "--charset=utf8",
        "--log-level=error",
        "--tsconfig-raw={}",
        "--out-extension:.js=.mjs",
    ]);
    command
}

fn run(tools: &Tools, command: &mut Command) -> Result<(), Refused> {
    let result = command
        .env_remove("NODE_PATH")
        .output()
        .map_err(|e| exact_js_ts_build::cannot_start(tools.bundler(), e))?;
    match result.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&result.stderr).into_owned().into()),
    }
}

impl Job<'_> {
    /// Bundles in the app, whose `node_modules` hold its SDKs. A release takes the production code of
    /// a library, as `app.ts` does. The error is what the bundler says.
    pub fn run(&self, tools: &Tools, app: &Path, release: bool) -> Result<(), Refused> {
        if tools.bundles_with_bun() {
            return self.bun(tools, app, release);
        }
        let mut command = esbuild(tools, app);
        command
            .args(["--bundle", "--loader:.wasm=file"])
            .arg(format!("--entry-names={}", self.name))
            .arg(format!("--asset-names={}", self.wasm))
            .arg(format!("--outdir={}", self.out.display()))
            .arg(format!("--metafile={}", self.graph.display()));
        if release {
            command.args([
                "--minify-syntax",
                "--define:process.env.NODE_ENV=\"production\"",
            ]);
        }
        for (import, file) in &self.alias {
            command.arg(format!("--alias:{import}={}", file.display()));
        }
        command.args(self.external.map(|id| format!("--external:{id}")));
        command.args(self.splitting.then_some("--splitting"));
        command.args(self.minify.then_some("--minify"));
        match self.entry {
            Entry::File(file) => command.arg(format!("./{file}")),
            Entry::Source(file) => command.stdin(fs::File::open(file).map_err(|e| e.to_string())?),
        };
        run(tools, &mut command)
    }

    fn bun(&self, tools: &Tools, app: &Path, release: bool) -> Result<(), Refused> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let (entry, source) = match self.entry {
            Entry::File(file) => (Some(file), None),
            Entry::Source(file) => (None, Some(file)),
        };
        let alias: BTreeMap<_, _> = self.alias.iter().copied().collect();
        let mode = ["\"development\"", "\"production\""][usize::from(release)];
        let minify = match self.minify {
            true => Value::Bool(true),
            false => serde_json::json!({ "syntax": release }),
        };
        let job = serde_json::json!({
            "app": app,
            "entry": entry,
            "source": source,
            "alias": alias,
            "external": self.external.as_slice(),
            "out": self.out,
            "graph": self.graph,
            "names": format!("{}.mjs", self.name),
            "wasm": format!("{}.[ext]", self.wasm),
            "splitting": self.splitting,
            "minify": minify,
            "define": { "process.env.NODE_ENV": mode },
        });
        bun(tools, dir.path(), &job)
    }
}

/// Runs `job` from `dir`, which has no settings for Bun.
fn bun(tools: &Tools, dir: &Path, job: &Value) -> Result<(), Refused> {
    for (name, text) in [("bun-build.mjs", BUN), ("job.json", &job.to_string())] {
        fs::write(dir.join(name), text).map_err(|e| e.to_string())?;
    }
    let mut command = Command::new(tools.bundler());
    let script = ["--no-install", "bun-build.mjs", "job.json"];
    run(tools, command.current_dir(dir).args(script))
}

/// Minifies the files of a provider, each on its own. The publisher first reads the names and
/// comments that the bundler wrote, so this is a pass after the bundle. Exports keep their names.
pub(super) fn minify(tools: &Tools, files: &mut BTreeMap<String, String>) -> Result<(), Refused> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let dir = dir.path();
    for (name, text) in &*files {
        fs::write(dir.join(name), text).map_err(|e| e.to_string())?;
    }
    let sources: Vec<_> = files.keys().map(|name| format!("./{name}")).collect();
    if tools.bundles_with_bun() {
        let define = serde_json::json!({ "process.env.NODE_ENV": "\"production\"" });
        let job = serde_json::json!({ "each": sources, "out": "out", "define": define });
        bun(tools, dir, &job)?;
    } else {
        let mut command = esbuild(tools, dir);
        command.args(["--minify", "--outdir=out"]).args(sources);
        run(tools, &mut command)?;
    }
    for (name, text) in files {
        *text = fs::read_to_string(dir.join("out").join(name)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn read_graph(path: &Path) -> Result<Value, String> {
    let text = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&text).map_err(|e| e.to_string())
}

/// The files that the bundler read, without a generated entry.
pub(super) fn inputs(graph: &Value) -> Result<impl Iterator<Item = &String>, &'static str> {
    let files = graph["inputs"].as_object();
    let files = files.ok_or("missing provider inputs")?.keys();
    Ok(files.filter(|name| *name != "<stdin>" && !name.starts_with(DISABLED)))
}
