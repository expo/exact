use super::*;
use crate::{host_target, ContractPlans, CrateType, Package};
use exact_plan::builder::PlanBuilder;

fn check_build(lang: Language) {
    if !crate::test_compiler(lang) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let target = host_target();
    let page = app.join("app.contract");
    fs::write(&page, "component App:\n  view:\n    text \"Hello\"\n").unwrap();
    let source = app.join(lang.file_name());
    let example = root
        .join("app-library/suite/resource")
        .join(lang.file_name());
    let mut text = fs::read_to_string(example).unwrap();
    if lang == Language::Rust {
        text.push_str("\nconst _: &str = include_str!(concat!(\"la\", \"bel.txt\"));\n");
        fs::write(app.join("label.txt"), "one").unwrap();
    }
    fs::write(&source, &text).unwrap();
    let mut b = PlanBuilder::new(0, 0);
    let string = b.primitive(TypeKind::String);
    b.source("greet", &[string], string);
    let mut plans = ContractPlans::from_plan(b.finish().unwrap());
    plans.contract_files.push(page.clone());
    let mut manifest = serde_json::json!({"app":{"id":"dev.exact.greet","name":"Greeting"}});
    if lang == Language::Rust {
        manifest["code"] = serde_json::json!({"inputs":["label.txt"]});
    }
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let digest = || {
        delivery_digest(app, Host::from_triple(&target), &plans.whole, &manifest)
            .unwrap()
            .unwrap()
    };
    let before = digest();
    let package = Package {
        app,
        root,
        work: &app.join(".exact/build"),
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };
    if lang == Language::Rust {
        fs::write(
            &source,
            format!(r#"{text}const _: &str = include_str!("app.contract");"#),
        )
        .unwrap();
        let why = package.build_all(false).err().expect("embedded page");
        assert!(
            why.contains(r#"{"code":{"inputs":["app.contract"]}}"#) && why.contains("app.json"),
            "{why}"
        );
        fs::write(&source, &text).unwrap();
        fs::write(app.join("app.json"), "{}").unwrap();
        let why = package
            .build_all(false)
            .err()
            .expect("unlisted include_str!");
        assert!(
            why.contains("label.txt") && why.contains("app.json"),
            "{why}"
        );
        fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    }
    package.build_all(false).unwrap();
    let built = digest();
    fs::write(app.join("README.md"), "example").unwrap();
    fs::create_dir_all(app.join("assets")).unwrap();
    fs::write(app.join("assets/picture.png"), [1, 2, 3]).unwrap();
    assert_eq!(before, digest(), "{lang:?} documentation and assets");
    fs::write(page, "component App:\n  view:\n    text \"Hi\"\n").unwrap();
    let edited = digest();
    fs::write(source, text.replace("hello:", "welcome:")).unwrap();
    assert_ne!(edited, digest(), "{lang:?} code edit");
    assert_eq!(
        (&before, &before),
        (&built, &edited),
        "{lang:?} build or page edit"
    );
}

macro_rules! delivery_test {
    ($test:ident, $lang:ident) => {
        #[test]
        fn $test() {
            check_build(Language::$lang);
        }
    };
}

delivery_test!(rust, Rust);
delivery_test!(c, C);
delivery_test!(cpp, Cpp);
delivery_test!(zig, Zig);
delivery_test!(laser, Laser);
delivery_test!(blood, Blood);
delivery_test!(swift, Swift);
delivery_test!(kotlin, Kotlin);

#[test]
fn an_outside_header_needs_a_declaration() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let header = dir.path().join("number.h");
    fs::write(&header, "#define N 31\n").unwrap();
    fs::write(
        app.join("app.c"),
        r#"#include "exact_types.h"
#include "../number.h"
typedef struct { int unused; } App;
static void number(App *app, exact_call *call) {
    exact_answer_number(call, N);
}
EXACT_EXPORT(App, number);
"#,
    )
    .unwrap();
    let mut b = PlanBuilder::new(0, 0);
    let number = b.primitive(TypeKind::Number);
    b.source("number", &[], number);
    let plans = ContractPlans::from_plan(b.finish().unwrap());
    let target = host_target();
    let package = Package {
        app: &app,
        root: Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap(),
        work: &dir.path().join("work"),
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };
    let err = package.build(false).err().expect("undeclared header");
    let declaration = serde_json::json!({"code":{"inputs":["../number.h"]}});
    assert!(
        err.contains(&declaration.to_string()) && err.contains("app.json"),
        "{err}"
    );
    fs::write(app.join("app.json"), declaration.to_string()).unwrap();
    package.build(false).unwrap();
    let digest = || {
        delivery_digest(&app, Host::from_triple(&target), &plans.whole, &declaration)
            .unwrap()
            .unwrap()
    };
    let first = digest();
    fs::write(header, "#define N 42\n").unwrap();
    assert_ne!(first, digest());
}

#[test]
fn only_listed_inputs_can_extend_the_source_set() {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("deck");
    let entry = app.join("linux/app.rs");
    fs::create_dir_all(entry.parent().unwrap()).unwrap();
    fs::write(
        app.join("module.contract"),
        "module:\n  read score() -> number\n",
    )
    .unwrap();
    fs::write(&entry, "exact_app::export!(App: score);").unwrap();
    let work = temp.path().join("build");
    fs::create_dir(&work).unwrap();
    let pkg = Package {
        app: &app,
        root: Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap(),
        work: &work,
        target: "x86_64-unknown-linux-gnu",
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: None,
    };

    let names = [
        "target/mod.rs",
        "word.js",
        "word.contract",
        "modules/note/n.txt",
        "windows/shared.rs",
    ];
    for name in names {
        let file = app.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "one").unwrap();
        let err = check(&pkg, &entry, Language::Rust, &[file]).unwrap_err();
        assert!(err.contains(name) && err.contains("module.json"), "{err}");
    }
    let config = serde_json::json!({"code":{"inputs":names}});
    fs::write(app.join("module.json"), config.to_string()).unwrap();
    let paths = names.map(|name| app.join(name));
    check(&pkg, &entry, Language::Rust, &paths).unwrap();
    let files = inputs::files(
        entry.parent().unwrap(),
        Language::Rust,
        Host::Linux,
        &config,
    )
    .unwrap();
    for name in names {
        assert!(files.contains_key(name), "{name}");
    }
    assert!(crate::is_system_path(Path::new(
        "/opt/homebrew/Cellar/ada/include/ada.h"
    )));
}
