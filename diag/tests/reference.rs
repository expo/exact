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
    use exact_diag::catalog::{reference_anchor, ENTRIES, SECTIONS};
    let mut anchors = std::collections::BTreeSet::new();
    for (title, prefixes) in SECTIONS {
        assert!(
            !title.trim().is_empty(),
            "a `[[section]]` of diag/tables/diagnostics.toml has an empty title"
        );
        let anchor = reference_anchor(title);
        assert!(
            !anchor.is_empty() && anchors.insert(anchor),
            "section `{title}` of diag/tables/diagnostics.toml needs a unique heading anchor"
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
        assert!(
            anchors.insert(reference_anchor(entry.id.name)),
            "id `{}` shares an anchor with another heading in diag/REFERENCE.md",
            entry.id.name
        );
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

fn has_llp_citation(text: &str) -> bool {
    let bytes = text.as_bytes();
    for i in 0..bytes.len().saturating_sub(3) {
        if !bytes[i..i + 3].eq_ignore_ascii_case(b"llp") {
            continue;
        }
        if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
            continue;
        }
        if bytes[i + 3] == b'/' {
            let next = bytes.get(i + 4).copied();
            if next.is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
                return true;
            }
            continue;
        }
        let mut j = i + 3;
        if bytes[j] == b'-' {
            j += 1;
        } else {
            while j < bytes.len() && matches!(bytes[j], b' ' | b'\t' | b'\n' | b'\r') {
                j += 1;
            }
        }
        if j > i + 3 && j < bytes.len() && bytes[j].is_ascii_digit() {
            return true;
        }
    }
    false
}

#[test]
fn non_governs_rules_omit_llp_citations() {
    assert!(has_llp_citation("See (LLP 1242 D3)."));
    assert!(has_llp_citation("See llp 1172.024 V4."));
    assert!(has_llp_citation("See LLP-1183."));
    assert!(has_llp_citation("See ../llp/1172.md."));
    assert!(!has_llp_citation("governs.unknown-llp"));
    assert!(!has_llp_citation("callpath"));

    let violations: Vec<&str> = exact_diag::catalog::ENTRIES
        .iter()
        .filter(|entry| !entry.id.name.starts_with("governs."))
        .filter(|entry| has_llp_citation(entry.rule))
        .map(|entry| entry.id.name)
        .collect();
    assert!(
        violations.is_empty(),
        "diag/tables/diagnostics.toml rules outside governs.* must not cite internal LLPs: {violations:?}"
    );
}
