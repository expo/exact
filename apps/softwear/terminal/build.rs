//! Compiles `terminal.contract` and `terminal.ts`, and lists the photos to put in the program.

use ibex_standalone::bundler::{compile_entry, BundlerMode};
use std::path::Path;

fn main() {
    let app = Path::new("..").canonicalize().unwrap();
    let out = std::env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    for file in [
        "terminal.contract",
        "catalog.contract",
        "catalog.json",
        "app.forma",
        "app.json",
        "terminal.ts",
        "jpeg.ts",
        "assets/p",
    ] {
        println!("cargo:rerun-if-changed={}", app.join(file).display());
    }

    let plan = contract::compile_path_terminal(&app.join("terminal.contract"))
        .unwrap_or_else(|errors| panic!("terminal.contract: {errors:#?}"));
    std::fs::write(out.join("terminal.plan"), plan.encode()).unwrap();

    let code = compile_entry(&app.join("terminal.ts"), true, BundlerMode::Native, true)
        .unwrap_or_else(|error| panic!("terminal.ts: {error}"));
    std::fs::write(out.join("terminal.ibc"), code.ibc_bytes).unwrap();

    let photos: Vec<_> = std::fs::read_dir(app.join("assets/p"))
        .unwrap()
        .map(|entry| {
            let file = entry.unwrap();
            format!(
                "({:?}, include_bytes!({:?}))",
                file.file_name(),
                file.path()
            )
        })
        .collect();
    std::fs::write(out.join("photos.rs"), format!("&[{}]", photos.join(","))).unwrap();
}
