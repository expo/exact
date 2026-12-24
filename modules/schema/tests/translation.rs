use exact_module_schema::{digest::sha256_hex, local, Target};
use exact_plan::{builder::PlanBuilder, SourcesId};
use std::path::Path;

#[test]
fn translation_links_only_the_selected_calls_and_gates_preparation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let id = "local/@exact/translation";
    assert_eq!(local::provider_interface(id), "@exact/translation");
    let declaration =
        std::fs::read(root.join("modules/registry/declarations/translation.json")).unwrap();
    let digest = sha256_hex(&declaration);
    for target in [Target::Ios, Target::Macos] {
        for (name, slice) in [
            ("translationStatus", "status"),
            ("translate", "translate"),
            ("prepareTranslation", "prepare"),
        ] {
            let load = |request: &str| {
                let mut builder = PlanBuilder::new(0, 0);
                builder.module(
                    SourcesId(0),
                    ("translation", id),
                    name,
                    true,
                    false,
                    request,
                    "",
                    "",
                );
                local::apple_provider(
                    &root,
                    target,
                    builder.plan(),
                    id,
                    &root,
                    (|| unreachable!(), || unreachable!(), || unreachable!()),
                )
            };
            let pkg = load(&format!("schema:{slice}:{digest}")).unwrap();
            let [op] = pkg.schema.operations.as_slice() else {
                panic!("expected one call")
            };
            assert_eq!(op.name, name);
            assert_eq!(op.requires_user_activation, slice == "prepare");
            assert_eq!(op.requires_foreground, slice == "prepare");
            assert_eq!(pkg.sources.len(), 2);
            assert!(pkg.sources.iter().all(|path| path.is_file()));
            assert_eq!(
                pkg.sources.iter().any(|p| p.ends_with("Prepare.swift")),
                slice == "prepare"
            );
            assert!(load(&format!("schema:{slice}:stale")).is_err());
            assert!(load(&format!("schema:other:{digest}")).is_err());
        }
    }
}
