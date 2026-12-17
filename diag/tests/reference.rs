//! `diag/REFERENCE.md` is what the diagnostic table generates (P15).

#[test]
fn the_reference_page_is_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("REFERENCE.md");
    let page = exact_diag::catalog::reference();
    if std::env::var_os("EXACT_BLESS").is_some() {
        std::fs::write(&path, page).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == page,
        "diag/REFERENCE.md is not what the table generates; regenerate it with \
         `EXACT_BLESS=1 cargo test -p exact-diag --test reference`"
    );
}

#[test]
fn every_id_is_in_one_section() {
    use exact_diag::catalog::{ENTRIES, SECTIONS};
    let takes = |prefixes: &[&str], id: &str| prefixes.iter().any(|p| id.starts_with(p));
    for entry in ENTRIES {
        let sections = SECTIONS
            .iter()
            .filter(|(_, prefixes)| takes(prefixes, entry.id.name))
            .count();
        assert_eq!(
            sections, 1,
            "`{}` is in {sections} `[[section]]`s of diag/tables/diagnostics.toml; give exactly one a prefix it starts with",
            entry.id.name
        );
    }
    for (title, prefixes) in SECTIONS {
        assert!(
            ENTRIES.iter().any(|e| takes(prefixes, e.id.name)),
            "section `{title}` of diag/tables/diagnostics.toml takes no id"
        );
    }
}
