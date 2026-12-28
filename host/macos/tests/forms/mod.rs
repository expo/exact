use exact_apple_tool::{build::native_views::local, run, run_swift_in, strings};
use std::path::Path;

pub fn probe(app: &Path, providers: &[&str], files: &[&str]) -> exact_apple_tool::Result<()> {
    let plan = exact_macos::build::compile_app_plan(app)?.0;
    exact_macos::admit_plan(&plan, app, false).unwrap();
    let dir = tempfile::tempdir()?;
    let out = dir.path();
    let sdk = run("xcrun", &strings(&["--sdk", "macosx", "--show-sdk-path"]))?;
    let build = local::Build {
        out,
        cache: out,
        resources: out,
        sdk: &sdk,
        sdk_name: "macosx",
        triple: "arm64-apple-macos14.0",
        has_exact_modules: false,
    };
    local::macos(&plan, app)?.attach(&build, &mut vec![])?;
    let mut args = strings(&[
        "--sdk",
        "macosx",
        "swiftc",
        "-swift-version",
        "6",
        "-target",
        build.triple,
        "-I",
        ".",
        "-L",
        ".",
        "-lExactModules",
        "-lExactAppModules",
        "-o",
        "probe",
    ]);
    for name in providers {
        args.push(format!("Local{name}Bindings.swift"));
    }
    args.extend(
        files
            .iter()
            .map(|file| app.join(file).display().to_string()),
    );
    run_swift_in(out, &args, out)?;
    run(out.join("probe").to_str().unwrap(), &[])?;
    Ok(())
}
