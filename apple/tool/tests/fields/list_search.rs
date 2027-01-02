use super::*;

#[test]
fn list_header_links_the_editor_without_navigation_search() {
    let path = root().join("apple/tool/tests/fields/list_search.contract");
    exact_apple_tool::build::compile_app_from(
        exact_apple_tool::build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "list-search",
        &path,
    )
    .unwrap();
    let object = exact_apple_tool::build::product_directory("compile-only")
        .join("simulator-list-search-release/ExactHello.o");
    let symbols = Command::new("xcrun")
        .arg("nm")
        .arg(object)
        .output()
        .unwrap();
    assert!(symbols.status.success());
    let names = String::from_utf8(symbols.stdout).unwrap();
    assert!(names.contains("10ListSearchC"));
    assert!(!names.contains("12HeaderSearchC"));
}

#[test]
#[ignore = "uses an iOS simulator"]
fn list_header_commit_cancel_and_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let bin = search_compile::compiler(&dir, true)("list-search", false, None);
    let mut sim = Simulator::named(&format!("list-search-{}", std::process::id())).unwrap();
    let output = sim.run_probe(&bin).unwrap();
    sim.delete().unwrap();
    assert!(output.status.success(), "{output:?}");
}
