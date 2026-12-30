//! Build the declared GTK drawing profile (LLP 1231.000 D30).
use super::*;
use crate::ops::providers::{app_data, brought, data_inputs};
use exact_engine_carrier::{app_patches, construct, Inputs, Supply};

const HOST: &str = r#"[workspace]
members=["data","projector"]
resolver="2"

[package]
name="exact-linux-drawing"
edition="2021"
version="0.1.0"
publish=false

[[bin]]
name="queries"
path="queries.rs"

[[bin]]
name="presenter"
path="presenter.rs"

[dependencies]
app-data={path="data"}
projector={path="projector",optional=true}
exact-linux={path="sdk/host/linux",features=["FEATURE"]}
exact-engine-carrier={path="sdk/engine/carrier"}

[profile.dev]
debug=0
incremental=false

[profile.release]
opt-level=2
strip=true
"#;

const DATA: &str = r#"[package]
name="app-data"
edition="2021"
version="0.1.0"

[dependencies]
exact-data-seam={path="sdk/data/seam"}
"#;

const PROJECTOR: &str = r#"[package]
name="projector"
edition="2021"
version="0.1.0"

[dependencies]
exact-linux={path="sdk/host/linux",features=["vulkan-canvas"]}
exact-core-engine={path="sdk/engine/core-engine",features=["canvas-draw"]}
exact-data-seam={path="sdk/data/seam"}
exact-scene={path="sdk/scene"}
"#;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Setting {
    drawers: Vec<String>,
    projector: Option<String>,
    artwork: Option<String>,
    page: Option<Vec<String>>,
}

pub(super) fn setting(root: &Path) -> Result<Option<Setting>, String> {
    use serde::Deserialize;
    contract::Manifest::read(root)?
        .json
        .pointer("/host/linux/drawing")
        .map(|value| Setting::deserialize(value).map_err(|e| format!("host.linux.drawing: {e}")))
        .transpose()
}

impl Setting {
    pub(super) fn prepare(
        self,
        root: &Path,
        plan: &exact_plan::Plan,
        name: &str,
        release: Option<api::delivery::Release<'_>>,
    ) -> Result<api::App, api::Refusals> {
        let selected = live::selection(root, name)?;
        live::refuse_grants(root)?;
        if !selected.drawing {
            return Err(
                "Add a matching exact_logic_abi::export_draw! to the Linux query module.".into(),
            );
        }
        if !selected.queries {
            let Some((lang, _)) = exact_library_build::detect(root)? else {
                return Err(
                    "Add app.rs beside app.contract or exact_logic_abi::export! to logic/src/lib.rs."
                        .into(),
                );
            };
            let needed = exact_core_plan::app_sources(plan);
            let exported = exact_library_build::check_sources(root, lang, &needed)?;
            if let Some(missing) = needed.iter().find(|s| !exported.contains(s)) {
                return Err(format!(
                    "Linux drawing cannot answer `{missing}`. Export `{missing}` from {}.",
                    lang.file_name()
                )
                .into());
            }
        }
        let bind = |name: String| {
            let surface = plan
                .surfaces
                .iter()
                .find(|s| plan.str(s.name) == name)
                .ok_or_else(|| format!("No Contract canvas uses {name}."))?;
            Ok::<_, String>((name, surface.args.len as usize))
        };
        let roles = api::activity::Drawing {
            drawers: self
                .drawers
                .into_iter()
                .map(bind)
                .collect::<Result<_, _>>()?,
            projector: self.projector.map(bind).transpose()?,
            artwork: self.artwork.map(bind).transpose()?,
        };
        let app = match self.page {
            Some(names) => roles.product_with_page(
                root,
                plan,
                name,
                release,
                &names.iter().map(String::as_str).collect::<Vec<_>>(),
            )?,
            None => roles.product(root, plan, name, release)?,
        };
        files(root, &selected, roles.needs_projector_crate())?;
        Ok(app)
    }
}

type Files = std::collections::BTreeMap<PathBuf, Vec<u8>>;

#[derive(PartialEq, Eq)]
struct Sources {
    /// What the build copies.
    files: Files,
    /// The digest of a data crate that stays in its place.
    data: Option<[u8; 32]>,
}

/// The Rust files that the build copies. A data crate with inputs of its own stays in its place.
fn files(root: &Path, selected: &live::Selection, projector: bool) -> Result<Files, String> {
    fn collect(root: &Path, dir: &Path, files: &mut Files) -> std::io::Result<()> {
        for entry in fs::read_dir(root.join(dir))? {
            let entry = entry?;
            let rel = dir.join(entry.file_name());
            let ty = entry.file_type()?;
            if ty.is_dir() {
                collect(root, &rel, files)?;
            } else if ty.is_file() && rel.extension().is_some_and(|e| e == "rs") {
                files.insert(rel, fs::read(entry.path())?);
            } else {
                return Err(std::io::Error::other(format!(
                    "Expected local Rust sources under {}",
                    dir.display()
                )));
            }
        }
        Ok(())
    }
    let root = root.canonicalize().map_err(io)?;
    let mut files = Files::new();
    for part in ["data", "projector"] {
        if (part == "projector" && !projector)
            || (part == "data" && selected.supply == Supply::SdkAndApp)
        {
            continue;
        }
        let dir = Path::new(part).join("src");
        let path = root.join(&dir);
        if path.canonicalize().as_ref().ok() != Some(&path) || !path.join("lib.rs").is_file() {
            return Err(format!(
                "Provide a local {part}/src/lib.rs for the Linux drawing presenter."
            ));
        }
        if part == "projector"
            && (root.join("projector/build.rs").exists()
                || root.join("projector/Cargo.toml").exists())
        {
            return Err("The Linux SDK supplies the projector manifest. Keep only its Rust sources under projector/src.".into());
        }
        collect(&root, &dir, &mut files).map_err(|e| e.to_string())?;
    }
    Ok(files)
}

fn sources(root: &Path, selected: &live::Selection, projector: bool) -> Result<Sources, String> {
    let own = selected.supply == Supply::SdkAndApp;
    let data = own.then(|| data_inputs(selected)?.sources()).transpose()?;
    Ok(Sources {
        files: files(root, selected, projector)?,
        data,
    })
}

fn source_digest(inputs: &Sources, unit: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(Sha256::digest(unit.as_bytes()));
    for (path, bytes) in &inputs.files {
        hash.update(Sha256::digest(path.as_os_str().as_encoded_bytes()));
        hash.update(Sha256::digest(bytes));
    }
    if let Some(data) = inputs.data {
        hash.update(data);
    }
    hash.finalize().into()
}

pub(super) fn check_sources(
    root: &Path,
    app: &api::App,
    native: &api::delivery::linked::Native,
) -> Result<(), String> {
    let receipt = api::live::receipt(app).ok_or("Missing drawing worker")?;
    let (roles, _) = api::live::drawing(app).ok_or("Missing drawing roles")?;
    let selection = live::selection(root, &receipt.package)?;
    let inputs = sources(root, &selection, roles.needs_projector_crate())?;
    if source_digest(&inputs, &selection.constructor) != native.sources {
        return Err(
            "The Linux data or projector sources changed. Make a new native release.".into(),
        );
    }
    Ok(())
}

fn io(error: impl std::fmt::Display) -> String {
    format!("Linux drawing build: {error}")
}

pub(super) fn workspace(
    dir: &Path,
    sdk: &Path,
    selected: &live::Selection,
    files: &Files,
    feature: &str,
    projector: bool,
) -> Result<(), String> {
    let own = selected.supply == Supply::SdkAndApp;
    // Cargo takes two paths to one crate for two crates, so use the one in the app's manifest.
    let named = if own { &selected.sdk } else { sdk };
    let write = |path: &Path, bytes: &[u8]| {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).map_err(io)?;
        fs::write(file, bytes).map_err(io)
    };
    for (path, bytes) in files {
        write(path, bytes)?;
    }
    if !projector {
        write(Path::new("projector/src/lib.rs"), b"")?;
    }
    for (name, template) in [
        ("Cargo.toml", HOST),
        ("data/Cargo.toml", DATA),
        ("projector/Cargo.toml", PROJECTOR),
    ] {
        if own && name == "data/Cargo.toml" {
            continue;
        }
        let mut manifest = template
            .replace("FEATURE", feature)
            .parse::<toml::Table>()
            .map_err(io)?;
        for (_, dep) in manifest["dependencies"].as_table_mut().unwrap().iter_mut() {
            if let Some(path) = dep["path"].as_str().unwrap().strip_prefix("sdk/") {
                dep["path"] = toml::Value::try_from(named.join(path)).map_err(io)?;
            }
        }
        let mut patches = String::new();
        if own && name == "Cargo.toml" {
            manifest["workspace"]["members"] = toml::Value::Array(vec!["projector".into()]);
            let dependencies = manifest["dependencies"].as_table_mut().unwrap();
            dependencies["app-data"] = app_data(selected)?;
            dependencies["projector"]["path"] =
                toml::Value::try_from(dir.join("projector")).map_err(io)?;
            patches = app_patches(&selected.data, sdk)?;
        }
        let manifest = toml::to_string(&manifest).map_err(io)?;
        write(Path::new(name), format!("{manifest}{patches}").as_bytes())?;
    }
    Ok(())
}

struct Build<'a> {
    sdk: &'a Path,
    dir: &'a Path,
    target: &'a Path,
    release: bool,
    projector: bool,
    /// What a data crate that stays in its place brings.
    app: Option<&'a Inputs>,
}

impl Build<'_> {
    /// Cargo on the generated package, with the SDK's crates alone.
    fn sdk_cargo(&self) -> Result<Command, String> {
        let mut cmd = Command::new("cargo");
        let compiler = include_str!("../../../../rust-toolchain.toml")
            .parse::<toml::Table>()
            .map_err(io)?;
        cmd.current_dir("/")
            .env_clear()
            .env("RUSTFLAGS", "--cfg exact_canvas_draw --cfg exact_app_calls")
            .env("CARGO_HOME", self.dir.join("cargo-home"))
            .arg(format!(
                "+{}",
                compiler["toolchain"]["channel"].as_str().unwrap()
            ))
            .args([
                "build",
                "--frozen",
                "--quiet",
                "--config",
                "source.crates-io.replace-with='sdk'",
                "--config",
            ])
            .arg(format!(
                "source.sdk.directory={}",
                toml::Value::try_from(self.sdk.join("vendor")).map_err(io)?
            ))
            .arg("--manifest-path")
            .arg(self.dir.join("Cargo.toml"));
        Ok(cmd)
    }

    fn product(&self, bin: &str) -> PathBuf {
        let profile = if self.release { "release" } else { "debug" };
        self.target.join(profile).join(bin)
    }

    fn compile(&self, bin: &str, output_path: PathBuf) -> Result<(), String> {
        let Self {
            sdk,
            dir,
            target,
            release,
            projector,
            app,
        } = *self;
        let mut cmd = match app {
            Some(inputs) => {
                let mut cmd = inputs.cargo("build", dir, target)?;
                inputs.configure(&mut cmd, &["exact_canvas_draw", "exact_app_calls"])?;
                cmd
            }
            None => self.sdk_cargo()?,
        };
        for key in [
            "HOME",
            "PATH",
            "TMPDIR",
            "RUSTUP_HOME",
            "LD_LIBRARY_PATH",
            "PKG_CONFIG",
            "PKG_CONFIG_PATH",
            "PKG_CONFIG_SYSROOT_DIR",
            "EXACT_SPIRV_VAL",
            "CARGO_BUILD_JOBS",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env(
            "EXACT_VULKAN_MANIFEST_SHA256",
            fs::read_to_string(sdk.join("canvas.sha256"))
                .map_err(io)?
                .trim(),
        )
        .arg("--target-dir")
        .arg(target)
        .args(["--bin", bin]);
        if release {
            cmd.arg("--release");
        }
        if projector {
            cmd.args(["--features", "projector"]);
        }
        let output = cmd.output().map_err(io)?;
        if !output.status.success() {
            return Err(io(String::from_utf8_lossy(&output.stderr)));
        }
        fs::copy(self.product(bin), output_path).map_err(io)?;
        Ok(())
    }
}

// Both binaries compile the same immutable snapshot. Only the launcher uses
// the projector. The worker speaks the ordinary query carrier protocol. The result has the files
// outside the app's crates that the build read.
pub(super) fn link(
    root: &Path,
    app: &api::App,
    plan: &exact_plan::Plan,
    release: bool,
    out: &Path,
    updates: Option<(&mut updates::Package, &str)>,
) -> Result<BTreeSet<PathBuf>, String> {
    let receipt = api::live::receipt(app).ok_or("Missing drawing worker")?;
    let (roles, page) = api::live::drawing(app).ok_or("Missing drawing roles")?;
    let selected = live::selection(root, &receipt.package)?;
    if !selected.drawing {
        return Err("Restore the declared drawing export.".into());
    }
    let projector = roles.needs_projector_crate();
    let inputs = sources(root, &selected, projector)?;
    let sdk = selected.sdk.canonicalize().map_err(io)?;
    let (lock, feature, launch) = if page {
        (
            "DrawingPage.lock",
            "page-activities",
            "installed_vulkan_page",
        )
    } else {
        ("Drawing.lock", "vulkan-canvas", "installed_vulkan")
    };
    let (lock, feature, launch) = if let Some((update, _)) = &updates {
        let features = if update.live() {
            format!(r#"{feature}","signed-network","signed-live"#)
        } else {
            format!(r#"{feature}","signed-network"#)
        };
        (
            lock.replace(".lock", "Updates.lock"),
            features,
            "updated_vulkan",
        )
    } else {
        (lock.to_owned(), feature.to_owned(), launch)
    };
    let lock = fs::read(sdk.join(&lock))
        .map_err(|e| format!("Install a matching Linux SDK with {lock}: {e}"))?;
    if fs::read(sdk.join("rust-toolchain.toml")).map_err(io)?
        != include_bytes!("../../../../rust-toolchain.toml")
    {
        return Err("Linux drawing SDK requires a different Rust toolchain.".into());
    }
    let sdk_id = crate::ops::providers::sdk_identity(&sdk).map_err(io)?;
    let target = root
        .join("target/exact-linux/drawing")
        .join(exact_delivery::encode_hex(sdk_id));
    fs::create_dir_all(&target).map_err(io)?;
    let target = target.canonicalize().map_err(io)?;
    let guard = fs::File::create(target.join("build.lock")).map_err(io)?;
    guard.lock().map_err(io)?;
    let tmp = tempfile::tempdir().map_err(io)?;
    let dir = tmp.path();
    workspace(dir, &sdk, &selected, &inputs.files, &feature, projector)?;
    let own = if selected.supply == Supply::SdkAndApp {
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).map_err(io)?;
        let own = brought(&selected, manifest, String::from_utf8(lock).map_err(io)?)?;
        own.lock(dir, &target)?;
        Some(own)
    } else {
        fs::write(dir.join("Cargo.lock"), lock).map_err(io)?;
        None
    };
    let unit = &selected.constructor;
    let source = if selected.stateful {
        construct(unit)
    } else {
        format!("app_data::{unit}")
    };
    let queries = format!("fn main() {{ exact_engine_carrier::serve({source}); }}");
    fs::write(dir.join("queries.rs"), queries).map_err(io)?;
    let projection = if roles.projector.is_some() {
        "Some(Box::new(projector::Projection))"
    } else {
        "None"
    };
    let (launch, hosts) = if roles.artwork.is_some() {
        let hosts = format!(
            "canvas::Hosts{{projector:{projection},artwork:Some(Box::new(projector::Composition))}}"
        );
        (format!("{launch}_with_hosts"), hosts)
    } else {
        (launch.to_owned(), projection.to_owned())
    };
    let checksum = if updates.is_some() {
        ""
    } else {
        r#"include_bytes!("checksum.bin"),"#
    };
    let launcher = format!(
        r#"
use exact_linux::desktop::canvas;
fn main()->Result<(),String>{{
    canvas::{launch}::<_,canvas::Motion>({checksum}canvas::BackingScale::Window,||{{
        ({source},{hosts})
    }})
}}
"#
    );
    fs::write(dir.join("presenter.rs"), launcher).map_err(io)?;

    let build = Build {
        sdk: &sdk,
        dir,
        target: &target,
        release,
        projector,
        app: own.as_ref(),
    };
    if selected.queries {
        build.compile("queries", out.join(api::live::FILE))?;
    } else {
        compile_app_code_queries(
            root,
            &sdk,
            dir,
            &target,
            plan,
            release,
            out.join(api::live::FILE),
        )?;
    }
    if updates.is_none() {
        let mut bound = app.clone();
        api::live::seal(&mut bound, plan, &out.join(api::live::FILE))?;
        let bytes = api::encode(&bound, plan)?;
        fs::write(dir.join("checksum.bin"), &bytes[..32]).map_err(io)?;
        fs::write(out.join("app.exact"), bytes).map_err(io)?;
    }
    build.compile("presenter", out.join("app"))?;
    if own.is_some() && updates.is_some() {
        // A later content build compares the sources without building them.
        let data = data_inputs(&selected)?;
        let bins: &[&str] = if selected.queries {
            &["queries", "presenter"]
        } else {
            &["presenter"]
        };
        for bin in bins {
            let mut uncovered = data.uncovered(&build.product(bin), [dir, &target])?;
            // The SDK's shader build reads this tool.
            if let Some(tool) = std::env::var_os("EXACT_SPIRV_VAL") {
                uncovered.remove(Path::new(&tool));
            }
            if let Some(file) = uncovered.first() {
                return Err(format!(
                    "The data crate reads {}. An app with signed updates needs that file inside data/ or another local crate.",
                    file.display()
                ));
            }
        }
    }
    if let Some((package, version)) = updates {
        use api::delivery::linked::{measure, Native};
        package.bind(
            out,
            app,
            plan,
            Native {
                sources: source_digest(&inputs, unit),
                version: version.to_owned(),
                presenter: measure(fs::File::open(out.join("app")).map_err(io)?)?,
                worker: measure(fs::File::open(out.join(api::live::FILE)).map_err(io)?)?,
            },
        )?;
    }
    if live::selection(root, &receipt.package)? != selected
        || sources(root, &selected, projector)? != inputs
        || crate::ops::providers::sdk_identity(&sdk).map_err(io)? != sdk_id
    {
        return Err("Drawing inputs changed during the build. Build again.".into());
    }
    live::check_lock(root, app)?;
    let probe = Command::new(out.join("app"))
        .arg("--protocol")
        .output()
        .map_err(io)?;
    if !probe.status.success()
        || String::from_utf8_lossy(&probe.stdout).trim()
            != api::Provider::DrawingActivities.protocol()
    {
        return Err("The drawing SDK and CLI protocols do not match.".into());
    }
    let others = |own: &Inputs| own.others(&build.product("presenter"), [dir, &target]);
    Ok(own.as_ref().map(others).transpose()?.unwrap_or_default())
}

fn compile_app_code_queries(
    root: &Path,
    sdk: &Path,
    dir: &Path,
    target: &Path,
    plan: &exact_plan::Plan,
    release: bool,
    output_path: PathBuf,
) -> Result<(), String> {
    let manifest = contract::Manifest::read(root)?;
    let expected = exact_library_build::sources(root)?;
    let rustc_vv = Command::new("rustc").arg("-vV").output().map_err(io)?;
    if !rustc_vv.status.success() {
        return Err(io("rustc -vV failed"));
    }
    let host_target = String::from_utf8_lossy(&rustc_vv.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(str::trim)
        .ok_or_else(|| io("rustc -vV reported no host triple"))?
        .to_owned();
    let code_work = target.join("app-code");
    fs::create_dir_all(&code_work).map_err(io)?;
    let lock = exact_library_build::lock_work(&code_work)?;
    let plans = if root.join("app.rs").is_file() {
        Some(contract::app_code_plans(root, Some(plan), Some("linux"))?)
    } else {
        None
    };
    let built = exact_library_build::Package {
        app: root,
        root: sdk,
        work: &code_work,
        target: &host_target,
        crate_type: exact_library_build::CrateType::StaticLib,
        env: &[],
        plans: plans.as_ref(),
    }
    .build_with_lock(release, &lock)?;
    let entry_c = exact_library_build::write_entry(&code_work, &manifest.json, &expected)?;
    let entry_o = code_work.join("entry.o");
    let mut cc = Command::new("cc");
    cc.args(["-c", if release { "-O2" } else { "-O1" }])
        .arg(&entry_c)
        .arg("-o")
        .arg(&entry_o);
    exact_library_build::run(cc, "compile compiled app code entry")?;

    let wrapper = dir.join("app-code-queries");
    fs::create_dir_all(&wrapper).map_err(io)?;
    let manifest_text = format!(
        r#"[package]
name = "exact-app-code-queries"
version = "0.1.0"
edition = "2021"
publish = false

[[bin]]
name = "exact-app-code-queries"
path = "main.rs"

[dependencies]
exact-engine-api = {{ path = {api:?} }}
exact-engine-carrier = {{ path = {carrier:?} }}
exact-library-session = {{ path = {session:?} }}
exact-plan = {{ path = {plan_crate:?} }}
serde_json = "1"

[profile.dev]
debug = 0
incremental = false

[profile.release]
opt-level = 2
strip = true
"#,
        api = sdk.join("engine/api"),
        carrier = sdk.join("engine/carrier"),
        session = sdk.join("app-library/session"),
        plan_crate = sdk.join("plan"),
    );
    fs::write(wrapper.join("Cargo.toml"), manifest_text).map_err(io)?;
    let sdk_lock = sdk.join("Cargo.lock");
    if sdk_lock.is_file() {
        fs::copy(&sdk_lock, wrapper.join("Cargo.lock")).map_err(io)?;
    }
    let build_rs = format!(
        "fn main() {{\n    println!(\"cargo:rustc-link-arg={{}}\", {:?});\n    println!(\"cargo:rustc-link-arg={{}}\", {:?});\n}}\n",
        entry_o.display().to_string(),
        built.library.display().to_string(),
    );
    fs::write(wrapper.join("build.rs"), build_rs).map_err(io)?;
    let main_rs = r#"use exact_engine_api::{Call, CallFailure, CallFailureKind, Reply};
use exact_engine_carrier::{Answered, Asked, MARK};
use exact_library_session::{abi, AppLibraries, Libraries, NoNetwork};
use std::io::{self, BufRead, Write};
use std::sync::{Arc, Condvar, Mutex};

extern "C" {
    fn exact_app_libraries() -> *const AppLibraries;
}

fn main() {
    let woken = Arc::new((Mutex::new(false), Condvar::new()));
    let wake = Arc::clone(&woken);
    let mut libraries = Libraries::<u64>::new(move || {
        let (lock, cv) = &*wake;
        *lock.lock().unwrap() = true;
        cv.notify_one();
    });
    let app = unsafe { &*exact_app_libraries() };
    if let Err(why) = unsafe { libraries.install(app, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) } {
        eprintln!("compiled app code failed to open: {why}");
        std::process::exit(1);
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut line = String::new();
    let mut lock = stdin.lock();
    loop {
        line.clear();
        match lock.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(why) => {
                eprintln!("carrier read error: {why}");
                break;
            }
        }
        let Ok(asked) = serde_json::from_str::<Asked>(&line) else {
            eprintln!("the carrier read a line that is not a call");
            break;
        };
        let key = asked.key;
        let mut batch = vec![Call {
            capability: key,
            source: asked.source,
            args: asked.args,
            headers: Vec::new(),
        }];
        libraries.take(&mut batch, |k| *k);
        let reply = if let Some(unhandled) = batch.pop() {
            Reply::Called(Err(CallFailure::new(
                CallFailureKind::UnknownSource,
                format!("unknown source {}", unhandled.source),
            )))
        } else {
            loop {
                let mut answers = libraries.answers();
                if let Some((_, reply)) = answers.pop() {
                    break reply;
                }
                let (m, cv) = &*woken;
                let mut ready = m.lock().unwrap();
                while !*ready {
                    ready = cv.wait(ready).unwrap();
                }
                *ready = false;
            }
        };
        let mut out = format!("\n{MARK}").into_bytes();
        serde_json::to_writer(&mut out, &Answered { key, reply }).expect("encode answer");
        out.push(b'\n');
        if stdout.write_all(&out).is_err() || stdout.flush().is_err() {
            break;
        }
    }
}
"#;
    fs::write(wrapper.join("main.rs"), main_rs).map_err(io)?;
    let carrier_target = target.join("app-code-carrier");
    let mut cargo = Command::new("cargo");
    cargo
        .arg("build")
        .arg("--manifest-path")
        .arg(wrapper.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&carrier_target);
    if sdk.join("vendor").is_dir() {
        cargo
            .arg("--offline")
            .args(["--config", "source.crates-io.replace-with='sdk'"])
            .arg("--config")
            .arg(format!(
                "source.sdk.directory={}",
                toml::Value::try_from(sdk.join("vendor")).map_err(io)?
            ));
    }
    if release {
        cargo.arg("--release");
    }
    let output = cargo.output().map_err(io)?;
    if !output.status.success() {
        return Err(io(String::from_utf8_lossy(&output.stderr)));
    }
    let profile = if release { "release" } else { "debug" };
    fs::copy(
        carrier_target.join(profile).join("exact-app-code-queries"),
        output_path,
    )
    .map_err(io)?;
    Ok(())
}
