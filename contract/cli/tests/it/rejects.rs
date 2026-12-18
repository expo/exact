//! The reject fixtures (`contract/corpus/rejects.txt`, LLP 1004 D6): each is
//! refused with exactly its diagnostic id, and the compiler diagnostic page
//! (`contract/reference/DIAGNOSTICS.md`) shows the first fixture of each id.

use super::corpus::Schedule;
use contract_syntax::fmt::format_canonical;

struct Reject {
    id: String,
    source: String,
}

fn rejects() -> Vec<Reject> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../corpus/rejects.txt");
    let text = std::fs::read_to_string(path).unwrap();
    text.split("\n---\n")
        .filter(|case| !case.trim().is_empty())
        .map(|case| {
            let mut lines = case
                .lines()
                .skip_while(|l| l.trim().is_empty() || l.starts_with('#'));
            let head = lines.next().unwrap_or_default();
            let id = head
                .strip_prefix("== ")
                .unwrap_or_else(|| panic!("a reject fixture starts with `== <id>`, not `{head}`"));
            let source: Vec<_> = lines.filter(|l| !l.starts_with('#')).collect();
            Reject {
                id: id.into(),
                source: source.join("\n") + "\n",
            }
        })
        .collect()
}

fn refusal(source: &str) -> Option<(String, String)> {
    match contract::compile(source) {
        Err(error) => Some((error.id.clone(), error.to_string())),
        Ok(plan) => {
            let report = contract::bake(plan, Schedule).err()?.to_string();
            let id = report.strip_prefix('[')?.split_once(']')?.0.to_string();
            Some((id, report))
        }
    }
}

#[test]
fn reject_fixtures_are_refused_by_exactly_their_id() {
    let rejects = rejects();
    for reject in &rejects {
        let (id, report) =
            refusal(&reject.source).unwrap_or_else(|| panic!("fixture `{}` compiled", reject.id));
        assert_eq!(
            id, reject.id,
            "fixture `{}` was refused as `{id}`: {report}",
            reject.id
        );
    }
    assert!(rejects.len() >= 26, "{} reject fixtures", rejects.len());
}

const SECTIONS: &[(&str, &str)] = &[
    ("Syntax", "syntax-"),
    ("Types", "type-"),
    ("Analysis", "analyze-"),
    ("Routes", "route-"),
    ("Lowering", "lower-"),
    ("Imports and blocks", "contract-"),
    ("First frame", "bake-"),
];

fn shown(reject: &Reject) -> (String, String) {
    let canonical = format_canonical(&reject.source)
        .ok()
        .and_then(|source| Some((refusal(&source)?, source)))
        .filter(|((id, _), _)| *id == reject.id);
    match canonical {
        Some(((_, report), source)) => (source, report),
        None => (reject.source.clone(), refusal(&reject.source).unwrap().1),
    }
}

fn page() -> String {
    let rejects = rejects();
    let mut out = String::from(
        "# Compiler diagnostic reference\n\n\
         The Contract compiler refuses a program with one of these IDs. `contract build --json` \
         reports it as each record's `id`, and `exact check` as the bracketed start of a \
         [`check.finding`](../../diag/REFERENCE.md#check.finding) message, such as \
         `[type-unknown-name] unknown name`. IDs that `exact check` reports under their own \
         name, such as `analyze-read-after-assign`, are in the \
         [diagnostic reference](../../diag/REFERENCE.md#compiler). Each entry shows a program the \
         compiler refuses and its report: the line and column, the ID and the message.\n\n\
         Generated from `contract/corpus/rejects.txt`, one entry for the first fixture of \
         each ID; do not edit.\n\nChoose a section by ID prefix.\n\n",
    );
    for (title, prefix) in SECTIONS {
        let anchor = title.to_lowercase().replace(' ', "-");
        out.push_str(&format!("- [{title}](#{anchor}): `{prefix}*`\n"));
    }
    for (title, prefix) in SECTIONS {
        out.push_str(&format!("\n## {title}\n"));
        let mut seen = std::collections::BTreeSet::new();
        for reject in rejects.iter().filter(|r| r.id.starts_with(prefix)) {
            if !seen.insert(&reject.id) {
                continue;
            }
            let (source, report) = shown(reject);
            out.push_str(&format!(
                "\n### `{}`\n\n```contract\n{source}```\n\n```text\n{}\n```\n",
                reject.id,
                report.trim_end()
            ));
        }
    }
    out
}

#[test]
fn the_compiler_diagnostic_page_is_current() {
    for reject in rejects() {
        assert!(
            SECTIONS
                .iter()
                .any(|(_, prefix)| reject.id.starts_with(prefix)),
            "`{}` needs a section in SECTIONS",
            reject.id
        );
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../reference/DIAGNOSTICS.md");
    let page = page();
    if std::env::var_os("EXACT_BLESS").is_some() {
        std::fs::write(path, &page).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        committed == page,
        "contract/reference/DIAGNOSTICS.md is not what contract/corpus/rejects.txt gives; \
         regenerate it with `EXACT_BLESS=1 cargo test -p contract --test behavior rejects::`"
    );
}
