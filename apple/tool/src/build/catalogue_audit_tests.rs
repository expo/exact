use super::*;

#[test]
fn catalogue_audits_unit_records_in_both_cargo_layouts() {
    let build = fixture_directory("catalogue-layout");
    let _cleanup = prebuilt::Building(build.clone());
    let archive = build.join("libfixture.a");
    let output = serde_json::json!({
        "reason": "compiler-artifact", "package_id": "fixture",
        "manifest_path": build.join("Cargo.toml"),
        "target": {"src_path": build.join("lib.rs")},
        "filenames": [archive]
    })
    .to_string();
    let audit = || check_compiler_inputs(&output, &build, &build, |_| true);
    fs::create_dir_all(&build).unwrap();
    let rule = "libfixture.a: lib.rs\n";
    fs::write(build.join("libfixture.d"), rule).unwrap();
    for unit in ["deps", "build/fixture/abc/out"] {
        let dir = build.join(unit);
        fs::create_dir_all(&dir).unwrap();
        if unit.starts_with("build") {
            fs::write(build.join("build/note"), b"").unwrap();
        }
        let record = dir.join("fixture-abc.d");
        let file = dir.join("libfixture-abc.a");
        fs::write(&file, b"archive").unwrap();
        let metadata = [
            "CARGO_CRATE_NAME=fixture",
            "CARGO_PKG_DESCRIPTION=a=b",
            "CARGO_PKG_AUTHORS=",
            "CARGO_PKG_HOMEPAGE=",
            "CARGO_PKG_REPOSITORY=",
            "CARGO_PKG_LICENSE=MIT",
            "CARGO_PKG_RUST_VERSION=1.90",
            "CARGO_PRIMARY_PACKAGE=1",
            "CARGO_BIN_NAME",
            "SDKROOT=/sdk",
            "DEVELOPER_DIR=/tools",
            "DYLD_LIBRARY_PATH=/lib",
        ]
        .map(|read| format!("# env-dep:{read}\n"))
        .concat();
        fs::write(&record, format!("{rule}{metadata}")).unwrap();
        audit().unwrap();
        for name in [
            "CARGO_MANIFEST_DIR",
            "CARGO_MANIFEST_PATH",
            "CARGO_PKG_UNDECLARED",
            "EXACT_UNKNOWN",
        ] {
            fs::write(&record, format!("{rule}# env-dep:{name}=value\n")).unwrap();
            assert!(audit().unwrap_err().to_string().contains(name));
        }
        fs::remove_file(file).unwrap();
        assert!(audit()
            .unwrap_err()
            .to_string()
            .contains("missing compiler dependency record"));
    }
}
