//! `diag/REFERENCE.md` is what the diagnostic table generates (P15).

#[test]
fn the_reference_page_is_current() {
    every_id_is_in_one_section();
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
    let mut anchors = std::collections::BTreeSet::new();
    for (title, prefixes) in SECTIONS {
        assert!(
            !title.trim().is_empty(),
            "a `[[section]]` of diag/tables/diagnostics.toml has an empty title"
        );
        let anchor = title
            .replace(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-', "")
            .to_lowercase()
            .replace(' ', "-");
        assert!(
            !anchor.is_empty() && anchors.insert(anchor),
            "section `{title}` of diag/tables/diagnostics.toml shares an anchor with another section"
        );
        assert!(
            !prefixes.is_empty(),
            "section `{title}` of diag/tables/diagnostics.toml lists no prefix"
        );
        for prefix in *prefixes {
            assert!(
                !prefix.is_empty() && ENTRIES.iter().any(|e| e.id.name.starts_with(prefix)),
                "prefix `{prefix}` in section `{title}` of diag/tables/diagnostics.toml takes no id"
            );
        }
    }
    for entry in ENTRIES {
        let matches = SECTIONS
            .iter()
            .flat_map(|(_, prefixes)| prefixes.iter())
            .filter(|prefix| entry.id.name.starts_with(**prefix))
            .count();
        assert_eq!(
            matches, 1,
            "`{}` matches {matches} `[[section]]` prefixes in diag/tables/diagnostics.toml; give exactly one a prefix it starts with",
            entry.id.name
        );
    }
}
