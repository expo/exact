//! Kotlin compilation for `app.kt` on Android/JVM and browser WebAssembly.
//! Reuses cached `exact-app.jar` and `wasm-klib` so edits recompile only `app.kt` and its entry.
use crate::{
    cached, collect_ext, env_value, fingerprint, lock_work, run, write_changed, write_depfile,
    Built, Language, Package,
};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const CP_SEP: &str = if cfg!(windows) { ";" } else { ":" };

const ENTRY_KT: &str = "\
class ExactAppEntry(afterFailure: Boolean) : exact.app.App by exactApp.makeApp(afterFailure) {
    companion object {
        @JvmStatic fun encodedExports(): ByteArray = exactApp.encodedExports()
    }
}
";

const WASM_ENTRY_KT: &str = "\
@file:OptIn(kotlin.wasm.ExperimentalWasmInterop::class)
import exact.app.WasmLibrary
import kotlin.wasm.WasmExport

private val exactWasmLib: WasmLibrary by lazy {
    WasmLibrary(exportsBytes = exactApp.encodedExports(), functionCount = 0, makeApp = exactApp.makeApp)
}
@WasmExport(\"exact_library\") fun exactLibrary(): Int = exactWasmLib.library()
@WasmExport(\"exact_reserve\") fun exactReserve(length: Int): Int = exactWasmLib.reserve(length)
@WasmExport(\"exact_open\") fun exactOpen(hostPtr: Int): Int = exactWasmLib.open(hostPtr)
@WasmExport(\"exact_turn\") fun exactTurn(app: Int, eventsPtr: Int, workPtr: Int): Int = exactWasmLib.turn(app, eventsPtr, workPtr)
@WasmExport(\"exact_release\") fun exactRelease(app: Int) = exactWasmLib.release(app)
@WasmExport(\"exact_close\") fun exactClose(app: Int) = exactWasmLib.close(app)
";

pub(crate) struct KotlinTools {
    pub(crate) java_home: PathBuf,
    pub(crate) java: PathBuf,
    pub(crate) javac: PathBuf,
    pub(crate) kotlinc_js: PathBuf,
    pub(crate) compiler_jar: PathBuf,
    pub(crate) stdlib_jar: PathBuf,
    pub(crate) stdlib_wasm_klib: PathBuf,
}

/// Locates installed JDK and Kotlin compilers from `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME`
/// without downloading anything, returning one actionable sentence if either is missing.
pub(crate) fn find_kotlin_tools() -> Result<KotlinTools, String> {
    let env_path = |var: &str, msg: &str| {
        env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| msg.to_owned())
    };
    let java_home = env_path(
        "EXACT_JAVA_HOME",
        "Building app.kt requires Java (JDK 17+); install a JDK and set EXACT_JAVA_HOME to its home directory.",
    )?;
    let kotlin_home = env_path(
        "EXACT_KOTLIN_HOME",
        "Building app.kt requires Kotlin; install Kotlin (kotlinc) and set EXACT_KOTLIN_HOME to its directory.",
    )?;
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let (java, javac) = (
        java_home.join(format!("bin/java{ext}")),
        java_home.join(format!("bin/javac{ext}")),
    );
    if !java.is_file() {
        return Err(format!(
            "EXACT_JAVA_HOME ({}) does not contain bin/java; install a JDK and point EXACT_JAVA_HOME to it.",
            java_home.display()
        ));
    }
    let compiler_jar = kotlin_home.join("lib/kotlin-compiler.jar");
    let stdlib_jar = kotlin_home.join("lib/kotlin-stdlib.jar");
    if !kotlin_home.join("bin/kotlinc").is_file()
        || !stdlib_jar.is_file()
        || !compiler_jar.is_file()
    {
        return Err(format!(
            "EXACT_KOTLIN_HOME ({}) is missing bin/kotlinc, lib/kotlin-compiler.jar or lib/kotlin-stdlib.jar; install Kotlin and point EXACT_KOTLIN_HOME to it.",
            kotlin_home.display()
        ));
    }
    Ok(KotlinTools {
        java_home,
        java,
        javac,
        kotlinc_js: kotlin_home.join("bin/kotlinc-js"),
        compiler_jar,
        stdlib_jar,
        stdlib_wasm_klib: kotlin_home.join("lib/kotlin-stdlib-wasm-js.klib"),
    })
}

pub fn check_kotlin_tools() -> Result<(), String> {
    find_kotlin_tools().map(|_| ())
}

pub fn check_kotlin_wasm_tools() -> Result<(), String> {
    let tools = find_kotlin_tools()?;
    if !tools.kotlinc_js.is_file() || !tools.stdlib_wasm_klib.is_file() {
        let dir = tools
            .stdlib_wasm_klib
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new(""));
        return Err(format!(
            "Building app.kt for the web requires kotlinc-js and kotlin-stdlib-wasm-js.klib in EXACT_KOTLIN_HOME ({}); install Kotlin 2.5+ and point EXACT_KOTLIN_HOME to it.",
            dir.display()
        ));
    }
    Ok(())
}

fn validated_kotlin_source(source: &Path) -> Result<PathBuf, String> {
    let source = source
        .canonicalize()
        .map_err(|e| format!("{}: {e}", source.display()))?;
    let text = fs::read_to_string(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let _ = Language::Kotlin.sources_in(&text)?;
    Ok(source)
}

fn run_kotlinc_jvm(
    tools: &KotlinTools,
    cp: &str,
    extra: &[&str],
    out_jar: &Path,
    sources: &[PathBuf],
    what: &str,
) -> Result<(), String> {
    let mut cmd = Command::new(&tools.java);
    cmd.args([
        "-XX:TieredStopAtLevel=1",
        "-XX:+UseSerialGC",
        "-Xmx1G",
        "-cp",
    ])
    .arg(&tools.compiler_jar)
    .args([
        "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler",
        "-no-stdlib",
        "-no-reflect",
        "-jvm-target",
        "17",
    ])
    .args(extra)
    .args(["-cp", cp, "-d"])
    .arg(out_jar)
    .args(sources);
    run(cmd, what)
}

fn kotlinc_wasm(tools: &KotlinTools, libs: &str, out_dir: &Path, name: &str) -> Command {
    let mut cmd = Command::new(&tools.kotlinc_js);
    cmd.env("JAVA_HOME", &tools.java_home)
        .args([
            "-Xwasm",
            "-Xwasm-target=wasm-js",
            "-libraries",
            libs,
            "-ir-output-dir",
        ])
        .arg(out_dir)
        .args(["-ir-output-name", name, "-Xir-module-name", name]);
    cmd
}

fn find_android_platform_jar() -> Option<PathBuf> {
    let sdk = env::var_os("ANDROID_HOME")
        .or_else(|| env::var_os("ANDROID_SDK_ROOT"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)?;
    let mut jars: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(sdk.join("platforms"))
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name();
            let ver = name.to_str()?.strip_prefix("android-")?;
            let key: Vec<u32> = ver
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|p| p.parse().ok())
                .collect();
            let jar = e.path().join("android.jar");
            (!key.is_empty() && jar.is_file()).then_some((key, jar))
        })
        .collect();
    jars.sort_by(|(a, _), (b, _)| a.cmp(b));
    jars.pop().map(|(_, jar)| jar)
}

/// Compiles tiny compile-only `android.app.{Application,Activity}` stubs so `exact-app.jar`
/// exposes typed Android platform handles without bundling Android SDK classes into the jar.
pub(crate) fn ensure_android_stubs_jar(
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_out = work.join("kotlin-sdk");
    fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;
    let stubs_jar = sdk_out.join("android-stubs.jar");
    let stamp = fingerprint(&["android-stubs-v1"], &[&tools.java], &[])?;
    cached(
        &sdk_out.join("android-stubs.stamp"),
        &stamp,
        stubs_jar.is_file(),
        || {
            let src_dir = sdk_out.join("android-stubs-src/android/app");
            let cls_dir = sdk_out.join("android-stubs-cls");
            let _ = fs::remove_dir_all(&cls_dir);
            fs::create_dir_all(&src_dir).map_err(|e| format!("{}: {e}", src_dir.display()))?;
            fs::create_dir_all(&cls_dir).map_err(|e| format!("{}: {e}", cls_dir.display()))?;
            let app_java = src_dir.join("Application.java");
            let act_java = src_dir.join("Activity.java");
            write_changed(
                &app_java,
                "package android.app;\npublic class Application {}\n",
            )?;
            write_changed(
                &act_java,
                "package android.app;\npublic class Activity {}\n",
            )?;
            let javac = tools.java_home.join("bin/javac");
            let jar = tools.java_home.join("bin/jar");
            let mut c = Command::new(&javac);
            c.args(["--release", "17", "-d"])
                .arg(&cls_dir)
                .arg(&app_java)
                .arg(&act_java);
            run(c, "compile Android handle stubs")?;
            let mut j = Command::new(&jar);
            j.args(["cf"]).arg(&stubs_jar).arg("-C").arg(&cls_dir).arg(".");
            run(j, "archive Android handle stubs")?;
            Ok(())
        },
    )?;
    Ok(stubs_jar)
}

pub(crate) fn ensure_exact_app_jar(
    root: &Path,
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_out = work.join("kotlin-sdk");
    fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;
    let sdk_jar = sdk_out.join("exact-app.jar");
    let stubs_jar = ensure_android_stubs_jar(work, tools)?;
    let kotlin_root = root.join("app-library/kotlin");
    let mut sources = collect_ext(&kotlin_root.join("src/common"), "kt")?;
    sources.extend(collect_ext(&kotlin_root.join("src/jvm"), "kt")?);
    let stamp = fingerprint(
        &["jvm-17-handles"],
        &[&tools.java, &tools.compiler_jar, &tools.stdlib_jar, &stubs_jar],
        &sources,
    )?;
    cached(
        &sdk_out.join("jvm.stamp"),
        &stamp,
        sdk_jar.is_file(),
        || {
            let cp = format!("{}{CP_SEP}{}", tools.stdlib_jar.display(), stubs_jar.display());
            run_kotlinc_jvm(
                tools,
                &cp,
                &["-Werror"],
                &sdk_jar,
                &sources,
                "compile exact.app (Kotlin)",
            )
        },
    )?;
    Ok(sdk_jar)
}

impl Package<'_> {
    pub(crate) fn build_kotlin(&self, release: bool, source: &Path) -> Result<Built, String> {
        if self.target.starts_with("wasm32") {
            return self.build_kotlin_wasm(release, source);
        }
        let tools = find_kotlin_tools()?;
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("kotlin").join(self.target).join(mode);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

        let source = validated_kotlin_source(source)?;
        let sdk_jar = ensure_exact_app_jar(self.root, self.work, &tools)?;
        let stubs_jar = ensure_android_stubs_jar(self.work, &tools)?;
        let entry_kt = out_dir.join("ExactEntry.kt");
        write_changed(&entry_kt, ENTRY_KT)?;
        let app_jar = out_dir.join("app.jar");
        let android_jar = self
            .target
            .contains("android")
            .then(find_android_platform_jar)
            .flatten();
        let platform_cp = android_jar.as_deref().unwrap_or(&stubs_jar);
        let cp = format!(
            "{}{CP_SEP}{}{CP_SEP}{}",
            sdk_jar.display(),
            tools.stdlib_jar.display(),
            platform_cp.display()
        );
        run_kotlinc_jvm(
            &tools,
            &cp,
            &[],
            &app_jar,
            &[source.clone(), entry_kt],
            "compile app.kt",
        )?;

        let stage_dir = self.work.join("kotlin");
        fs::copy(&sdk_jar, stage_dir.join("exact-app.jar"))
            .map_err(|e| format!("copy exact-app.jar: {e}"))?;
        fs::copy(&app_jar, stage_dir.join("app.jar")).map_err(|e| format!("copy app.jar: {e}"))?;

        let shim_c = self.root.join("app-library/kotlin/shim/exact_kotlin_app.c");
        let lower = self.target.replace('-', "_");
        let cc_bin = env_value(self.env, &format!("CC_{lower}")).unwrap_or("clang");
        let ar_bin = env_value(self.env, &format!("AR_{lower}")).unwrap_or("ar");

        let shim_o = out_dir.join("exact_kotlin_app.o");
        let mut cc = Command::new(cc_bin);
        cc.args([
            "-std=c11",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
        ])
        .arg(if release { "-O2" } else { "-O0" })
        .arg("-I")
        .arg(self.root.join("app-library/abi/include"));
        if !self.target.contains("android") {
            let jni_inc = tools.java_home.join("include");
            let md = if cfg!(target_os = "macos") {
                "darwin"
            } else {
                "linux"
            };
            cc.arg("-I").arg(&jni_inc).arg("-I").arg(jni_inc.join(md));
        }
        cc.arg("-c").arg(&shim_c).arg("-o").arg(&shim_o);
        run(cc, "compile Kotlin JNI shim")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        let _ = fs::remove_file(&library);
        let mut ar = Command::new(ar_bin);
        ar.arg("rcs").arg(&library).arg(&shim_o);
        run(ar, "archive app.kt shim")?;

        write_depfile(&library, [source.as_path()])?;
        Ok(Built {
            library,
            files: vec![source],
            link_flags: Vec::new(),
        })
    }

    fn build_kotlin_wasm(&self, release: bool, source: &Path) -> Result<Built, String> {
        check_kotlin_wasm_tools()?;
        let tools = find_kotlin_tools()?;
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("kotlin").join(self.target).join(mode);
        let app_klib_dir = out_dir.join("app-klib");
        fs::create_dir_all(&app_klib_dir)
            .map_err(|e| format!("{}: {e}", app_klib_dir.display()))?;

        let source = validated_kotlin_source(source)?;
        let sdk_klib_dir = ensure_exact_app_wasm_klib(self.root, self.work, &tools)?;
        let entry_path = out_dir.join("ExactWasmEntry.kt");
        write_changed(&entry_path, WASM_ENTRY_KT)?;

        let libs = format!(
            "{}{CP_SEP}{}",
            tools.stdlib_wasm_klib.display(),
            sdk_klib_dir.display()
        );
        let mut compile = kotlinc_wasm(&tools, &libs, &app_klib_dir, "exact_app_code");
        compile.arg("-nopack").arg(&source).arg(&entry_path);
        run(compile, "compile app.kt")?;

        // Link with standardized Wasm exception handling (supported in Chrome and WebKit).
        let mut link = kotlinc_wasm(&tools, &libs, &out_dir, "exact_app_code");
        link.args([
            "-Xwasm-use-new-exception-proposal",
            "-Xir-produce-js",
            "-Xir-dce",
        ])
        .arg(format!("-Xinclude={}", app_klib_dir.display()));
        run(link, "link app.kt (wasm)")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        write_depfile(&library, [source.as_path()])?;
        Ok(Built {
            library,
            files: vec![source],
            link_flags: Vec::new(),
        })
    }
}

fn ensure_exact_app_wasm_klib(
    root: &Path,
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_root = work.join("kotlin-sdk");
    let sdk_out = sdk_root.join("wasm-klib");
    fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;

    let kotlin_root = root.join("app-library/kotlin");
    let mut sources = collect_ext(&kotlin_root.join("src/common"), "kt")?;
    sources.push(kotlin_root.join("src/wasm/Platform.kt"));
    let stamp = fingerprint(
        &["wasm-js"],
        &[
            &tools.java,
            &tools.kotlinc_js,
            &tools.compiler_jar,
            &tools.stdlib_wasm_klib,
        ],
        &sources,
    )?;
    cached(
        &sdk_root.join("wasm.stamp"),
        &stamp,
        sdk_out.join("default").is_dir(),
        || {
            let _ = fs::remove_dir_all(&sdk_out);
            fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;
            let libs = tools.stdlib_wasm_klib.to_string_lossy();
            let mut cmd = kotlinc_wasm(tools, &libs, &sdk_out, "exact_app_wasm");
            cmd.arg("-nopack").args(&sources);
            run(cmd, "compile exact.app (Kotlin/Wasm)")
        },
    )?;
    Ok(sdk_out)
}

const WORKER_JAVA: &str = r#"import com.android.tools.r8.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Paths;
import java.util.*;
import org.jetbrains.kotlin.cli.common.ExitCode;
import org.jetbrains.kotlin.cli.jvm.K2JVMCompiler;

public final class ExactKotlinDevWorker {
    private static String encode(String s) { return s.replace("\r", "").replace("\n", "\\n"); }
    public static void main(String[] args) throws Exception {
        final PrintStream proto = System.out;
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        K2JVMCompiler compiler = new K2JVMCompiler();
        for (String line; (line = in.readLine()) != null; ) {
            if (line.isEmpty()) continue;
            ByteArrayOutputStream toolBuf = new ByteArrayOutputStream();
            PrintStream toolPs = new PrintStream(toolBuf, true, StandardCharsets.UTF_8);
            System.setOut(toolPs);
            System.setErr(toolPs);
            final StringBuilder d8Errors = new StringBuilder();
            try {
                String[] p = line.split("\t");
                String cp = p[0] + File.pathSeparator + p[1];
                List<String> kargs = new ArrayList<>(Arrays.asList(
                    "-no-stdlib", "-no-reflect", "-jvm-target", "17", "-cp", cp, "-d", p[3]
                ));
                kargs.addAll(Arrays.asList(p).subList(6, p.length));
                if (compiler.exec(toolPs, kargs.toArray(new String[0])) != ExitCode.OK) {
                    toolPs.flush();
                    proto.println("ERR\t" + encode(toolBuf.toString(StandardCharsets.UTF_8)));
                    proto.flush();
                    continue;
                }
                DiagnosticsHandler handler = new DiagnosticsHandler() {
                    @Override public void error(Diagnostic d) {
                        if (d8Errors.length() > 0) d8Errors.append('\n');
                        if (d.getOrigin() != null) d8Errors.append(d.getOrigin()).append(": ");
                        d8Errors.append(d.getDiagnosticMessage());
                    }
                    @Override public void warning(Diagnostic d) {}
                    @Override public void info(Diagnostic d) {}
                };
                D8.run(D8Command.builder(handler)
                    .setMinApiLevel(Integer.parseInt(p[5]))
                    .addLibraryFiles(Paths.get(p[2]))
                    .addClasspathFiles(Paths.get(p[0]), Paths.get(p[1]))
                    .addProgramFiles(Paths.get(p[3]))
                    .setOutput(Paths.get(p[4]), OutputMode.DexIndexed)
                    .build());
                proto.println("OK");
            } catch (Throwable t) {
                toolPs.flush();
                String msg = d8Errors.length() > 0
                    ? d8Errors.toString()
                    : (toolBuf.toString(StandardCharsets.UTF_8).trim() + "\n" + t).trim();
                proto.println("ERR\t" + encode(msg));
            }
            proto.flush();
        }
    }
}
"#;

/// Session-owned warm JVM worker that runs `K2JVMCompiler` + `D8` in-process for fast `app.kt`
/// reloads in `exact dev android`. Holds no process-wide state (P12) and shuts down on drop.
pub struct KotlinDevCompiler {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    root: PathBuf,
    work: PathBuf,
    d8_jar: PathBuf,
    android_jar: PathBuf,
}

enum WorkerOutcome {
    Ok,
    CompileError(String),
    Crashed(String),
}

impl KotlinDevCompiler {
    pub fn start(
        root: &Path,
        work: &Path,
        d8_jar: &Path,
        android_jar: &Path,
    ) -> Result<Self, String> {
        let _lock = lock_work(work)?;
        let tools = find_kotlin_tools()?;
        let _ = ensure_exact_app_jar(root, work, &tools)?;
        let (child, stdin, stdout) = Self::spawn_worker(work, d8_jar, &tools)?;
        Ok(Self {
            child,
            stdin,
            stdout,
            root: root.to_owned(),
            work: work.to_owned(),
            d8_jar: d8_jar.to_owned(),
            android_jar: android_jar.to_owned(),
        })
    }

    fn spawn_worker(
        work: &Path,
        d8_jar: &Path,
        tools: &KotlinTools,
    ) -> Result<(Child, ChildStdin, BufReader<ChildStdout>), String> {
        let worker_dir = work.join("kotlin-dev-worker");
        fs::create_dir_all(&worker_dir).map_err(|e| format!("{}: {e}", worker_dir.display()))?;
        let stamp = fingerprint(
            &[WORKER_JAVA],
            &[&tools.javac, &tools.java, &tools.compiler_jar, d8_jar],
            &[],
        )?;
        cached(
            &worker_dir.join("worker.stamp"),
            &stamp,
            worker_dir.join("ExactKotlinDevWorker.class").is_file(),
            || {
                let java_src = worker_dir.join("ExactKotlinDevWorker.java");
                fs::write(&java_src, WORKER_JAVA.as_bytes())
                    .map_err(|e| format!("{}: {e}", java_src.display()))?;
                let cp = format!(
                    "{}{CP_SEP}{}",
                    tools.compiler_jar.display(),
                    d8_jar.display()
                );
                let mut javac = Command::new(&tools.javac);
                javac
                    .args(["-cp", &cp, "-d"])
                    .arg(&worker_dir)
                    .arg(&java_src);
                run(javac, "compile Kotlin dev worker")
            },
        )?;

        let cp = format!(
            "{}{CP_SEP}{}{CP_SEP}{}",
            worker_dir.display(),
            tools.compiler_jar.display(),
            d8_jar.display()
        );
        let mut child = Command::new(&tools.java)
            .args([
                "-XX:TieredStopAtLevel=1",
                "-XX:+UseSerialGC",
                "-Xmx512m",
                "-cp",
                &cp,
                "ExactKotlinDevWorker",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("start Kotlin dev worker: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or("Kotlin dev worker stdin unavailable")?;
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or("Kotlin dev worker stdout unavailable")?,
        );
        Ok((child, stdin, stdout))
    }

    fn restart(&mut self, tools: &KotlinTools) -> Result<(), String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        (self.child, self.stdin, self.stdout) =
            Self::spawn_worker(&self.work, &self.d8_jar, tools)?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn kill_for_test(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn send_request(&mut self, line: &str) -> WorkerOutcome {
        if let Err(e) = self
            .stdin
            .write_all(line.as_bytes())
            .and_then(|()| self.stdin.flush())
        {
            return WorkerOutcome::Crashed(format!("send app.kt to Kotlin dev worker: {e}"));
        }
        let mut resp = String::new();
        match self.stdout.read_line(&mut resp) {
            Ok(0) => WorkerOutcome::Crashed("Kotlin dev worker exited unexpectedly".into()),
            Err(e) => WorkerOutcome::Crashed(format!("read Kotlin dev worker reply: {e}")),
            Ok(_) => match resp.trim_end_matches(['\r', '\n']) {
                "OK" => WorkerOutcome::Ok,
                other => {
                    let detail = other
                        .strip_prefix("ERR\t")
                        .unwrap_or(other)
                        .replace("\\n", "\n");
                    WorkerOutcome::CompileError(format!("compile app.kt:\n{detail}"))
                }
            },
        }
    }

    /// Compiles ONLY `app.kt` and its generated `ExactEntry.kt` into `classes.dex` inside `dex_dir`.
    pub fn compile_dex(
        &mut self,
        app: &Path,
        min_api: u32,
        dex_dir: &Path,
    ) -> Result<(PathBuf, Vec<PathBuf>), String> {
        let _lock = lock_work(&self.work)?;
        let source = validated_kotlin_source(&app.join(Language::Kotlin.file_name()))?;
        let tools = find_kotlin_tools()?;
        let sdk_jar = ensure_exact_app_jar(&self.root, &self.work, &tools)?;

        let out_dir = self.work.join("kotlin-dev-edit");
        for dir in [&out_dir, dex_dir] {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let entry_kt = out_dir.join("ExactEntry.kt");
        write_changed(&entry_kt, ENTRY_KT)?;
        let app_jar = out_dir.join("app.jar");

        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{min_api}\t{}\t{}\n",
            sdk_jar.display(),
            tools.stdlib_jar.display(),
            self.android_jar.display(),
            app_jar.display(),
            dex_dir.display(),
            source.display(),
            entry_kt.display()
        );
        let mut outcome = self.send_request(&line);
        if matches!(outcome, WorkerOutcome::Crashed(_)) {
            self.restart(&tools)?;
            outcome = self.send_request(&line);
        }
        match outcome {
            WorkerOutcome::Ok => {
                let dex = dex_dir.join("classes.dex");
                if !dex.is_file() {
                    return Err("compile app.kt:\nD8 produced no classes.dex".into());
                }
                Ok((dex, vec![source]))
            }
            WorkerOutcome::CompileError(err) => Err(err),
            WorkerOutcome::Crashed(err) => Err(format!("compile app.kt:\n{err}")),
        }
    }
}

impl Drop for KotlinDevCompiler {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
