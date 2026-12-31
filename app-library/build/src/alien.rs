//! Alien v0.1.1 compiler discovery, exact version pinning, checking, and cross-compilation for
//! `app.aln` across hostless tests, macOS, iOS, Android (arm64 / x86-64), Linux, and plain
//! WebAssembly (`wasm32-unknown-unknown`) (LLP 1279 D2, D5, D6).

use crate::{
    apple_target, apple_triple, c::find_unix_cc, code_config, codegen::ContractPlans,
    codegen_alien, direct, direct_alien, env_value, run, write_changed, write_depfile, Built,
    CrateType, Language, Package,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Exact Alien compiler version accepted by this Exact release (LLP 1279 D6).
pub const REQUIRED_ALIEN_VERSION: &str = "0.1.1";

/// Finds the installed Alien compiler and verifies it is exactly [`REQUIRED_ALIEN_VERSION`].
/// Never downloads a compiler automatically.
pub fn find_alien(env: &[(&str, &str)]) -> Result<PathBuf, String> {
    let env_override = env_value(env, "EXACT_ALIEN")
        .map(str::to_owned)
        .or_else(|| std::env::var("EXACT_ALIEN").ok());
    let mut candidates = Vec::new();
    if let Some(p) = env_override.filter(|s| !s.is_empty()) {
        candidates.push(PathBuf::from(p));
    } else {
        candidates.push(PathBuf::from("alien"));
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            candidates.push(h.join("projects/app-code-tools/alien/alien/bin/alien"));
            candidates.push(h.join("projects/app-code-tools/alien/bin/alien"));
            candidates.push(h.join(".alien/bin/alien"));
            candidates.push(h.join(".local/bin/alien"));
        }
    }

    let mut found_wrong: Option<(String, PathBuf)> = None;
    for cand in candidates {
        if cand.components().count() > 1 && !cand.is_file() {
            continue;
        }
        let out = {
            let mut attempt = Command::new(&cand).arg("--version").output();
            if let Err(ref e) = attempt {
                if e.kind() == std::io::ErrorKind::ExecutableFileBusy {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    attempt = Command::new(&cand).arg("--version").output();
                }
            }
            let Ok(out) = attempt else {
                continue;
            };
            out
        };
        if !out.status.success() {
            continue;
        }
        let line = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let ver = parse_alien_version(&line);
        if ver == REQUIRED_ALIEN_VERSION {
            return Ok(cand);
        }
        if found_wrong.is_none() {
            found_wrong = Some((ver.to_owned(), cand));
        }
    }

    if let Some((found, path)) = found_wrong {
        return Err(format!(
            "Exact requires Alien {REQUIRED_ALIEN_VERSION} to compile app.aln, found Alien {found} at {}; install Alien {REQUIRED_ALIEN_VERSION} or set EXACT_ALIEN.",
            path.display()
        ));
    }
    Err(format!(
        "Compiling app.aln requires Alien {REQUIRED_ALIEN_VERSION}; install Alien {REQUIRED_ALIEN_VERSION} and place `alien` on PATH or set EXACT_ALIEN."
    ))
}

fn parse_alien_version(stdout: &str) -> &str {
    let first = stdout.lines().next().unwrap_or("").trim();
    let rest = first
        .strip_prefix("alien ")
        .unwrap_or(first)
        .split_whitespace()
        .next()
        .unwrap_or(first);
    rest.strip_prefix('v').unwrap_or(rest)
}

/// Finds Alien's installed stdlib `lib/` directory beside the compiler binary, if present.
fn alien_stdlib_dir(alien_bin: &Path) -> Option<PathBuf> {
    let canon = alien_bin
        .canonicalize()
        .unwrap_or_else(|_| alien_bin.to_path_buf());
    let bin_dir = canon.parent()?;
    let root = bin_dir.parent()?;
    let lib = root.join("lib");
    lib.is_dir().then_some(lib)
}

/// Maps an Exact target triple to Alien v0.1.1's `--target` triple.
pub(crate) fn alien_target(target: &str) -> Result<&'static str, String> {
    match target {
        "aarch64-apple-darwin" => Ok("aarch64-apple-darwin"),
        "aarch64-apple-ios" => Ok("aarch64-apple-ios"),
        "aarch64-apple-ios-sim" => Ok("aarch64-apple-ios-sim"),
        "aarch64-linux-android" => Ok("aarch64-linux-android"),
        "x86_64-linux-android" => Ok("x86-64-linux-android"),
        "x86_64-unknown-linux-gnu" | "x86_64-unknown-linux-musl" => Ok("x86-64-linux"),
        "aarch64-unknown-linux-gnu" | "aarch64-unknown-linux-musl" => Ok("aarch64-linux"),
        t if t.starts_with("wasm32") => Ok("wasm32-unknown-unknown"),
        t if t.contains("watchos") => Err(
            "Alien 0.1.1 has no watchOS target; remove app.aln or use app.rs, app.c, app.cpp, app.zig, app.lsr, app.blood, or app.swift on watchOS."
                .into(),
        ),
        t if t.contains("armv7") && t.contains("android") => Err(
            "Alien 0.1.1 does not support 32-bit ARM Android (armv7-linux-androideabi); build for arm64-v8a or x86_64."
                .into(),
        ),
        t if t.contains("windows") => Err(
            "Alien 0.1.1 publishes no Windows host compiler binary (its unreleased cross-built alien.exe rejects --lib); remove app.aln on Windows or use another language."
                .into(),
        ),
        other => Err(format!(
            "Alien {REQUIRED_ALIEN_VERSION} app code does not support target `{other}`."
        )),
    }
}

/// Validates that a standalone Alien Wasm32 module imports ONLY `("env", "read")` and/or
/// `("env", "wake")`, and rewrites the import module name in section 2 from `"env"` to `"exact"`
/// so Exact's `check_plain_wasm` and `carrier.mjs` accept the module unchanged (LLP 1279 D2).
pub fn rewrite_wasm_exact_imports(wasm: &[u8]) -> Result<Vec<u8>, String> {
    if wasm.len() < 8 || &wasm[..8] != b"\0asm\x01\0\0\0" {
        return Err("Alien Wasm32 output is not a valid WebAssembly binary.".into());
    }
    let mut out = Vec::with_capacity(wasm.len() + 16);
    out.extend_from_slice(&wasm[..8]);
    let mut pos = 8usize;
    let mut saw_import_section = false;

    while pos < wasm.len() {
        let sid = wasm[pos];
        pos += 1;
        let (slen, next_pos) = read_uleb(wasm, pos)?;
        let end = next_pos
            .checked_add(slen as usize)
            .filter(|&e| e <= wasm.len())
            .ok_or_else(|| format!("truncated Wasm section {sid}"))?;
        let payload = &wasm[next_pos..end];
        if sid == 2 {
            saw_import_section = true;
            let rewritten = rewrite_import_section(payload)?;
            out.push(2);
            write_uleb(&mut out, rewritten.len() as u32);
            out.extend_from_slice(&rewritten);
        } else {
            out.push(sid);
            write_uleb(&mut out, slen);
            out.extend_from_slice(payload);
        }
        pos = end;
    }
    let _ = saw_import_section;
    Ok(out)
}

fn rewrite_import_section(payload: &[u8]) -> Result<Vec<u8>, String> {
    let (count, mut pos) = read_uleb(payload, 0)?;
    let mut out = Vec::with_capacity(payload.len() + (count as usize) * 2);
    write_uleb(&mut out, count);

    for _ in 0..count {
        let (mod_len, p1) = read_uleb(payload, pos)?;
        let mod_end = p1
            .checked_add(mod_len as usize)
            .filter(|&e| e <= payload.len())
            .ok_or("truncated Wasm import module name")?;
        let mod_name = std::str::from_utf8(&payload[p1..mod_end])
            .map_err(|_| "invalid UTF-8 in Wasm import module name")?;

        let (name_len, p2) = read_uleb(payload, mod_end)?;
        let name_end = p2
            .checked_add(name_len as usize)
            .filter(|&e| e <= payload.len())
            .ok_or("truncated Wasm import field name")?;
        let field_name = std::str::from_utf8(&payload[p2..name_end])
            .map_err(|_| "invalid UTF-8 in Wasm import field name")?;

        if name_end >= payload.len() {
            return Err("truncated Wasm import descriptor".into());
        }
        let desc_start = name_end;
        let kind = payload[desc_start];
        let desc_end = skip_import_desc(payload, desc_start + 1, kind)?;

        let allowed = (mod_name == "env" || mod_name == "exact")
            && (field_name == "read" || field_name == "wake")
            && kind == 0;
        if !allowed {
            return Err(format!(
                "app.aln on the web cannot import `{mod_name}.{field_name}`; only Exact host functions `exact.read` and `exact.wake` are permitted."
            ));
        }

        write_uleb(&mut out, 5);
        out.extend_from_slice(b"exact");
        write_uleb(&mut out, field_name.len() as u32);
        out.extend_from_slice(field_name.as_bytes());
        out.extend_from_slice(&payload[desc_start..desc_end]);
        pos = desc_end;
    }

    if pos != payload.len() {
        return Err("trailing bytes in Wasm import section".into());
    }
    Ok(out)
}

fn skip_import_desc(b: &[u8], pos: usize, kind: u8) -> Result<usize, String> {
    match kind {
        0 => {
            let (_, p) = read_uleb(b, pos)?;
            Ok(p)
        }
        1 => {
            if pos >= b.len() {
                return Err("truncated Wasm table import".into());
            }
            skip_limits(b, pos + 1)
        }
        2 => skip_limits(b, pos),
        3 => {
            if pos + 2 > b.len() {
                return Err("truncated Wasm global import".into());
            }
            Ok(pos + 2)
        }
        other => Err(format!("unsupported Wasm import kind {other}")),
    }
}

fn skip_limits(b: &[u8], pos: usize) -> Result<usize, String> {
    if pos >= b.len() {
        return Err("truncated Wasm limits".into());
    }
    let flags = b[pos];
    let (_, p1) = read_uleb(b, pos + 1)?;
    if flags & 1 != 0 {
        let (_, p2) = read_uleb(b, p1)?;
        Ok(p2)
    } else {
        Ok(p1)
    }
}

fn read_uleb(b: &[u8], mut pos: usize) -> Result<(u32, usize), String> {
    let mut val = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *b.get(pos).ok_or("unexpected EOF in Wasm LEB128")?;
        pos += 1;
        val |= u32::from(byte & 0x7f)
            .checked_shl(shift)
            .ok_or("Wasm LEB128 overflow")?;
        if byte & 0x80 == 0 {
            return Ok((val, pos));
        }
        shift += 7;
        if shift >= 35 {
            return Err("Wasm LEB128 too long".into());
        }
    }
}

fn write_uleb(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

/// Renders combined generated Alien sources for caching digests on web and hostless tests.
pub fn alien_types_source(app: &Path, plans: &ContractPlans) -> Result<String, String> {
    let g = render_alien_all(app, plans)?;
    Ok(format!(
        "{}\n;; --- ENTRY NATIVE ---\n{}\n;; --- ENTRY WASM ---\n{}\n/* --- BRIDGE --- */\n{}",
        g.types_aln, g.entry_native_aln, g.entry_wasm_aln, g.bridge_c
    ))
}

fn render_alien_all(
    app: &Path,
    plans: &ContractPlans,
) -> Result<codegen_alien::GeneratedAlien, String> {
    let aln_path = app.join(Language::Alien.file_name());
    let text = fs::read_to_string(&aln_path).map_err(|e| format!("{}: {e}", aln_path.display()))?;
    let decl = direct_alien::parse_alien_export_header(&text)?;
    let hooks = direct_alien::scan_alien_hooks(&text);
    let direct_surface = direct::inspect_lang(app, Language::Alien)?;
    codegen_alien::generate_alien_files(plans, &decl, &direct_surface, &hooks)
}

fn wrap_user_app_module(raw_app_aln: &str, exports: &[String]) -> String {
    let body = raw_app_aln.strip_prefix('\u{feff}').unwrap_or(raw_app_aln);
    format!(
        "(module exact_user_app\n  (export {})\n{body}\n)\n",
        exports.join(" ")
    )
}

struct PreparedAlien {
    entry_aln: PathBuf,
    bridge_c: PathBuf,
    c_sources: Vec<PathBuf>,
    c_includes: Vec<PathBuf>,
    alien_flags: Vec<String>,
    lib_dirs: Vec<PathBuf>,
    archives: Vec<PathBuf>,
    link_flags: Vec<String>,
    watched: Vec<PathBuf>,
}

impl Package<'_> {
    fn prepare_alien_stage(
        &self,
        stage_dir: &Path,
        cfg: &code_config::CodeConfig,
        is_wasm: bool,
    ) -> Result<PreparedAlien, String> {
        let plans = self.plans.ok_or_else(|| {
            "app.aln requires compiled Contract plans for exact_types.aln.".to_owned()
        })?;
        fs::create_dir_all(stage_dir).map_err(|e| format!("{}: {e}", stage_dir.display()))?;

        let gen = render_alien_all(self.app, plans)?;
        let sdk_dir = self.root.join("app-library/alien");
        let plat_src = if is_wasm {
            sdk_dir.join("exact_plat_wasm.aln")
        } else {
            sdk_dir.join("exact_plat_native.aln")
        };
        let plat_text =
            fs::read_to_string(&plat_src).map_err(|e| format!("{}: {e}", plat_src.display()))?;
        write_changed(&stage_dir.join("exact_plat.aln"), &plat_text)?;

        for name in [
            "exact_abi.aln",
            "exact_pv.aln",
            "exact_slab.aln",
            "exact_json.aln",
            "exact_app.aln",
            "exact_rt.aln",
            "exact_net.aln",
            "exact_svc.aln",
            "exact_step.aln",
            "exact_turn.aln",
        ] {
            let p = sdk_dir.join(name);
            let txt = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            write_changed(&stage_dir.join(name), &txt)?;
        }

        write_changed(&stage_dir.join("exact_types.aln"), &gen.types_aln)?;
        let entry_aln = stage_dir.join("exact_entry.aln");
        write_changed(
            &entry_aln,
            if is_wasm {
                &gen.entry_wasm_aln
            } else {
                &gen.entry_native_aln
            },
        )?;
        let bridge_c = stage_dir.join("exact_alien_bridge.c");
        write_changed(&bridge_c, &gen.bridge_c)?;

        let mut watched = Vec::new();
        let app_aln = self.app.join("app.aln");
        let app_text =
            fs::read_to_string(&app_aln).map_err(|e| format!("{}: {e}", app_aln.display()))?;
        let wrapped = wrap_user_app_module(&app_text, &gen.user_exports);
        write_changed(&stage_dir.join("exact_user_app.aln"), &wrapped)?;
        watched.push(app_aln.canonicalize().unwrap_or(app_aln));

        // Copy sibling `.aln` files from the app folder so `(import helper)` works directly.
        if let Ok(entries) = fs::read_dir(self.app) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("aln") {
                    if let Some(name) = p.file_name() {
                        if name != "app.aln" {
                            let body = fs::read_to_string(&p)
                                .map_err(|e| format!("{}: {e}", p.display()))?;
                            write_changed(&stage_dir.join(name), &body)?;
                            watched.push(p.canonicalize().unwrap_or(p));
                        }
                    }
                }
            }
        }

        let mut c_sources = Vec::new();
        let mut lib_dirs = vec![stage_dir.to_path_buf()];
        for src in &cfg.sources {
            let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("");
            if ext == "aln" {
                let body =
                    fs::read_to_string(src).map_err(|e| format!("{}: {e}", src.display()))?;
                let name = src
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("extra.aln");
                write_changed(&stage_dir.join(name), &body)?;
            } else if ext == "c" {
                if is_wasm {
                    return Err(format!(
                        "app.json: C source `{}` in `code.alien.sources` is not supported on the web.",
                        src.display()
                    ));
                }
                c_sources.push(src.clone());
            }
            watched.push(src.canonicalize().unwrap_or_else(|_| src.clone()));
        }

        let is_apple = self.target.contains("-apple-");
        let mut archives = Vec::new();
        let mut link_flags = Vec::new();
        for dep in &cfg.libraries {
            match dep {
                code_config::LibraryDep::Named { path, .. } => {
                    let dir = if path.is_dir() {
                        path.clone()
                    } else {
                        path.parent().unwrap_or(path).to_path_buf()
                    };
                    if !lib_dirs.contains(&dir) {
                        lib_dirs.push(dir);
                    }
                }
                code_config::LibraryDep::Archive(p) => {
                    if is_wasm {
                        return Err(format!(
                            "app.json: archive `{}` in `code.alien.libraries` is not supported on the web.",
                            p.display()
                        ));
                    }
                    archives.push(p.clone());
                }
                code_config::LibraryDep::Framework(fw) => {
                    if !is_apple {
                        return Err(format!(
                            "app.json: framework `{fw}.framework` in `code.alien.libraries` is only supported on Apple targets."
                        ));
                    }
                    link_flags.push("-framework".into());
                    link_flags.push(fw.clone());
                }
                code_config::LibraryDep::System(sys) => {
                    if is_wasm {
                        return Err(format!(
                            "app.json: system library `{sys}` in `code.alien.libraries` is not supported on the web."
                        ));
                    }
                    link_flags.push(format!("-l{sys}"));
                }
            }
        }

        Ok(PreparedAlien {
            entry_aln,
            bridge_c,
            c_sources,
            c_includes: cfg.includes.clone(),
            alien_flags: cfg.flags.clone(),
            lib_dirs,
            archives,
            link_flags,
            watched,
        })
    }

    pub(crate) fn check_alien(&self, _source: &Path) -> Result<(), String> {
        let alien = find_alien(self.env)?;
        let atarget = alien_target(self.target)?;
        let is_wasm = self.target.starts_with("wasm32");
        let check_dir = self.work.join("alien").join(self.target).join("check");
        let stage_dir = check_dir.join("stage");
        let cfg = code_config::load(self.app, "alien", self.target)?;
        let prep = self.prepare_alien_stage(&stage_dir, &cfg, is_wasm)?;
        let out_obj = check_dir.join(if is_wasm { "check.wasm" } else { "check.o" });
        self.run_alien_compile(&alien, atarget, is_wasm, false, &prep, &out_obj)?;
        if is_wasm {
            let raw = fs::read(&out_obj).map_err(|e| format!("read {}: {e}", out_obj.display()))?;
            let _ = rewrite_wasm_exact_imports(&raw)?;
        }
        Ok(())
    }

    pub(crate) fn build_alien(&self, _source: &Path, release: bool) -> Result<Built, String> {
        let alien = find_alien(self.env)?;
        let atarget = alien_target(self.target)?;
        let is_wasm = self.target.starts_with("wasm32");
        let profile = if release { "release" } else { "debug" };
        let out_dir = self.work.join("alien").join(self.target).join(profile);
        let stage_dir = out_dir.join("stage");
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

        let cfg = code_config::load(self.app, "alien", self.target)?;
        let prep = self.prepare_alien_stage(&stage_dir, &cfg, is_wasm)?;
        let library = out_dir.join(self.crate_type.artifact(self.target));

        if is_wasm {
            let raw_wasm = out_dir.join("raw.wasm");
            self.run_alien_compile(&alien, atarget, true, release, &prep, &raw_wasm)?;
            let raw_bytes =
                fs::read(&raw_wasm).map_err(|e| format!("read {}: {e}", raw_wasm.display()))?;
            let patched = rewrite_wasm_exact_imports(&raw_bytes)?;
            fs::write(&library, &patched)
                .map_err(|e| format!("write {}: {e}", library.display()))?;
        } else {
            let alien_obj = out_dir.join("alien_app.o");
            self.run_alien_compile(&alien, atarget, false, release, &prep, &alien_obj)?;

            // Compile exact_alien_bridge.c + any user C sources from code.alien.sources.
            let bridge_obj = out_dir.join("exact_alien_bridge.o");
            self.compile_alien_c_unit(&prep.bridge_c, &bridge_obj, release, &prep)?;
            let mut objects = vec![alien_obj, bridge_obj];
            for (idx, csrc) in prep.c_sources.iter().enumerate() {
                let obj = out_dir.join(format!("user_{idx}.o"));
                self.compile_alien_c_unit(csrc, &obj, release, &prep)?;
                objects.push(obj);
            }

            match self.crate_type {
                CrateType::StaticLib => {
                    self.archive_alien_staticlib(&objects, &prep.archives, &library)?;
                }
                CrateType::Cdylib => {
                    self.link_alien_cdylib(
                        &objects,
                        &prep.archives,
                        &prep.link_flags,
                        &library,
                        release,
                    )?;
                }
            }
        }

        let mut watched = BTreeSet::new();
        for p in prep.watched {
            watched.insert(p);
        }
        for w in &cfg.watch {
            watched.insert(w.clone());
        }
        if let Some(plans) = self.plans {
            for cf in &plans.contract_files {
                watched.insert(cf.clone());
            }
        }
        let files: Vec<PathBuf> = watched.into_iter().collect();
        write_depfile(&library, files.iter().map(PathBuf::as_path))?;
        Ok(Built {
            library,
            files,
            link_flags: prep.link_flags,
        })
    }

    fn run_alien_compile(
        &self,
        alien: &Path,
        atarget: &str,
        is_wasm: bool,
        release: bool,
        prep: &PreparedAlien,
        out_obj: &Path,
    ) -> Result<(), String> {
        let mut cmd = Command::new(alien);
        cmd.args(["--target", atarget, "--lib"]);
        if release {
            cmd.arg("-O2");
        } else {
            cmd.arg("-O1");
        }
        if is_wasm {
            cmd.args([
                "--wasm-no-eh",
                "--wasm-no-simd",
                "--wasm-no-tail-call",
                "--wasm-compact",
                "--wasm-strip",
            ]);
        } else {
            cmd.args([
                "--hidden",
                "--lib-prefix",
                "exact_alien_",
                "--function-sections",
            ]);
            if atarget == "aarch64-apple-darwin" {
                let min = env_value(self.env, "MACOSX_DEPLOYMENT_TARGET").unwrap_or("14.0");
                cmd.args(["--minos", min]);
            } else if atarget == "aarch64-apple-ios" || atarget == "aarch64-apple-ios-sim" {
                let min = env_value(self.env, "IPHONEOS_DEPLOYMENT_TARGET").unwrap_or("16.0");
                cmd.args(["--minos", min]);
            }
        }
        if let Some(stdlib) = alien_stdlib_dir(alien) {
            cmd.arg("--lib-dir").arg(stdlib);
        }
        for dir in &prep.lib_dirs {
            cmd.arg("--lib-dir").arg(dir);
        }
        for fl in &prep.alien_flags {
            cmd.arg(fl);
        }
        cmd.arg("--out-obj")
            .arg(out_obj)
            .arg("--file")
            .arg(&prep.entry_aln);
        run(cmd, "compile app.aln")
    }

    fn native_cc_and_ar(&self) -> Result<(Command, Command), String> {
        if self.target.contains("-apple-") {
            let apple = apple_target(self.target)?;
            let min = env_value(self.env, apple.min_env).unwrap_or(apple.default_min);
            let triple = apple_triple(self.target, apple.clang_system, min, apple.simulator);
            let mut cc = Command::new("xcrun");
            cc.args(["--sdk", apple.sdk, "clang", "-target", &triple, "-std=c11"]);
            let mut ar = Command::new("xcrun");
            ar.arg("ar");
            return Ok((cc, ar));
        }
        let lower = self.target.replace('-', "_");
        let mut cc = Command::new(find_unix_cc(self.target, self.env));
        cc.args([
            "-std=c11",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
        ]);
        let ar = Command::new(env_value(self.env, &format!("AR_{lower}")).unwrap_or("ar"));
        Ok((cc, ar))
    }

    fn compile_alien_c_unit(
        &self,
        src: &Path,
        out_obj: &Path,
        release: bool,
        prep: &PreparedAlien,
    ) -> Result<(), String> {
        let (mut cc, _) = self.native_cc_and_ar()?;
        cc.arg("-c")
            .arg(if release { "-O2" } else { "-O0" })
            .args(["-Wno-unused-function", "-Wno-unused-parameter"])
            .arg("-I")
            .arg(self.root.join("app-library/abi/include"))
            .arg("-I")
            .arg(self.root.join("app-library/alien"));
        for inc in &prep.c_includes {
            cc.arg("-I").arg(inc);
        }
        cc.arg(src).arg("-o").arg(out_obj);
        run(cc, "compile app.aln bridge")
    }

    fn archive_alien_staticlib(
        &self,
        objects: &[PathBuf],
        extra_archives: &[PathBuf],
        out_lib: &Path,
    ) -> Result<(), String> {
        let _ = fs::remove_file(out_lib);
        let (_, mut ar) = self.native_cc_and_ar()?;
        ar.arg("rcs").arg(out_lib);
        for obj in objects {
            ar.arg(obj);
        }
        if !extra_archives.is_empty() {
            // Unpack extra static archives into a temp dir so all symbols merge cleanly.
            let unpack = out_lib
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("extra_objs");
            let _ = fs::remove_dir_all(&unpack);
            fs::create_dir_all(&unpack).map_err(|e| format!("{}: {e}", unpack.display()))?;
            for (idx, arc) in extra_archives.iter().enumerate() {
                let sub = unpack.join(format!("a{idx}"));
                fs::create_dir_all(&sub).map_err(|e| format!("{}: {e}", sub.display()))?;
                let (_, mut xar) = self.native_cc_and_ar()?;
                xar.current_dir(&sub).arg("x").arg(arc);
                run(xar, "unpack extra archive")?;
                if let Ok(entries) = fs::read_dir(&sub) {
                    for e in entries.flatten() {
                        let p = e.path();
                        if p.extension().and_then(|s| s.to_str()) == Some("o") {
                            ar.arg(p);
                        }
                    }
                }
            }
        }
        run(ar, "archive app.aln")
    }

    fn link_alien_cdylib(
        &self,
        objects: &[PathBuf],
        archives: &[PathBuf],
        link_flags: &[String],
        out_lib: &Path,
        release: bool,
    ) -> Result<(), String> {
        let (mut cc, _) = self.native_cc_and_ar()?;
        cc.args(["-shared", if release { "-O2" } else { "-O0" }]);
        for obj in objects {
            cc.arg(obj);
        }
        for arc in archives {
            cc.arg(arc);
        }
        if self.target.contains("apple") {
            cc.args([
                "-Wl,-dead_strip",
                "-Wl,-exported_symbol,_exact_library_alien",
            ]);
        } else {
            let map = out_lib
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("alien_exports.map");
            write_changed(&map, "{\n  global: exact_library_alien;\n  local: *;\n};\n")?;
            cc.args([
                "-Wl,--gc-sections",
                &format!("-Wl,--version-script={}", map.display()),
                "-Wl,--exclude-libs,ALL",
                "-lm",
                "-ldl",
                "-lpthread",
            ]);
        }
        cc.args(link_flags).arg("-o").arg(out_lib);
        run(cc, "link app.aln")
    }
}
