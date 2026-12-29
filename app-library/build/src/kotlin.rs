//! Kotlin compilation for `app.kt` on Android/JVM (and browser WebAssembly in Step 6).
//! Reuses cached `exact-app.jar` so edits recompile only `app.kt` and its generated entry class.
use crate::{run, strip_comments, write_changed, Built, Language, Package};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

pub struct KotlinTools {
    pub java_home: PathBuf,
    pub java: PathBuf,
    pub javac: PathBuf,
    pub kotlinc_js: PathBuf,
    pub compiler_jar: PathBuf,
    pub stdlib_jar: PathBuf,
    pub stdlib_wasm_klib: PathBuf,
}

/// Locates installed JDK and Kotlin compilers from `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME`
/// without downloading anything, returning one actionable sentence if either is missing.
pub fn find_kotlin_tools() -> Result<KotlinTools, String> {
    let java_home = env::var_os("EXACT_JAVA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            "Building app.kt requires Java (JDK 17+); install a JDK and set EXACT_JAVA_HOME to its home directory."
                .to_owned()
        })?;
    let kotlin_home = env::var_os("EXACT_KOTLIN_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            "Building app.kt requires Kotlin; install Kotlin (kotlinc) and set EXACT_KOTLIN_HOME to its directory."
                .to_owned()
        })?;

    let java = java_home.join(if cfg!(windows) {
        "bin/java.exe"
    } else {
        "bin/java"
    });
    let javac = java_home.join(if cfg!(windows) {
        "bin/javac.exe"
    } else {
        "bin/javac"
    });
    if !java.is_file() {
        return Err(format!(
            "EXACT_JAVA_HOME ({}) does not contain bin/java; install a JDK and point EXACT_JAVA_HOME to it.",
            java_home.display()
        ));
    }

    let kotlinc = kotlin_home.join("bin/kotlinc");
    let kotlinc_js = kotlin_home.join("bin/kotlinc-js");
    let compiler_jar = kotlin_home.join("lib/kotlin-compiler.jar");
    let stdlib_jar = kotlin_home.join("lib/kotlin-stdlib.jar");
    let stdlib_wasm_klib = kotlin_home.join("lib/kotlin-stdlib-wasm-js.klib");
    if !kotlinc.is_file() || !stdlib_jar.is_file() || !compiler_jar.is_file() {
        return Err(format!(
            "EXACT_KOTLIN_HOME ({}) is missing bin/kotlinc, lib/kotlin-compiler.jar or lib/kotlin-stdlib.jar; install Kotlin and point EXACT_KOTLIN_HOME to it.",
            kotlin_home.display()
        ));
    }

    Ok(KotlinTools {
        java_home,
        java,
        javac,
        kotlinc_js,
        compiler_jar,
        stdlib_jar,
        stdlib_wasm_klib,
    })
}

/// Verifies `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME` are configured for building `app.kt`.
pub fn check_kotlin_tools() -> Result<(), String> {
    find_kotlin_tools().map(|_| ())
}

/// Verifies `EXACT_JAVA_HOME` and `EXACT_KOTLIN_HOME` have Kotlin/Wasm web tools.
pub fn check_kotlin_wasm_tools() -> Result<(), String> {
    let tools = find_kotlin_tools()?;
    if !tools.kotlinc_js.is_file() || !tools.stdlib_wasm_klib.is_file() {
        return Err(format!(
            "Building app.kt for the web requires kotlinc-js and kotlin-stdlib-wasm-js.klib in EXACT_KOTLIN_HOME ({}); install Kotlin 2.5+ and point EXACT_KOTLIN_HOME to it.",
            tools.stdlib_wasm_klib.parent().and_then(Path::parent).unwrap_or(Path::new("")).display()
        ));
    }
    Ok(())
}

/// Extracts the optional `package foo.bar` name declared at the top of `app.kt`.
pub fn kotlin_package(text: &str) -> Option<String> {
    let clean = strip_comments(text);
    for line in clean.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("package") {
            if rest.chars().next().is_some_and(char::is_whitespace) {
                let pkg = rest.trim().trim_end_matches(';').trim();
                if !pkg.is_empty() {
                    return Some(pkg.to_owned());
                }
            }
        }
        break;
    }
    None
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
        "{header}class ExactAppEntry(afterFailure: Boolean) : exact.app.App by exactApp.makeApp(afterFailure)\n"
    );
    let path = out_dir.join("ExactEntry.kt");
    write_changed(&path, &entry_kt)?;
    Ok((path, class_name))
}

fn collect_kt(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().and_then(|s| s.to_str()) == Some("kt"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no Kotlin sources in {}", dir.display()));
    }
    Ok(files)
}

fn fingerprint(extra: &[&str], files: &[PathBuf]) -> Result<String, String> {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    for part in extra {
        mix(part.as_bytes());
    }
    for file in files {
        mix(file.to_string_lossy().as_bytes());
        let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        mix(&bytes);
    }
    Ok(format!("{hash:016x}\n"))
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
    let mut sources = collect_kt(&kotlin_root.join("src/common"))?;
    sources.extend(collect_kt(&kotlin_root.join("src/jvm"))?);

    let stdlib_meta = fs::metadata(&tools.stdlib_jar)
        .map_err(|e| format!("{}: {e}", tools.stdlib_jar.display()))?;
    let extra = [
        tools.stdlib_jar.to_string_lossy().into_owned(),
        stdlib_meta.len().to_string(),
    ];
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let stamp = fingerprint(&extra_refs, &sources)?;
    if sdk_jar.is_file() && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(sdk_jar);
    }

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
        "-Werror",
        "-cp",
    ])
    .arg(&tools.stdlib_jar)
    .arg("-d")
    .arg(&sdk_jar)
    .args(&sources);
    run(cmd, "compile exact.app (Kotlin)")?;
    fs::write(&stamp_path, stamp).map_err(|e| format!("{}: {e}", stamp_path.display()))?;
    Ok(sdk_jar)
}

fn c_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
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
        let exported = Language::Kotlin.sources_in(&text)?;

        // 1. Build or reuse cached `exact-app.jar`.
        let sdk_jar = ensure_exact_app_jar(self.root, self.work, &tools)?;

        // 2. Compile ONLY `app.kt` + generated `ExactEntry.kt` against `exact-app.jar`.
        let (entry_kt, entry_class) = write_kotlin_entry(&out_dir, &text)?;
        let app_jar = out_dir.join("app.jar");
        let sep = if cfg!(windows) { ";" } else { ":" };
        let cp = format!("{}{sep}{}", sdk_jar.display(), tools.stdlib_jar.display());
        let mut kt = Command::new(&tools.java);
        kt.args([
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
            "-cp",
        ])
        .arg(&cp)
        .arg("-d")
        .arg(&app_jar)
        .arg(&source)
        .arg(&entry_kt);
        run(kt, "compile app.kt")?;

        // Mirror `exact-app.jar` and `app.jar` at stable paths under `work/kotlin/` for build.sh.
        let stage_dir = self.work.join("kotlin");
        fs::copy(&sdk_jar, stage_dir.join("exact-app.jar"))
            .map_err(|e| format!("copy exact-app.jar: {e}"))?;
        fs::copy(&app_jar, stage_dir.join("app.jar")).map_err(|e| format!("copy app.jar: {e}"))?;

        // 3. Compile the slim JNI shim + generated exports table into `libexact_app_code.a`.
        let mut sources_c = format!(
            "#include <stddef.h>\nconst char *const exact_kotlin_app_class = {};\nconst char *const exact_kotlin_sources[] = {{\n",
            c_string_literal(&entry_class)
        );
        for name in &exported {
            sources_c.push_str("    ");
            sources_c.push_str(&c_string_literal(name));
            sources_c.push_str(",\n");
        }
        sources_c.push_str("};\nconst size_t exact_kotlin_source_count = ");
        sources_c.push_str(&exported.len().to_string());
        sources_c.push_str(";\n");
        let sources_c_path = out_dir.join("kotlin_sources.c");
        write_changed(&sources_c_path, &sources_c)?;

        let shim_c = self.root.join("app-library/kotlin/shim/exact_kotlin_app.c");
        let abi_include = self.root.join("app-library/abi/include");
        let lower = self.target.replace('-', "_");
        let cc_bin = self.env_value(&format!("CC_{lower}")).unwrap_or("clang");
        let ar_bin = self.env_value(&format!("AR_{lower}")).unwrap_or("ar");

        let shim_o = out_dir.join("exact_kotlin_app.o");
        let sources_o = out_dir.join("kotlin_sources.o");
        let compile_c = |src: &Path, obj: &Path, what: &str| -> Result<(), String> {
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
                let jni_md = jni_inc.join(if cfg!(target_os = "macos") {
                    "darwin"
                } else {
                    "linux"
                });
                cc.arg("-I").arg(jni_inc).arg("-I").arg(jni_md);
            }
            cc.arg("-c").arg(src).arg("-o").arg(obj);
            run(cc, what)
        };
        compile_c(&shim_c, &shim_o, "compile Kotlin JNI shim")?;
        compile_c(&sources_c_path, &sources_o, "compile Kotlin export table")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        let _ = fs::remove_file(&library);
        let mut ar = Command::new(ar_bin);
        ar.arg("rcs").arg(&library).arg(&shim_o).arg(&sources_o);
        run(ar, "archive app.kt shim")?;

        let dep_line = format!(
            "{}: {}\n",
            library.to_string_lossy().replace(' ', "\\ "),
            source.to_string_lossy().replace(' ', "\\ ")
        );
        fs::write(library.with_extension("d"), dep_line)
            .map_err(|e| format!("write kotlin depfile: {e}"))?;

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

        // 1. Build or reuse cached `exact_app_wasm` klib so edits compile only `app.kt`.
        let sdk_klib_dir = ensure_exact_app_wasm_klib(self.root, self.work, &tools)?;

        // 2. Write `ExactWasmEntry.kt` in the same package as `app.kt`.
        let pkg_header = match kotlin_package(&text) {
            Some(pkg) => format!("package {pkg}\n\n"),
            None => String::new(),
        };
        let entry_kt = format!(
            "@file:OptIn(kotlin.wasm.ExperimentalWasmInterop::class)\n\
             {pkg_header}\
             import exact.app.WasmLibrary\n\
             import kotlin.wasm.WasmExport\n\n\
             private val exactWasmLib: WasmLibrary by lazy {{\n\
                 WasmLibrary(\n\
                     exportsBytes = exactApp.encodedExports(),\n\
                     functionCount = 0,\n\
                     makeApp = exactApp.makeApp,\n\
                 )\n\
             }}\n\n\
             @WasmExport(\"exact_library\")\n\
             fun exactLibrary(): Int = exactWasmLib.library()\n\n\
             @WasmExport(\"exact_reserve\")\n\
             fun exactReserve(length: Int): Int = exactWasmLib.reserve(length)\n\n\
             @WasmExport(\"exact_open\")\n\
             fun exactOpen(hostPtr: Int): Int = exactWasmLib.open(hostPtr)\n\n\
             @WasmExport(\"exact_turn\")\n\
             fun exactTurn(app: Int, eventsPtr: Int, workPtr: Int): Int = exactWasmLib.turn(app, eventsPtr, workPtr)\n\n\
             @WasmExport(\"exact_release\")\n\
             fun exactRelease(app: Int) = exactWasmLib.release(app)\n\n\
             @WasmExport(\"exact_close\")\n\
             fun exactClose(app: Int) = exactWasmLib.close(app)\n"
        );
        let entry_path = out_dir.join("ExactWasmEntry.kt");
        write_changed(&entry_path, &entry_kt)?;

        let sep = if cfg!(windows) { ";" } else { ":" };
        let libs = format!(
            "{}{sep}{}",
            tools.stdlib_wasm_klib.display(),
            sdk_klib_dir.display()
        );

        // Compile `app.kt` + `ExactWasmEntry.kt` into `app-klib/`.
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

        // Link `app-klib/` + cached `exact_app_wasm` klib into browser Wasm-GC artifacts.
        let mut link = Command::new(&tools.kotlinc_js);
        link.env("JAVA_HOME", &tools.java_home)
            .args(["-Xwasm", "-Xwasm-target=wasm-js", "-libraries", &libs])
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
        let dep_line = format!(
            "{}: {}\n",
            library.to_string_lossy().replace(' ', "\\ "),
            source.to_string_lossy().replace(' ', "\\ ")
        );
        fs::write(library.with_extension("d"), dep_line)
            .map_err(|e| format!("write kotlin wasm depfile: {e}"))?;

        self.built_in("kotlin", release)
    }
}

fn ensure_exact_app_wasm_klib(
    root: &Path,
    work: &Path,
    tools: &KotlinTools,
) -> Result<PathBuf, String> {
    let sdk_out = work.join("kotlin-sdk/wasm-klib");
    fs::create_dir_all(&sdk_out).map_err(|e| format!("{}: {e}", sdk_out.display()))?;
    let stamp_path = work.join("kotlin-sdk/wasm.stamp");

    let kotlin_root = root.join("app-library/kotlin");
    let mut sources = collect_kt(&kotlin_root.join("src/common"))?;
    sources.push(kotlin_root.join("src/wasm/Platform.kt"));

    let stdlib_meta = fs::metadata(&tools.stdlib_wasm_klib)
        .map_err(|e| format!("{}: {e}", tools.stdlib_wasm_klib.display()))?;
    let extra = [
        tools.stdlib_wasm_klib.to_string_lossy().into_owned(),
        stdlib_meta.len().to_string(),
    ];
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let stamp = fingerprint(&extra_refs, &sources)?;
    if sdk_out.join("default").is_dir()
        && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(sdk_out);
    }

    let mut cmd = Command::new(&tools.kotlinc_js);
    cmd.env("JAVA_HOME", &tools.java_home)
        .args(["-Xwasm", "-Xwasm-target=wasm-js", "-libraries"])
        .arg(&tools.stdlib_wasm_klib)
        .arg("-ir-output-dir")
        .arg(&sdk_out)
        .args([
            "-ir-output-name",
            "exact_app_wasm",
            "-nopack",
            "-Xir-module-name=exact_app_wasm",
        ])
        .args(&sources);
    run(cmd, "compile exact.app (Kotlin/Wasm)")?;
    fs::write(&stamp_path, stamp).map_err(|e| format!("{}: {e}", stamp_path.display()))?;
    Ok(sdk_out)
}

const WORKER_JAVA: &str = r#"import com.android.tools.r8.D8;
import com.android.tools.r8.D8Command;
import com.android.tools.r8.OutputMode;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;
import org.jetbrains.kotlin.cli.common.ExitCode;
import org.jetbrains.kotlin.cli.jvm.K2JVMCompiler;

public final class ExactKotlinDevWorker {
    public static void main(String[] args) throws Exception {
        BufferedReader in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        K2JVMCompiler compiler = new K2JVMCompiler();
        String line;
        while ((line = in.readLine()) != null) {
            if (line.isEmpty()) continue;
            String[] parts = line.split("\t");
            String cp = parts[0];
            String jarOut = parts[1];
            String dexDir = parts[2];
            int minApi = Integer.parseInt(parts[3]);
            List<String> kargs = new ArrayList<>();
            kargs.add("-no-stdlib");
            kargs.add("-no-reflect");
            kargs.add("-jvm-target");
            kargs.add("17");
            kargs.add("-cp");
            kargs.add(cp);
            kargs.add("-d");
            kargs.add(jarOut);
            for (int i = 4; i < parts.length; i++) {
                kargs.add(parts[i]);
            }
            ByteArrayOutputStream errBuf = new ByteArrayOutputStream();
            PrintStream errPs = new PrintStream(errBuf, true, StandardCharsets.UTF_8);
            ExitCode rc = compiler.exec(errPs, kargs.toArray(new String[0]));
            if (rc != ExitCode.OK) {
                String msg = errBuf.toString(StandardCharsets.UTF_8)
                    .replace("\r", "")
                    .replace("\n", "\\n");
                System.out.println("ERR\t" + msg);
                System.out.flush();
                continue;
            }
            try {
                D8.run(D8Command.builder()
                    .setMinApiLevel(minApi)
                    .setDisableDesugaring(true)
                    .addProgramFiles(Paths.get(jarOut))
                    .setOutput(Paths.get(dexDir), OutputMode.DexIndexed)
                    .build());
                System.out.println("OK");
            } catch (Throwable t) {
                String msg = t.toString().replace("\r", "").replace("\n", "\\n");
                System.out.println("ERR\t" + msg);
            }
            System.out.flush();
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
    sdk_jar: PathBuf,
    stdlib_jar: PathBuf,
    work: PathBuf,
}

impl KotlinDevCompiler {
    pub fn start(root: &Path, work: &Path, d8_jar: &Path) -> Result<Self, String> {
        let tools = find_kotlin_tools()?;
        let sdk_jar = ensure_exact_app_jar(root, work, &tools)?;
        let worker_dir = work.join("kotlin-dev-worker");
        fs::create_dir_all(&worker_dir).map_err(|e| format!("{}: {e}", worker_dir.display()))?;
        let java_src = worker_dir.join("ExactKotlinDevWorker.java");
        let class_file = worker_dir.join("ExactKotlinDevWorker.class");
        let changed = fs::read_to_string(&java_src).ok().as_deref() != Some(WORKER_JAVA);
        if changed || !class_file.is_file() {
            fs::write(&java_src, WORKER_JAVA)
                .map_err(|e| format!("{}: {e}", java_src.display()))?;
            let sep = if cfg!(windows) { ";" } else { ":" };
            let cp = format!("{}{sep}{}", tools.compiler_jar.display(), d8_jar.display());
            let mut javac = Command::new(&tools.javac);
            javac
                .args(["-cp", &cp, "-d"])
                .arg(&worker_dir)
                .arg(&java_src);
            run(javac, "compile Kotlin dev worker")?;
        }

        let sep = if cfg!(windows) { ";" } else { ":" };
        let cp = format!(
            "{}{sep}{}{sep}{}",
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
        Ok(Self {
            child,
            stdin,
            stdout,
            sdk_jar,
            stdlib_jar: tools.stdlib_jar,
            work: work.to_owned(),
        })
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
        let out_dir = self.work.join("kotlin-dev-edit");
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        fs::create_dir_all(dex_dir).map_err(|e| format!("{}: {e}", dex_dir.display()))?;
        let (entry_kt, _) = write_kotlin_entry(&out_dir, &text)?;
        let app_jar = out_dir.join("app.jar");
        let _ = fs::remove_file(dex_dir.join("classes.dex"));

        let sep = if cfg!(windows) { ";" } else { ":" };
        let cp = format!(
            "{}{sep}{}",
            self.sdk_jar.display(),
            self.stdlib_jar.display()
        );
        let line = format!(
            "{cp}\t{}\t{}\t{min_api}\t{}\t{}\n",
            app_jar.display(),
            dex_dir.display(),
            source.display(),
            entry_kt.display()
        );
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|e| format!("send app.kt to Kotlin dev worker: {e}"))?;
        let mut resp = String::new();
        let n = self
            .stdout
            .read_line(&mut resp)
            .map_err(|e| format!("read Kotlin dev worker reply: {e}"))?;
        if n == 0 {
            return Err("compile app.kt:\nKotlin dev worker exited unexpectedly".into());
        }
        let resp = resp.trim_end_matches(['\r', '\n']);
        if resp == "OK" {
            let dex = dex_dir.join("classes.dex");
            if !dex.is_file() {
                return Err("compile app.kt:\nD8 produced no classes.dex".into());
            }
            return Ok((dex, vec![source]));
        }
        let detail = resp
            .strip_prefix("ERR\t")
            .unwrap_or(resp)
            .replace("\\n", "\n");
        Err(format!("compile app.kt:\n{detail}"))
    }
}

impl Drop for KotlinDevCompiler {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
