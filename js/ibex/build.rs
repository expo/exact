#[path = "../../plan/build/product.rs"]
mod product;

use std::{env, process::Command};

fn main() {
    let selection = product::selected("../../plan");
    println!("cargo:rustc-check-cfg=cfg(apple_locale)");
    if !selection.locale || env::var("CARGO_CFG_TARGET_VENDOR").unwrap() != "apple" {
        return;
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => return,
    };
    let (sdk, platform) = match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "macos" => ("macosx", "macosx13.0"),
        "ios" if env::var("TARGET").unwrap().ends_with("-sim") || arch == "x86_64" => {
            ("iphonesimulator", "ios16.0-simulator")
        }
        "ios" => ("iphoneos", "ios16.0"),
        _ => return,
    };
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-changed=Locale.swift");
    let status = Command::new("xcrun")
        .args([
            "--sdk",
            sdk,
            "swiftc",
            "-target",
            &format!("{arch}-apple-{platform}"),
            "-parse-as-library",
            "-Osize",
            "-emit-library",
            "-static",
            "Locale.swift",
            "-o",
            &format!("{out}/libexact_locale.a"),
        ])
        .status()
        .expect("compile the Foundation locale binding");
    assert!(status.success());
    println!("cargo:rustc-link-search=native={out}");
    if sdk == "macosx" {
        println!("cargo:rustc-link-search=native=/usr/lib/swift");
    }
    println!("cargo:rustc-link-lib=static=exact_locale");
    println!("cargo:rustc-cfg=apple_locale");
}
