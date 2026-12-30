//! Kotlin compilation for `app.kt` on Android/JVM and browser WebAssembly.
//! Reuses cached `exact-app.jar` and `wasm-klib` so edits recompile only `app.kt` and its entry.
use crate::{
    collect_ext, copy_atomic, fingerprint, rename_dir_contents, run, run_atomic_file, sibling_temp,
    unique_tag, write_atomic, write_changed, write_depfile, Built, Language, Package,
};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const CP_SEP: &str = if cfg!(windows) { ";" } else { ":" };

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
    let java = java_home.join(format!("bin/java{ext}"));
    let javac = java_home.join(format!("bin/javac{ext}"));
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

/// Verifies `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME` are configured for building `app.kt`.
pub fn check_kotlin_tools() -> Result<(), String> {
    find_kotlin_tools().map(|_| ())
}

/// Verifies `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME` have Kotlin/Wasm web tools.
pub(crate) fn check_kotlin_wasm_tools() -> Result<(), String> {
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

fn skip_ws_comments(b: &[u8], mut i: usize) -> usize {
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i..i + 2) == Some(b"//") {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b.get(i..i + 2) == Some(b"/*") {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < b.len() && depth > 0 {
                match &b[i..i + 2] {
                    b"/*" => {
                        depth += 1;
                        i += 2;
                    }
                    b"*/" => {
                        depth -= 1;
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
        } else {
            return i;
        }
    }
}

fn skip_balanced(b: &[u8], mut i: usize, open: u8, close: u8) -> Option<usize> {
    if b.get(i) != Some(&open) {
        return Some(i);
    }
    i += 1;
    let mut depth = 1usize;
    while i < b.len() && depth > 0 {
        if b[i] == b'"' || b[i] == b'\'' {
            let q = b[i];
            i += 1;
            while i < b.len() && b[i] != q {
                i += if b[i] == b'\\' && i + 1 < b.len() {
                    2
                } else {
                    1
                };
            }
            i = (i + 1).min(b.len());
        } else {
            if b[i] == open {
                depth += 1;
            } else if b[i] == close {
                depth -= 1;
            }
            i += 1;
        }
    }
    (depth == 0).then_some(i)
}

/// Extracts the optional `package foo.bar` name declared at the top of `app.kt`, skipping UTF-8
/// BOM, comments (including nested `/* ... */`), and `@file:` annotations.
pub(crate) fn kotlin_package(text: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let b = text.as_bytes();
    let mut i = skip_ws_comments(b, 0);
    while text[i..].starts_with("@file") {
        let after = skip_ws_comments(b, i + "@file".len());
        if b.get(after) != Some(&b':') {
            break;
        }
        i = skip_ws_comments(b, after + 1);
        if b.get(i) == Some(&b'[') {
            i = skip_balanced(b, i, b'[', b']')?;
        } else {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'.') {
                i += 1;
            }
            let after_name = skip_ws_comments(b, i);
            if b.get(after_name) == Some(&b'(') {
                i = skip_balanced(b, after_name, b'(', b')')?;
            }
        }
        i = skip_ws_comments(b, i);
    }
    let rest = text[i..].strip_prefix("package")?;
    if !rest.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let start = skip_ws_comments(b, i + "package".len());
    let mut end = start;
    while end < b.len() && (b[end].is_ascii_alphanumeric() || matches!(b[end], b'_' | b'.' | b'`'))
    {
        end += 1;
    }
    let pkg = text[start..end].trim_matches('.');
    (!pkg.is_empty()).then(|| pkg.to_owned())
}

/// Fully qualified JVM class name of the generated entry class for `app.kt`.
pub fn kotlin_entry_class(app: &Path) -> Result<String, String> {
    let path = app.join(Language::Kotlin.file_name());
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(match kotlin_package(&text) {
        Some(pkg) => format!("{pkg}.ExactAppEntry"),
        None => "ExactAppEntry".to_owned(),
    })
}

fn write_kotlin_entry(out_dir: &Path, text: &str) -> Result<(PathBuf, String), String> {
    let (header, class_name) = match kotlin_package(text) {
        Some(pkg) => (format!("package {pkg}\n\n"), format!("{pkg}.ExactAppEntry")),
        None => (String::new(), "ExactAppEntry".to_owned()),
    };
    let entry_kt = format!(
        "{header}class ExactAppEntry(afterFailure: Boolean) : exact.app.App by exactApp.makeApp(afterFailure) {{\n    companion object {{\n        @JvmStatic fun encodedExports(): ByteArray = exactApp.encodedExports()\n    }}\n}}\n"
    );
    let path = out_dir.join("ExactEntry.kt");
    write_changed(&path, &entry_kt)?;
    Ok((path, class_name))
}

fn run_kotlinc_jvm(
    tools: &KotlinTools,
    cp: &str,
    extra: &[&str],
    out_jar: &Path,
    sources: &[PathBuf],
    what: &str,
) -> Result<(), String> {
    let tmp_jar = out_jar.with_file_name(format!(".exact-{}.jar", unique_tag()));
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
    .arg(&tmp_jar)
    .args(sources);
    run_atomic_file(cmd, what, &tmp_jar, out_jar)
}

pub(crate) fn ensure_exact_app_jar(
    root: &Path,
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_out = work.join("kotlin-sdk");
    fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;
    let sdk_jar = sdk_out.join("exact-app.jar");
    let stamp_path = sdk_out.join("jvm.stamp");

    let kotlin_root = root.join("app-library/kotlin");
    let mut sources = collect_ext(&kotlin_root.join("src/common"), "kt")?;
    sources.extend(collect_ext(&kotlin_root.join("src/jvm"), "kt")?);

    let stamp = fingerprint(
        &["jvm-17"],
        &[&tools.java, &tools.compiler_jar, &tools.stdlib_jar],
        &sources,
    )?;
    if sdk_jar.is_file() && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(sdk_jar);
    }

    run_kotlinc_jvm(
        tools,
        &tools.stdlib_jar.to_string_lossy(),
        &["-Werror"],
        &sdk_jar,
        &sources,
        "compile exact.app (Kotlin)",
    )?;
    write_atomic(&stamp_path, stamp.as_bytes())?;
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

        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        let text = fs::read_to_string(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        let _ = Language::Kotlin.sources_in(&text)?;

        let sdk_jar = ensure_exact_app_jar(self.root, self.work, &tools)?;
        let (entry_kt, entry_class) = write_kotlin_entry(&out_dir, &text)?;
        let app_jar = out_dir.join("app.jar");
        let cp = format!(
            "{}{CP_SEP}{}",
            sdk_jar.display(),
            tools.stdlib_jar.display()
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
        copy_atomic(&sdk_jar, &stage_dir.join("exact-app.jar"))?;
        copy_atomic(&app_jar, &stage_dir.join("app.jar"))?;

        let escaped = entry_class.replace('\\', "\\\\").replace('"', "\\\"");
        let sources_c_path = out_dir.join("kotlin_sources.c");
        write_changed(
            &sources_c_path,
            &format!("const char *const exact_kotlin_app_class = \"{escaped}\";\n"),
        )?;

        let shim_c = self.root.join("app-library/kotlin/shim/exact_kotlin_app.c");
        let abi_include = self.root.join("app-library/abi/include");
        let lower = self.target.replace('-', "_");
        let cc_bin = self.env_value(&format!("CC_{lower}")).unwrap_or("clang");
        let ar_bin = self.env_value(&format!("AR_{lower}")).unwrap_or("ar");

        let (shim_o, sources_o) = (
            out_dir.join("exact_kotlin_app.o"),
            out_dir.join("kotlin_sources.o"),
        );
        let compile_c = |src: &Path, obj: &Path, what: &str| {
            let mut cc = Command::new(cc_bin);
            cc.args([
                "-std=c11",
                "-fPIC",
                "-ffunction-sections",
                "-fdata-sections",
            ])
            .arg(if release { "-O2" } else { "-O0" })
            .arg("-I")
            .arg(&abi_include);
            if !self.target.contains("android") {
                let jni_inc = tools.java_home.join("include");
                let md = if cfg!(target_os = "macos") {
                    "darwin"
                } else {
                    "linux"
                };
                cc.arg("-I").arg(&jni_inc).arg("-I").arg(jni_inc.join(md));
            }
            cc.arg("-c").arg(src).arg("-o").arg(obj);
            run(cc, what)
        };
        compile_c(&shim_c, &shim_o, "compile Kotlin JNI shim")?;
        compile_c(&sources_c_path, &sources_o, "compile Kotlin export table")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        let tmp_lib = sibling_temp(&library, "a");
        let mut ar = Command::new(ar_bin);
        ar.arg("rcs").arg(&tmp_lib).arg(&shim_o).arg(&sources_o);
        run_atomic_file(ar, "archive app.kt shim", &tmp_lib, &library)?;

        write_depfile(&library, [source.as_path()])?;
        self.built_in("kotlin", release)
    }

    fn build_kotlin_wasm(&self, release: bool, source: &Path) -> Result<Built, String> {
        check_kotlin_wasm_tools()?;
        let tools = find_kotlin_tools()?;
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("kotlin").join(self.target).join(mode);
        let app_klib_dir = out_dir.join("app-klib");
        fs::create_dir_all(&app_klib_dir)
            .map_err(|e| format!("{}: {e}", app_klib_dir.display()))?;

        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        let text = fs::read_to_string(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        let _ = Language::Kotlin.sources_in(&text)?;

        let sdk_klib_dir = ensure_exact_app_wasm_klib(self.root, self.work, &tools)?;
        let pkg_header = kotlin_package(&text)
            .map(|pkg| format!("package {pkg}\n\n"))
            .unwrap_or_default();
        let entry_kt = format!(
            "@file:OptIn(kotlin.wasm.ExperimentalWasmInterop::class)\n\
             {pkg_header}\
             import exact.app.WasmLibrary\n\
             import kotlin.wasm.WasmExport\n\n\
             private val exactWasmLib: WasmLibrary by lazy {{\n\
                 WasmLibrary(exportsBytes = exactApp.encodedExports(), functionCount = 0, makeApp = exactApp.makeApp)\n\
             }}\n\
             @WasmExport(\"exact_library\") fun exactLibrary(): Int = exactWasmLib.library()\n\
             @WasmExport(\"exact_reserve\") fun exactReserve(length: Int): Int = exactWasmLib.reserve(length)\n\
             @WasmExport(\"exact_open\") fun exactOpen(hostPtr: Int): Int = exactWasmLib.open(hostPtr)\n\
             @WasmExport(\"exact_turn\") fun exactTurn(app: Int, eventsPtr: Int, workPtr: Int): Int = exactWasmLib.turn(app, eventsPtr, workPtr)\n\
             @WasmExport(\"exact_release\") fun exactRelease(app: Int) = exactWasmLib.release(app)\n\
             @WasmExport(\"exact_close\") fun exactClose(app: Int) = exactWasmLib.close(app)\n"
        );
        let entry_path = out_dir.join("ExactWasmEntry.kt");
        write_changed(&entry_path, &entry_kt)?;

        let libs = format!(
            "{}{CP_SEP}{}",
            tools.stdlib_wasm_klib.display(),
            sdk_klib_dir.display()
        );
        let mut compile = Command::new(&tools.kotlinc_js);
        compile
            .env("JAVA_HOME", &tools.java_home)
            .args([
                "-Xwasm",
                "-Xwasm-target=wasm-js",
                "-libraries",
                &libs,
                "-ir-output-dir",
            ])
            .arg(&app_klib_dir)
            .args([
                "-ir-output-name",
                "exact_app_code",
                "-nopack",
                "-Xir-module-name=exact_app_code",
            ])
            .arg(&source)
            .arg(&entry_path);
        run(compile, "compile app.kt")?;

        // Link with standardized Wasm exception handling (supported in Chrome and WebKit).
        let mut link = Command::new(&tools.kotlinc_js);
        link.env("JAVA_HOME", &tools.java_home)
            .args([
                "-Xwasm",
                "-Xwasm-target=wasm-js",
                "-Xwasm-use-new-exception-proposal",
                "-libraries",
                &libs,
            ])
            .arg(format!("-Xinclude={}", app_klib_dir.display()))
            .arg("-ir-output-dir")
            .arg(&out_dir)
            .args([
                "-ir-output-name",
                "exact_app_code",
                "-Xir-produce-js",
                "-Xir-module-name=exact_app_code",
                "-Xir-dce",
            ]);
        run(link, "link app.kt (wasm)")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        write_depfile(&library, [source.as_path()])?;
        self.built_in("kotlin", release)
    }
}

fn ensure_exact_app_wasm_klib(
    root: &Path,
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_root = work.join("kotlin-sdk");
    fs::create_dir_all(&sdk_root).map_err(|e| format!("{}: {e}", sdk_root.display()))?;
    let sdk_out = sdk_root.join("wasm-klib");
    let stamp_path = sdk_root.join("wasm.stamp");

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
    if sdk_out.join("default").is_dir()
        && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(sdk_out);
    }

    let tmp_out = sdk_root.join(format!(".wasm-klib-{}", unique_tag()));
    fs::create_dir_all(&tmp_out).map_err(|e| format!("{}: {e}", tmp_out.display()))?;
    let mut cmd = Command::new(&tools.kotlinc_js);
    cmd.env("JAVA_HOME", &tools.java_home)
        .args(["-Xwasm", "-Xwasm-target=wasm-js", "-libraries"])
        .arg(&tools.stdlib_wasm_klib)
        .arg("-ir-output-dir")
        .arg(&tmp_out)
        .args([
            "-ir-output-name",
            "exact_app_wasm",
            "-nopack",
            "-Xir-module-name=exact_app_wasm",
        ])
        .args(&sources);
    if let Err(err) = run(cmd, "compile exact.app (Kotlin/Wasm)") {
        let _ = fs::remove_dir_all(&tmp_out);
        return Err(err);
    }
    let old_out = sdk_root.join(format!(".wasm-klib-old-{}", unique_tag()));
    if sdk_out.exists() {
        let _ = fs::rename(&sdk_out, &old_out);
    }
    if let Err(err) = fs::rename(&tmp_out, &sdk_out) {
        let _ = fs::remove_dir_all(&tmp_out);
        let _ = fs::rename(&old_out, &sdk_out);
        return Err(format!("rename wasm-klib: {err}"));
    }
    let _ = fs::remove_dir_all(&old_out);
    write_atomic(&stamp_path, stamp.as_bytes())?;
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
    private static String encode(String s) {
        return s.replace("\r", "").replace("\n", "\\n");
    }

    public static void main(String[] args) throws Exception {
        // Reserve original stdout strictly for single-line replies so tool output cannot mix in.
        final PrintStream proto = System.out;
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        K2JVMCompiler compiler = new K2JVMCompiler();
        for (String line; (line = in.readLine()) != null; ) {
            if (line.isEmpty()) continue;
            String[] p = line.split("\t");
            String cp = p[0] + File.pathSeparator + p[1];
            List<String> kargs = new ArrayList<>(Arrays.asList(
                "-no-stdlib", "-no-reflect", "-jvm-target", "17", "-cp", cp, "-d", p[3]
            ));
            kargs.addAll(Arrays.asList(p).subList(6, p.length));

            ByteArrayOutputStream toolBuf = new ByteArrayOutputStream();
            PrintStream toolPs = new PrintStream(toolBuf, true, StandardCharsets.UTF_8);
            System.setOut(toolPs);
            System.setErr(toolPs);

            if (compiler.exec(toolPs, kargs.toArray(new String[0])) != ExitCode.OK) {
                toolPs.flush();
                proto.println("ERR\t" + encode(toolBuf.toString(StandardCharsets.UTF_8)));
                proto.flush();
                continue;
            }

            final StringBuilder d8Errors = new StringBuilder();
            DiagnosticsHandler handler = new DiagnosticsHandler() {
                @Override public void error(Diagnostic d) {
                    if (d8Errors.length() > 0) d8Errors.append('\n');
                    if (d.getOrigin() != null) d8Errors.append(d.getOrigin()).append(": ");
                    d8Errors.append(d.getDiagnosticMessage());
                }
                @Override public void warning(Diagnostic d) {}
                @Override public void info(Diagnostic d) {}
            };

            try {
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
    sdk_jar: PathBuf,
    stdlib_jar: PathBuf,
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
        let tools = find_kotlin_tools()?;
        let sdk_jar = ensure_exact_app_jar(root, work, &tools)?;
        let (child, stdin, stdout) = Self::spawn_worker(work, d8_jar, &tools)?;
        Ok(Self {
            child,
            stdin,
            stdout,
            root: root.to_owned(),
            work: work.to_owned(),
            d8_jar: d8_jar.to_owned(),
            android_jar: android_jar.to_owned(),
            sdk_jar,
            stdlib_jar: tools.stdlib_jar,
        })
    }

    fn spawn_worker(
        work: &Path,
        d8_jar: &Path,
        tools: &KotlinTools,
    ) -> Result<(Child, ChildStdin, BufReader<ChildStdout>), String> {
        let worker_dir = work.join("kotlin-dev-worker");
        fs::create_dir_all(&worker_dir).map_err(|e| format!("{}: {e}", worker_dir.display()))?;
        let java_src = worker_dir.join("ExactKotlinDevWorker.java");
        let class_file = worker_dir.join("ExactKotlinDevWorker.class");
        let stamp_path = worker_dir.join("worker.stamp");
        let stamp = fingerprint(
            &[WORKER_JAVA],
            &[&tools.javac, &tools.java, &tools.compiler_jar, d8_jar],
            &[],
        )?;
        if !class_file.is_file()
            || fs::read_to_string(&stamp_path).ok().as_deref() != Some(stamp.as_str())
        {
            write_atomic(&java_src, WORKER_JAVA.as_bytes())?;
            let tmp_dir = worker_dir.join(format!(".tmp-{}", unique_tag()));
            fs::create_dir_all(&tmp_dir).map_err(|e| format!("{}: {e}", tmp_dir.display()))?;
            let cp = format!(
                "{}{CP_SEP}{}",
                tools.compiler_jar.display(),
                d8_jar.display()
            );
            let mut javac = Command::new(&tools.javac);
            javac.args(["-cp", &cp, "-d"]).arg(&tmp_dir).arg(&java_src);
            if let Err(err) = run(javac, "compile Kotlin dev worker") {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(err);
            }
            rename_dir_contents(&tmp_dir, &worker_dir)?;
            write_atomic(&stamp_path, stamp.as_bytes())?;
        }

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

    fn restart(&mut self) -> Result<(), String> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let tools = find_kotlin_tools()?;
        self.sdk_jar = ensure_exact_app_jar(&self.root, &self.work, &tools)?;
        self.stdlib_jar = tools.stdlib_jar.clone();
        (self.child, self.stdin, self.stdout) =
            Self::spawn_worker(&self.work, &self.d8_jar, &tools)?;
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
        let source = app
            .join(Language::Kotlin.file_name())
            .canonicalize()
            .map_err(|e| format!("{}: {e}", app.display()))?;
        let text = fs::read_to_string(&source).map_err(|e| format!("{}: {e}", source.display()))?;
        let _ = Language::Kotlin.sources_in(&text)?;
        let tools = find_kotlin_tools()?;
        self.sdk_jar = ensure_exact_app_jar(&self.root, &self.work, &tools)?;

        let out_dir = self.work.join("kotlin-dev-edit");
        let tag = unique_tag();
        let app_jar = out_dir.join(format!(".app-{tag}.jar"));
        let dex_tmp = dex_dir.join(format!(".dex-{tag}"));
        for dir in [&out_dir, dex_dir, &dex_tmp] {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let (entry_kt, _) = write_kotlin_entry(&out_dir, &text)?;

        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{min_api}\t{}\t{}\n",
            self.sdk_jar.display(),
            self.stdlib_jar.display(),
            self.android_jar.display(),
            app_jar.display(),
            dex_tmp.display(),
            source.display(),
            entry_kt.display()
        );
        let mut outcome = self.send_request(&line);
        if matches!(outcome, WorkerOutcome::Crashed(_)) {
            self.restart()?;
            outcome = self.send_request(&line);
        }
        let _ = fs::remove_file(&app_jar);
        let result = match outcome {
            WorkerOutcome::Ok => {
                let tmp_dex = dex_tmp.join("classes.dex");
                let dex = dex_dir.join("classes.dex");
                if !tmp_dex.is_file() {
                    Err("compile app.kt:\nD8 produced no classes.dex".into())
                } else {
                    fs::rename(&tmp_dex, &dex)
                        .map(|()| (dex, vec![source]))
                        .map_err(|e| format!("rename classes.dex: {e}"))
                }
            }
            WorkerOutcome::CompileError(err) => Err(err),
            WorkerOutcome::Crashed(err) => Err(format!("compile app.kt:\n{err}")),
        };
        let _ = fs::remove_dir_all(&dex_tmp);
        result
    }
}

impl Drop for KotlinDevCompiler {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
