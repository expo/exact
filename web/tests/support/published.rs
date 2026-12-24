//! What a build published, for a test that records its bytes.

use std::{collections::BTreeMap, fs, path::Path};

#[path = "../../../plan/tests/support/digests.rs"]
mod digests;

/// Every file under `site`, by its path from there. The `inputs_sha256` of a development site's
/// provenance record covers `app`'s plan with its header, so it moves with every change of the
/// plan format. The record here has the digest of the plan without the header's digests there.
pub fn files(app: &Path, site: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![site.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = path.strip_prefix(site).unwrap().to_str().unwrap();
            files.insert(name.replace('\\', "/"), fs::read(&path).unwrap());
        }
    }
    if let Some(record) = files.get_mut("provenance.json") {
        let plan = contract::compile_path(&app.join("app.contract")).unwrap();
        let plan = contract::plan_digest(&digests::without_digests(plan.encode()));
        let text = std::str::from_utf8(record).unwrap();
        let (before, after) = text.split_once(r#""inputs_sha256":""#).unwrap();
        let (inputs, after) = after.split_at(plan.len());
        assert!(inputs.bytes().all(|digit| digit.is_ascii_hexdigit()) && after.starts_with('"'));
        *record = format!(r#"{before}"inputs_sha256":"{plan}{after}"#).into_bytes();
    }
    files
}
