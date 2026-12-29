//! Builds the Android DEX (against `android-37.0`), compiles the `aarch64-linux-android` JNI
//! shim and bench harness with the NDK, assembles the pushable `app_process` folder under
//! `target/android-kotlin-bench/`, verifies all binary headers/exports, and smoke-tests the exact
//! same Kotlin `main` + C harness on the host JVM (LLP 1279, step 1, item 9).
#![cfg(all(exact_kotlin_jvm, exact_kotlin_android))]

use exact_library_kotlin_fixture::{NOTES_JAR, SDK_JAR};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

fn find_latest_ndk(android_home: &Path) -> PathBuf {
    let ndk_root = android_home.join("ndk");
    let mut versions: Vec<PathBuf> = fs::read_dir(&ndk_root)
        .expect("read $ANDROID_HOME/ndk")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions
        .pop()
        .expect("at least one NDK under $ANDROID_HOME/ndk")
}

fn run_ok(cmd: &mut Command, what: &str) -> String {
    let out = cmd.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        out.status.success(),
        "{what} failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn assert_aarch64_shared_elf(path: &Path) {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert!(bytes.len() >= 64, "{} too short", path.display());
    assert_eq!(&bytes[0..4], b"\x7fELF", "{} is not ELF", path.display());
    assert_eq!(bytes[4], 2, "{} is not 64-bit ELF", path.display());
    assert_eq!(bytes[5], 1, "{} is not little-endian ELF", path.display());
    let e_type = u16::from_le_bytes([bytes[16], bytes[17]]);
    let e_machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    assert_eq!(e_type, 3, "{} is not ET_DYN shared object", path.display());
    assert_eq!(e_machine, 183, "{} is not EM_AARCH64", path.display());
}

#[test]
fn builds_android_dex_aarch64_shim_pushable_bundle_and_smoke_tests_on_host() {
    let java_home = PathBuf::from(env::var("EXACT_JAVA_HOME").unwrap());
    let kotlin_home = PathBuf::from(env::var("EXACT_KOTLIN_HOME").unwrap());
    let android_home = PathBuf::from(env::var("ANDROID_HOME").unwrap());

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let kotlin_root = manifest_dir.parent().unwrap();
    let abi_include = kotlin_root.parent().unwrap().join("abi/include");
    let shim_dir = kotlin_root.join("shim");
    let android_src_dir = kotlin_root.join("android");

    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("target"));
    let bundle_dir = target_dir.join("android-kotlin-bench");
    let notes_dex_dir = target_dir.join("android-kotlin-notes-dex");
    let host_smoke_dir = target_dir.join("android-kotlin-bench-host-smoke");
    fs::create_dir_all(&bundle_dir).unwrap();
    fs::create_dir_all(&notes_dex_dir).unwrap();
    fs::create_dir_all(&host_smoke_dir).unwrap();

    let kotlinc = kotlin_home.join("bin/kotlinc");
    let stdlib_jar = kotlin_home.join("lib/kotlin-stdlib.jar");
    let android_jar = android_home.join("platforms/android-37.0/android.jar");
    let d8 = android_home.join("build-tools/37.0.0/d8");
    let ndk = find_latest_ndk(&android_home);
    let llvm_bin = ndk.join("toolchains/llvm/prebuilt/darwin-x86_64/bin");
    let ndk_clang = llvm_bin.join("aarch64-linux-android35-clang");
    let ndk_strip = llvm_bin.join("llvm-strip");
    let ndk_nm = llvm_bin.join("llvm-nm");

    // 1. Compile AndroidBenchMain.kt to a JAR.
    let bench_main_jar = host_smoke_dir.join("bench-main.jar");
    let cp = format!("{SDK_JAR}:{NOTES_JAR}");
    run_ok(
        Command::new(&kotlinc)
            .env("JAVA_HOME", &java_home)
            .args(["-Werror", "-cp", &cp, "-d"])
            .arg(&bench_main_jar)
            .arg(android_src_dir.join("AndroidBenchMain.kt")),
        "compile AndroidBenchMain.kt",
    );

    // 2. Run d8 against android-37.0 for package + Notes fixture alone (size reading).
    let path_env = format!(
        "{}:{}",
        java_home.join("bin").display(),
        env::var("PATH").unwrap_or_default()
    );
    run_ok(
        Command::new(&d8)
            .env("JAVA_HOME", &java_home)
            .env("PATH", &path_env)
            .args(["--release", "--min-api", "26", "--lib"])
            .arg(&android_jar)
            .arg("--classpath")
            .arg(&stdlib_jar)
            .arg("--output")
            .arg(&notes_dex_dir)
            .arg(SDK_JAR)
            .arg(NOTES_JAR),
        "d8 notes-only DEX",
    );
    let notes_dex = notes_dex_dir.join("classes.dex");
    let notes_dex_bytes = fs::read(&notes_dex).expect("read notes-only classes.dex");
    assert_eq!(&notes_dex_bytes[0..4], b"dex\n", "invalid DEX magic");

    // 3. Run d8 against android-37.0 for the self-contained pushable `bench.jar` (includes stdlib).
    let bench_dex_jar = bundle_dir.join("bench.jar");
    run_ok(
        Command::new(&d8)
            .env("JAVA_HOME", &java_home)
            .env("PATH", &path_env)
            .args(["--release", "--min-api", "26", "--lib"])
            .arg(&android_jar)
            .arg("--output")
            .arg(&bench_dex_jar)
            .arg(SDK_JAR)
            .arg(NOTES_JAR)
            .arg(&bench_main_jar)
            .arg(&stdlib_jar),
        "d8 pushable bench.jar",
    );
    let jar_listing = run_ok(
        Command::new(java_home.join("bin/jar"))
            .args(["tf"])
            .arg(&bench_dex_jar),
        "list bench.jar",
    );
    assert!(
        jar_listing.lines().any(|l| l == "classes.dex"),
        "bench.jar must contain classes.dex, got:\n{jar_listing}"
    );

    // 4. Cross-compile JNI shim and bench harness for aarch64-linux-android.
    let shim_so = bundle_dir.join("libexact_kotlin_shim.so");
    run_ok(
        Command::new(&ndk_clang)
            .args([
                "-O2",
                "-fPIC",
                "-shared",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-ffunction-sections",
                "-fdata-sections",
                "-Wl,--gc-sections",
                "-I",
            ])
            .arg(&abi_include)
            .arg("-I")
            .arg(&shim_dir)
            .arg(shim_dir.join("exact_kotlin_jni.c"))
            .arg("-o")
            .arg(&shim_so),
        "compile aarch64 libexact_kotlin_shim.so",
    );
    let shim_unstripped_size = fs::metadata(&shim_so).unwrap().len();
    run_ok(
        Command::new(&ndk_strip)
            .arg("--strip-unneeded")
            .arg(&shim_so),
        "strip libexact_kotlin_shim.so",
    );
    let shim_stripped_size = fs::metadata(&shim_so).unwrap().len();
    assert_aarch64_shared_elf(&shim_so);

    let nm_out = run_ok(
        Command::new(&ndk_nm)
            .args(["-D", "--defined-only"])
            .arg(&shim_so),
        "inspect shim exports",
    );
    for sym in [
        "JNI_OnLoad",
        "exact_library_notes_kotlin",
        "kotlin_best_direct",
        "kotlin_best_reused",
        "kotlin_best_noop",
        "kotlin_best_in_jvm",
        "kotlin_shim_open_global_refs",
    ] {
        assert!(
            nm_out
                .lines()
                .any(|line| line.split_whitespace().last() == Some(sym)),
            "missing exported symbol {sym} in libexact_kotlin_shim.so"
        );
    }

    let bench_so = bundle_dir.join("libexact_kotlin_bench.so");
    run_ok(
        Command::new(&ndk_clang)
            .args([
                "-O2",
                "-fPIC",
                "-shared",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-ffunction-sections",
                "-fdata-sections",
                "-Wl,--gc-sections",
                "-I",
            ])
            .arg(&abi_include)
            .arg("-I")
            .arg(&shim_dir)
            .arg(android_src_dir.join("bench_android.c"))
            .arg("-lm")
            .arg("-o")
            .arg(&bench_so),
        "compile aarch64 libexact_kotlin_bench.so",
    );
    run_ok(
        Command::new(&ndk_strip)
            .arg("--strip-unneeded")
            .arg(&bench_so),
        "strip libexact_kotlin_bench.so",
    );
    assert_aarch64_shared_elf(&bench_so);

    // 5. Write `run.sh` in the pushable folder (sets read-only permissions for Android 14+/17).
    let run_sh = bundle_dir.join("run.sh");
    fs::write(
        &run_sh,
        "#!/system/bin/sh\n\
         set -eu\n\
         DIR=\"$(cd \"$(dirname \"$0\")\" && pwd)\"\n\
         chmod 444 \"$DIR/bench.jar\"\n\
         chmod 555 \"$DIR/libexact_kotlin_shim.so\" \"$DIR/libexact_kotlin_bench.so\"\n\
         exec app_process -Djava.class.path=\"$DIR/bench.jar\" \"$DIR\" exact.notes.bench.AndroidBenchMainKt \"$DIR\" \"$@\"\n",
    )
    .unwrap();
    let mut perms = fs::metadata(&run_sh).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&run_sh, perms).unwrap();

    // 6. Smoke-test the exact same Kotlin `main` + `bench_android.c` + `exact_kotlin_jni.c` on the
    //    host JVM to prove the bundle's code runs end to end before pushing to a phone.
    let jni_inc = java_home.join("include");
    let jni_md_inc = jni_inc.join(if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    });
    let jvm_lib_dir = java_home.join("lib/server");
    let host_ext = if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let host_shim = host_smoke_dir.join(format!("libexact_kotlin_shim.{host_ext}"));
    let host_bench = host_smoke_dir.join(format!("libexact_kotlin_bench.{host_ext}"));

    run_ok(
        Command::new("cc")
            .args([
                "-O2", "-fPIC", "-shared", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I",
            ])
            .arg(&abi_include)
            .arg("-I")
            .arg(&shim_dir)
            .arg("-I")
            .arg(&jni_inc)
            .arg("-I")
            .arg(&jni_md_inc)
            .arg(shim_dir.join("exact_kotlin_jni.c"))
            .arg("-L")
            .arg(&jvm_lib_dir)
            .arg("-ljvm")
            .arg(format!("-Wl,-rpath,{}", jvm_lib_dir.display()))
            .arg("-o")
            .arg(&host_shim),
        "compile host libexact_kotlin_shim",
    );
    run_ok(
        Command::new("cc")
            .args([
                "-O2", "-fPIC", "-shared", "-std=c11", "-Wall", "-Wextra", "-Werror", "-I",
            ])
            .arg(&abi_include)
            .arg("-I")
            .arg(&shim_dir)
            .arg("-I")
            .arg(&jni_inc)
            .arg("-I")
            .arg(&jni_md_inc)
            .arg(android_src_dir.join("bench_android.c"))
            .arg("-o")
            .arg(&host_bench),
        "compile host libexact_kotlin_bench",
    );

    let smoke_cp = format!(
        "{SDK_JAR}:{NOTES_JAR}:{}:{}",
        bench_main_jar.display(),
        stdlib_jar.display()
    );
    let smoke_out = run_ok(
        Command::new(java_home.join("bin/java"))
            .args(["-cp", &smoke_cp, "exact.notes.bench.AndroidBenchMainKt"])
            .arg(&host_smoke_dir)
            .arg("--smoke"),
        "smoke-test AndroidBenchMainKt on host JVM",
    );
    assert!(
        smoke_out.contains("Kotlin open global refs after close: 0"),
        "unexpected smoke output:\n{smoke_out}"
    );
    eprintln!(
        "Android artifacts: notes.dex={} B, bench.jar={} B, shim.so={} B (unstripped {} B), bench.so={} B\nHost smoke output:\n{smoke_out}",
        notes_dex_bytes.len(),
        fs::metadata(&bench_dex_jar).unwrap().len(),
        shim_stripped_size,
        shim_unstripped_size,
        fs::metadata(&bench_so).unwrap().len(),
    );
}
