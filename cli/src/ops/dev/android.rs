//! `exact dev android` (LLP 1279 D2). An edit of `app.rs` alone compiles only that, puts the
//! library into the installed app and starts the app again at its page. Any other edit builds and
//! installs the app.

use super::{dev_cache, refused, InputWatch, SourceTarget};
use contract::Manifest;
use exact_android_tool::app_code;
use exact_diag::Diagnostic;
use exact_op::Verdict;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

type Refusals = Vec<Diagnostic>;

#[derive(Clone)]
struct Device {
    adb: PathBuf,
    serial: String,
    abi: &'static str,
}

/// The app on the device, as the last whole build made it.
struct Installed {
    package: String,
    minimum: u32,
    language: app_code::Language,
    /// What compiled app code answers there. The rest of the app was built for these.
    sources: Vec<String>,
    /// Fully qualified JVM entry class for `app.kt` (a changed `package` line needs a full build).
    entry_class: Option<String>,
}

pub(super) struct AndroidRunner {
    app: PathBuf,
    pub(super) generation: u64,
    pub(super) active: bool,
    device: Option<Device>,
    installed: Option<Installed>,
    /// What compiled app code was compiled from.
    code_files: Vec<PathBuf>,
    /// Session-owned warm JVM worker for fast `app.kt` reloads (P12: dropped with runner).
    kotlin_compiler: Option<app_code::KotlinDevCompiler>,
}

impl AndroidRunner {
    pub(super) fn new(app: PathBuf) -> Self {
        Self {
            app,
            generation: 0,
            active: false,
            device: None,
            installed: None,
            code_files: Vec::new(),
            kotlin_compiler: None,
        }
    }

    pub(super) fn launch(&mut self, inputs: &mut InputWatch) -> Result<(), Refusals> {
        self.active = true;
        // An edit during the first build starts another.
        self.observe(inputs);
        self.device = Some(find_device(&self.app).map_err(refusal)?);
        let launched = self.install(false);
        self.observe(inputs);
        launched
    }

    fn observe(&self, inputs: &mut InputWatch) {
        let entry = self.app.join("app.contract");
        let (built, mut paths) = contract::CompileSession::new().observe_source_paths(|session| {
            session.compile_path_ported_for_target(&entry, "android")
        });
        paths.extend_from_slice(&self.code_files);
        inputs.observe(SourceTarget::Android, paths, built.is_ok());
    }

    pub(super) fn build_once(&self) -> Result<PathBuf, Refusals> {
        let abi = abis(&self.app).map_err(refusal)?[0];
        let work = dev_cache(&self.app, "dev-android").join("once");
        self.build(abi, &work)
    }

    pub(super) fn reload(&mut self, inputs: &mut InputWatch) -> Result<(), Refusals> {
        if !self.active {
            return Ok(());
        }
        let reloaded = self.build_again(inputs.changed());
        self.observe(inputs);
        reloaded
    }

    /// `changed` is what a save touched, or `None` when a person asked for a build.
    fn build_again(&mut self, changed: Option<&BTreeSet<PathBuf>>) -> Result<(), Refusals> {
        let only_code = changed.is_some_and(|changed| {
            !changed.is_empty() && changed.iter().all(|path| self.code_files.contains(path))
        });
        if only_code {
            if let Some(done) = self.reload_app_code() {
                return done.map_err(refusal);
            }
        }
        self.install(true)
    }

    fn work(&self, device: &Device) -> PathBuf {
        let name = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let serial: String = device.serial.chars().map(name).collect();
        dev_cache(&self.app, "dev-android").join(serial)
    }

    /// `None` means that the edit needs a whole build.
    fn reload_app_code(&mut self) -> Option<Result<(), String>> {
        let (device, installed) = (self.device.clone()?, self.installed.as_ref()?);
        let lang = match app_code::detect_for(&self.app, app_code::Host::Android) {
            Ok(Some((lang, _))) if lang == installed.language => lang,
            Ok(_) => return None,
            Err(why) => return Some(Err(why)),
        };
        match app_code::sources(&self.app) {
            Ok(sources) if sources == installed.sources => {}
            Ok(_) => return None,
            Err(why) => return Some(Err(why)),
        }
        let work = self.work(&device);
        let code = work.join("app-code");
        let file = lang.file_name();
        let package = installed.package.clone();
        let minimum = installed.minimum;

        if lang == app_code::Language::Kotlin {
            match app_code::kotlin_entry_class(&self.app) {
                Ok(class) if installed.entry_class.as_deref() == Some(class.as_str()) => {}
                Ok(_) => return None,
                Err(why) => return Some(Err(why)),
            }
            if self.kotlin_compiler.is_none() {
                let d8 = match app_code::find_d8_jar() {
                    Ok(jar) => jar,
                    Err(why) => return Some(Err(why)),
                };
                let android_jar = match app_code::find_android_jar() {
                    Ok(jar) => jar,
                    Err(why) => return Some(Err(why)),
                };
                match app_code::KotlinDevCompiler::start(
                    &contract::root::checkout(),
                    &code,
                    &d8,
                    &android_jar,
                ) {
                    Ok(worker) => self.kotlin_compiler = Some(worker),
                    Err(why) => return Some(Err(why)),
                }
            }
            let dex_dir = work.join("kotlin-dex");
            let compiled = self
                .kotlin_compiler
                .as_mut()
                .expect("initialized above")
                .compile_dex(&self.app, minimum, &dex_dir);
            let dex = match compiled {
                Ok((dex, files)) => {
                    self.code_files = files;
                    dex
                }
                Err(why) => return Some(Err(why)),
            };
            self.generation += 1;
            let name = format!("{}-{}.dex", std::process::id(), self.generation);
            let sent = device.send(&package, &dex, &name, file);
            if sent.is_ok() {
                eprintln!("exact dev (Android): reloaded {file} on {}", device.serial);
            }
            return Some(sent);
        }

        let library = work.join("libexact_app_code.so");
        let built = app_code::build(&self.app, &code, device.target(), minimum, false, &library);
        match built {
            Ok(files) => self.code_files = files,
            Err(why) => return Some(Err(why)),
        }
        self.generation += 1;
        let name = format!("{}-{}.so", std::process::id(), self.generation);
        let sent = device.send(&package, &library, &name, file);
        if sent.is_ok() {
            eprintln!("exact dev (Android): reloaded {file} on {}", device.serial);
        }
        Some(sent)
    }

    fn install(&mut self, again: bool) -> Result<(), Refusals> {
        let Some(device) = self.device.clone() else {
            return Ok(());
        };
        // Without a full success below, the next build is a whole one.
        self.installed = None;
        let work = self.work(&device);
        let apk = self.build(device.abi, &work)?;
        let settings = exact_android_tool::hybrid_settings(&self.app, false).map_err(refusal)?;
        let package = settings.split(':').nth(1).unwrap_or_default();
        let package = package.replace('-', "_");
        device
            .run(
                &["install", "-r", &apk.to_string_lossy()],
                "install the app",
            )
            .and_then(|_| device.start(&package, again))
            .map_err(refusal)?;
        self.generation += 1;
        eprintln!(
            "exact dev (Android): running {package} on {}",
            device.serial
        );
        if let Some((language, _)) =
            app_code::detect_for(&self.app, app_code::Host::Android).map_err(refusal)?
        {
            if language != app_code::Language::Kotlin {
                self.kotlin_compiler = None;
            }
            let manifest = Manifest::read(&self.app).map_err(refusal)?;
            let minimum = exact_android_tool::minimum_sdk(&manifest.json, manifest.draws_in_rust())
                .map_err(refusal)?;
            let code_work = work.join("app-code");
            self.code_files = app_code::files(&self.app, &code_work, device.target());
            let entry_class = if language == app_code::Language::Kotlin {
                if self.kotlin_compiler.is_none() {
                    if let (Ok(d8), Ok(android_jar)) =
                        (app_code::find_d8_jar(), app_code::find_android_jar())
                    {
                        if let Ok(mut worker) = app_code::KotlinDevCompiler::start(
                            &contract::root::checkout(),
                            &code_work,
                            &d8,
                            &android_jar,
                        ) {
                            // Warm the JIT once so the first edit stays well under 2 s.
                            let _ = worker.compile_dex(
                                &self.app,
                                minimum,
                                &work.join("kotlin-dex-warm"),
                            );
                            self.kotlin_compiler = Some(worker);
                        }
                    }
                }
                Some(app_code::kotlin_entry_class(&self.app).map_err(refusal)?)
            } else {
                None
            };
            self.installed = Some(Installed {
                package,
                minimum,
                language,
                sources: app_code::sources(&self.app).map_err(refusal)?,
                entry_class,
            });
        } else {
            self.kotlin_compiler = None;
        }
        Ok(())
    }

    /// The builder is a shell script.
    #[cfg(windows)]
    fn build(&self, _: &str, _: &Path) -> Result<PathBuf, Refusals> {
        let why = "`exact dev android` builds on macOS and Linux. On Windows, run `exact build android` and install the APK.";
        Err(refusal(why))
    }

    #[cfg(unix)]
    fn build(&self, abi: &str, work: &Path) -> Result<PathBuf, Refusals> {
        let argv = ["check", "android"].map(String::from);
        let checked = crate::parse::parse(&crate::grammar(), &argv, &self.app)
            .map_or_else(exact_op::Outcome::refused, |(op, req)| (op.handler)(&req));
        if Verdict::of(&checked.findings, false) != Verdict::Pass {
            return Err(checked.findings);
        }
        if std::env::var_os("EXACT_TOOLCHAIN_ROOT").is_some() {
            let why = "Run `exact dev android` from an Exact checkout. An installed toolchain cannot build this host yet.";
            return Err(refusal(why));
        }
        eprintln!("exact dev (Android): building the app for {abi}...");
        fs::create_dir_all(work).map_err(|e| refusal(format!("{}: {e}", work.display())))?;
        let apk = work.join("app.apk");
        let exact = std::env::current_exe().map_err(|e| refusal(e.to_string()))?;
        let mut build = Command::new("sh");
        build
            .current_dir(contract::root::checkout())
            .arg("android/hybrid/build.sh")
            .arg(&self.app)
            .arg("--out")
            .arg(&apk)
            .args(["--profile", "host-dev", "--core", "--steps"])
            .args(["--all-features", "--abis", abi])
            .envs(exact_android_tool::builder_java().map_err(refusal)?)
            .env("EXACT_ANDROID_TOOLS", exact)
            .env("EXACT_APP_CODE_WORK", work.join("app-code"))
            .stdout(Stdio::inherit());
        output(build, "build the app").map_err(refusal)?;
        Ok(apk)
    }
}

fn refusal(why: impl Into<String>) -> Refusals {
    vec![refused(why, None)]
}

fn output(mut command: Command, step: &str) -> Result<Output, String> {
    let out = command.output().map_err(|e| format!("{step}: {e}"))?;
    if out.status.success() {
        return Ok(out);
    }
    let (stdout, stderr) = (&out.stdout, &out.stderr);
    let text = [stderr, stdout].map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned());
    Err(format!("{step}: {}", text.join("\n").trim()))
}

impl Device {
    fn target(&self) -> &'static str {
        match self.abi {
            "armeabi-v7a" => "armv7-linux-androideabi",
            _ => "aarch64-linux-android",
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut adb = Command::new(&self.adb);
        adb.args(["-s", &self.serial]).args(args);
        adb
    }

    fn run(&self, args: &[&str], step: &str) -> Result<Output, String> {
        output(self.command(args), step)
    }

    /// Writes the library where only the app and the shell of a debuggable app can, under a new
    /// name and read-only, and starts the app again.
    fn send(
        &self,
        package: &str,
        library: &Path,
        name: &str,
        file_label: &str,
    ) -> Result<(), String> {
        let unread = |e: std::io::Error| format!("{}: {e}", library.display());
        let file = fs::File::open(library).map_err(unread)?;
        let size = file.metadata().map_err(unread)?.len();
        // `cat` also succeeds when the connection ends early.
        let write = format!(
            "set -e; mkdir -p code_cache/exact-app-code; cd code_cache/exact-app-code; \
             cat > {name}; [ $(wc -c < {name}) -eq {size} ] || \
             {{ rm -f {name}; echo The device got a part of the library. >&2; exit 1; }}; \
             chmod 400 {name}; echo {name} > next; mv next current; \
             for old in *.so *.dex; do [ \"$old\" = \"{name}\" ] || rm -f \"$old\"; done"
        );
        let mut adb = self.command(&["shell", "-T", "run-as", package, "sh", "-c"]);
        adb.arg(format!("'{write}' && {}", starting(package, true)))
            .stdin(file);
        started(&output(adb, &format!("send {file_label} to the app"))?.stdout)
    }

    fn start(&self, package: &str, again: bool) -> Result<(), String> {
        let out = self.run(&["shell", &starting(package, again)], "start the app")?;
        started(&out.stdout)
    }
}

/// Ends the app and opens it, `again` at the page that it showed.
fn starting(package: &str, again: bool) -> String {
    let extra = if again {
        " --ez exact_keep_page true"
    } else {
        ""
    };
    format!("am start -S -n {package}/exact.android.ExactActivity{extra} 2>&1")
}

/// `am` reports most failures only in its text.
fn started(text: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(text);
    match text.lines().rfind(|line| line.starts_with("Error")) {
        Some(why) => Err(format!("start the app: {why}")),
        None => Ok(()),
    }
}

/// What the app is built for, in its own order.
fn abis(app: &Path) -> Result<Vec<&'static str>, String> {
    let declared = exact_android_tool::android_abis(&Manifest::read(app)?.json)?;
    let declared = declared.as_deref().unwrap_or("arm64-v8a").split(',');
    let known = |abi| match abi {
        "armeabi-v7a" => "armeabi-v7a",
        _ => "arm64-v8a",
    };
    Ok(declared.map(known).collect())
}

fn find_device(app: &Path) -> Result<Device, String> {
    let sdk = exact_toolchain_api::android_sdk::root();
    let adb = sdk.map(|sdk| sdk.join("platform-tools/adb"));
    let adb = adb
        .filter(|adb| adb.is_file())
        .unwrap_or_else(|| "adb".into());
    let mut list = Command::new(&adb);
    list.arg("devices");
    let list = output(list, "list the Android devices")?;
    let wanted = std::env::var("ANDROID_SERIAL").ok();
    let serial = choose(&String::from_utf8_lossy(&list.stdout), wanted.as_deref())?;
    let mut device = Device {
        adb,
        serial,
        abi: "arm64-v8a",
    };
    let runs = device.run(
        &["shell", "getprop", "ro.product.cpu.abilist"],
        "read the ABIs of the device",
    )?;
    let runs = String::from_utf8_lossy(&runs.stdout).trim().to_owned();
    let built = abis(app)?;
    device.abi = built
        .iter()
        .copied()
        .find(|abi| runs.split(',').any(|name| name == *abi))
        .ok_or_else(|| {
            let built = built.join(", ");
            format!("The device runs {runs}, and the app is built for {built}.")
        })?;
    Ok(device)
}

/// The one device in the text of `adb devices`, or the one that `ANDROID_SERIAL` names.
fn choose(list: &str, wanted: Option<&str>) -> Result<String, String> {
    let rows = list.lines().skip(1).filter_map(|row| row.split_once('\t'));
    let online: Vec<_> = rows
        .filter(|(_, state)| state.trim() == "device")
        .map(|(serial, _)| serial)
        .collect();
    match (wanted.filter(|serial| !serial.is_empty()), &online[..]) {
        (Some(serial), _) if online.contains(&serial) => Ok(serial.to_owned()),
        (Some(serial), _) => Err(format!(
            "The Android device {serial} of ANDROID_SERIAL is not connected."
        )),
        (None, [only]) => Ok((*only).to_owned()),
        (None, []) => Err("Connect an Android device or start an emulator.".into()),
        (None, many) => Err(format!(
            "Set ANDROID_SERIAL to one of the connected Android devices: {}.",
            many.join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_goes_to_the_named_device_or_the_only_one() {
        let one = "List of devices attached\nemulator-5554\tdevice\nR5\tunauthorized\n\n";
        let two = "List of devices attached\nemulator-5554\tdevice\nR5\tdevice\n";
        assert_eq!(choose(one, None).unwrap(), "emulator-5554");
        assert_eq!(choose(two, Some("R5")).unwrap(), "R5");
        assert!(choose(one, Some("R5")).unwrap_err().contains("R5"));
        assert!(choose(two, None).unwrap_err().contains("emulator-5554, R5"));
        assert!(choose("List of devices attached\n", Some("")).is_err());
    }

    #[test]
    fn a_failure_that_am_only_prints_is_an_error() {
        let start = "Stopping: a.b\nStarting: Intent { cmp=a.b/exact.android.ExactActivity }\n";
        assert_eq!(started(start.as_bytes()), Ok(()));
        let missing = format!("{start}Error type 3\nError: Activity class does not exist.\n");
        assert_eq!(
            started(missing.as_bytes()),
            Err("start the app: Error: Activity class does not exist.".into())
        );
    }

    #[test]
    fn the_app_is_built_for_an_abi_of_its_manifest() {
        let app = tempfile::tempdir().unwrap();
        let found = |host: &str| {
            let text = format!(r#"{{"app":{{"id":"dev.exact.x","name":"X"}}{host}}}"#);
            fs::write(app.path().join("app.json"), text).unwrap();
            abis(app.path())
        };
        assert_eq!(found("").unwrap(), ["arm64-v8a"]);
        let old = r#","host":{"android":{"abis":["armeabi-v7a"]}}"#;
        assert_eq!(found(old).unwrap(), ["armeabi-v7a"]);
        assert!(found(&old.replace("armeabi-v7a", "x86")).is_err());
    }

    #[test]
    fn changing_kotlin_package_requests_a_full_rebuild() {
        let app = tempfile::tempdir().unwrap();
        fs::write(
            app.path().join("app.kt"),
            "package old.pkg\nval exactApp = exactExport(::Notes, \"greeting\")\n",
        )
        .unwrap();
        let mut runner = AndroidRunner::new(app.path().to_owned());
        runner.device = Some(Device {
            adb: PathBuf::from("adb"),
            serial: "emulator-5554".into(),
            abi: "arm64-v8a",
        });
        runner.installed = Some(Installed {
            package: "dev.exact.x".into(),
            minimum: 29,
            language: app_code::Language::Kotlin,
            sources: vec!["greeting".into()],
            entry_class: Some("old.pkg.ExactAppEntry".into()),
        });
        // Changing `package` in app.kt must return None so `build_again` performs a full APK build.
        fs::write(
            app.path().join("app.kt"),
            "package new.pkg\nval exactApp = exactExport(::Notes, \"greeting\")\n",
        )
        .unwrap();
        assert!(runner.reload_app_code().is_none());
    }
}
