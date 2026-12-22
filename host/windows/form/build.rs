#[path = "../build_input.rs"]
mod build_input;
#[path = "../manifest.rs"]
mod manifest;

fn main() {
    manifest::main();
    println!("cargo:rerun-if-changed=app.contract");
    let plan = build_input::require(
        "host/windows/form/app.contract",
        contract::compile(include_str!("app.contract")),
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("profile.plan"), plan.encode()).expect("write Profile");
    #[cfg(feature = "note-search")]
    {
        let path = "../../../apps/notes/document/search.contract";
        println!("cargo:rerun-if-changed={path}");
        let search = build_input::require(path, std::fs::read_to_string(path));
        let plan = build_input::require(path, contract::compile(&search));
        std::fs::write(out.join("search.plan"), plan.encode()).expect("write Notes search");
    }
}
