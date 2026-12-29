fn main() {
    println!("cargo::rerun-if-changed=src/notes.c");
    println!("cargo::rerun-if-changed=../abi/include/exact_library.h");
    if std::env::var("TARGET").as_deref() == Ok("wasm32-unknown-unknown") {
        return;
    }
    cc::Build::new()
        .file("src/notes.c")
        .include("../abi/include")
        .std("c11")
        .warnings_into_errors(true)
        .opt_level(2)
        .compile("notes");
}
