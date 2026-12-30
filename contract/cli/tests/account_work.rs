use crate::folder::Folder;

fn compile_account_work(
    source: &str,
    _: usize,
) -> (exact_plan::collection::CollectionPlan, Vec<u8>) {
    let app = Folder::new();
    let entry = app.join("app.contract");
    std::fs::write(&entry, source).unwrap();
    std::fs::write(
        app.join("app.json"),
        include_str!("../../tests/fixtures/account/app.json"),
    )
    .unwrap();
    let compiled = contract::compile_path_collection_mapped(&entry).unwrap();
    (compiled.plan, compiled.envelope)
}

#[path = "../../tests/account_work.rs"]
mod account;
