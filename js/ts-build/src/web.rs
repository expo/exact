//! The browser module of an app's `app-sources`, bundled from `app.ts` when the app keeps no `modules/web`.
//! One esbuild pass drops unused exports and splits each `import()` into its own chunk.
use crate::{bundle_error, check, snapshot, BuildError, BuildMode, BuildRequest, Tools, TARGET_ECMASCRIPT_EDITION};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

const OUT: &str = "__exact_web";

/// `index.mjs` and its content-named chunks, by file name, after `app.ts` type-checks against the
/// Contract's source signatures as the native build checks it.
pub fn bundle_app_sources(
    app: &Path,
    contract_dts: &str,
    expected_sources: &[String],
) -> Result<BTreeMap<String, Vec<u8>>, BuildError> {
    let tools = Tools::resolve()?;
    let req = BuildRequest {
        app_dir: app,
        entry_file: "app.ts",
        contract_dts,
        expected_sources,
        dep_root: None,
        grants: Default::default(),
        mode: BuildMode::Release,
    };
    let snapshot = snapshot::copy(&req)?;
    let stage = snapshot.path().canonicalize()?;
    let source = fs::read_to_string(snapshot::input(&stage, req.entry_file)?)?;
    fs::write(stage.join("app.contract.d.ts"), contract_dts)?;
    check::types(
        &tools.checker,
        &stage,
        &req,
        &source,
        &|c| c.output(),
        None,
        &snapshot.work,
    )?;
    let out = Command::new(tools.bundler())
        .current_dir(&stage)
        .args([
            "./app.ts",
            "--bundle",
            "--splitting",
            "--format=esm",
            "--minify",
            "--platform=browser",
            "--tsconfig-raw={}",
            "--entry-names=index",
            "--chunk-names=chunk-[hash]",
            "--out-extension:.js=.mjs",
            "--log-level=error",
            // A key app.json `env` doesn't list reads as undefined instead of throwing.
            "--define:import.meta.env={}",
        ])
        .args(public_env(app)?.iter().map(|(key, value)| {
            let literal = serde_json::to_string(value).expect("strings serialize as JSON literals");
            format!("--define:import.meta.env.{key}={literal}")
        }))
        .arg(format!("--target={TARGET_ECMASCRIPT_EDITION}"))
        .arg(format!("--outdir={OUT}"))
        .env_remove("NODE_PATH")
        .output()?;
    if !out.status.success() {
        return Err(bundle_error(String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(stage.join(OUT))? {
        let entry = entry?;
        files.insert(entry.file_name().to_string_lossy().into_owned(), fs::read(entry.path())?);
    }
    Ok(files)
}

/// Each app.json `env` name's value from the environment, `.env.local` or `.env`, in that order (the REST backend recipe).
fn public_env(app: &Path) -> Result<BTreeMap<String, String>, BuildError> {
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(app.join("app.json"))?)
        .map_err(|e| bundle_error(format!("app.json: {e}")))?;
    let files: Vec<String> = [".env.local", ".env"]
        .iter()
        .filter_map(|name| fs::read_to_string(app.join(name)).ok())
        .collect();
    let from_file = |key: &str| {
        files.iter().find_map(|text| {
            text.lines().find_map(|line| {
                let (name, value) = line.trim().split_once('=')?;
                (name.trim() == key).then(|| value.trim().trim_matches(['"', '\'']).to_owned())
            })
        })
    };
    Ok(manifest["env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter_map(|key| {
            let value = std::env::var(key).ok().or_else(|| from_file(key))?;
            Some((key.to_owned(), value))
        })
        .collect())
}