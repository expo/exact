//! Compiles the renderer's shader for Direct3D 11, with the compiler of the Windows that builds it.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let out = Path::new(&env::var_os("OUT_DIR").unwrap()).join("page.dxbc");
    fs::write(out, shader()).unwrap();
}

#[cfg(target_os = "windows")]
fn shader() -> Vec<u8> {
    use exact_uniform::{PAGE_WGSL, vertex_layout};
    let layout = [vertex_layout()];
    let compile = exact_gpu_d3d11::compile;
    let shader = exact_gpu_bake::bake_dxbc(PAGE_WGSL, &[&layout], compile).unwrap();
    exact_gpu_manifest::encode_dxil_manifest(&[shader]).unwrap()
}

/// Only Windows compiles it. A build elsewhere checks the types.
#[cfg(not(target_os = "windows"))]
fn shader() -> Vec<u8> {
    vec![]
}
