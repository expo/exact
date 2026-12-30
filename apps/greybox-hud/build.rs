fn main() {
    println!("cargo:rerun-if-changed=hud.contract");
    let plan = contract::compile_native(include_str!("hud.contract")).unwrap();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("hud.plan"), plan.encode()).unwrap();
}
