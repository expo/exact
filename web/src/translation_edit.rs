//! A save that changes only words in an existing table (LLP 1243.001 D5).
use crate::{assets, provenance::Provenance};
use exact_plan::{
    i18n::{compile_message, Message},
    Plan,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

type Inputs = BTreeMap<String, Vec<u8>>;

pub(crate) fn digest(inputs: &Inputs, assets: &assets::Cache) -> Sha256 {
    let mut digest = Sha256::new();
    digest.update(b"exact-static-web-v1\0");
    for (name, bytes) in inputs {
        digest.update((name.len() as u64).to_le_bytes());
        digest.update(name);
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    }
    assets::fingerprint(&mut digest, assets, inputs);
    digest
}

// The publisher also scans the string pool for features and asset names.
fn scanned(text: &str) -> bool {
    use exact_core_plan::presentation::{cancels_presses, swipe_haptic};
    crate::projection::props::artwork::symbol_name(text).is_some()
        || crate::tint::mentions_accent(text)
        || crate::commands::smooth(text)
        || assets::picture(text).is_some()
        || cancels_presses(text)
        || swipe_haptic(text)
        || text.trim_start().starts_with("light-dark(")
        || matches!(
            text,
            contract_lower::dataset::PAN_KEY | contract_lower::dataset::PAN_START_KEY
        )
        || text.contains(['#', ';'])
        || text.chars().any(char::is_control)
}

pub(crate) struct Edit {
    root: PathBuf,
    inputs: Inputs,
    plan: Plan,
    shared: BTreeSet<String>,
    pub(crate) paths: Vec<PathBuf>,
}

impl Edit {
    pub(crate) fn new(app: &Path, inputs: &Inputs, plan: &Plan) -> Box<Self> {
        // A string interned by code, a key or another table cannot move independently.
        let mut stripped = plan.clone();
        for row in stripped.texts.iter_mut() {
            row.text = row.key;
        }
        stripped.compact_strings();
        let mut shared: BTreeSet<_> = stripped.strings.iter().map(str::to_owned).collect();
        let mut seen = BTreeSet::new();
        for row in &plan.texts {
            if !seen.insert(row.text.0) {
                shared.insert(plan.str(row.text).into());
            }
        }
        Box::new(Self {
            root: app.join("strings"),
            inputs: inputs.clone(),
            plan: plan.clone(),
            shared,
            paths: Vec::new(),
        })
    }

    pub(crate) fn publish(
        &mut self,
        old: &Path,
        out: &Path,
        path: &Path,
        assets: &assets::Cache,
    ) -> Option<String> {
        if path.parent()? != self.root
            || path.extension()? != "json"
            || !path.symlink_metadata().ok()?.is_file()
        {
            return None;
        }
        let tag = path.file_stem()?.to_str()?;
        let locale = self
            .plan
            .locales
            .iter()
            .skip(1)
            .find(|row| self.plan.str(row.name) == tag)?;
        let source = format!("strings/{tag}.json");
        let file = format!("exact-texts/{tag}.json");
        let bytes = fs::read(path).ok()?;
        let read = |bytes: &[u8]| serde_json::from_slice::<BTreeMap<String, String>>(bytes).ok();
        let before = read(self.inputs.get(&source)?)?;
        let after = read(&bytes)?;
        if !before.keys().eq(after.keys()) {
            return None;
        }
        let rows = &self.plan.texts[locale.texts.start as usize..][..locale.texts.len as usize];
        let mut table: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(&fs::read(old.join(&file)).ok()?).ok()?;
        let mut replacements = Vec::new();
        let mut used: BTreeSet<_> = self.plan.strings.iter().collect();
        for (key, text) in &after {
            let prev = &before[key];
            if prev == text {
                continue;
            }
            // The previous build checked these names against the base. A selector, a new
            // placeholder or a different escape helper needs the compiler again.
            let (Message::Simple(_), Message::Simple(_)) =
                (compile_message(prev).ok()?, compile_message(text).ok()?)
            else {
                return None;
            };
            let names = |s: &str| {
                exact_plan::strings::placeholders(s)
                    .map(str::to_owned)
                    .collect::<BTreeSet<_>>()
            };
            if names(prev) != names(text) || prev.contains('\\') != text.contains('\\') {
                return None;
            }
            if let Ok(i) = rows.binary_search_by_key(&key.as_str(), |row| self.plan.str(row.key)) {
                if scanned(prev)
                    || scanned(text)
                    || self.shared.contains(prev)
                    || !used.insert(text)
                    || self.plan.str(rows[i].text) != prev
                {
                    return None;
                }
                replacements.push((rows[i].text.0 as usize, text));
                *table.get_mut(key)? = text.clone().into();
            }
        }
        // The caller drops this cache on any failure, including a failed link.
        for (id, text) in replacements {
            self.plan.strings.set(id, text);
        }
        self.inputs.insert(source, bytes);
        let mut hash = digest(&self.inputs, assets);
        hash.update(self.plan.encode());
        hash.update([1]);
        let mut provenance: Provenance =
            serde_json::from_slice(&fs::read(old.join("provenance.json")).ok()?).ok()?;
        provenance.inputs_sha256 = format!("{:x}", hash.finalize());
        let mut stage = tempfile::tempdir_in(out.parent()?).ok()?;
        link(old, stage.path(), Path::new(""), Path::new(&file)).ok()?;
        fs::write(stage.path().join(file), serde_json::to_vec(&table).ok()?).ok()?;
        fs::write(
            stage.path().join("provenance.json"),
            serde_json::to_vec(&provenance).ok()?,
        )
        .ok()?;
        fs::rename(stage.path(), out).ok()?;
        stage.disable_cleanup(true);
        Some(tag.into())
    }
}

fn link(old: &Path, out: &Path, dir: &Path, edited: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(old.join(dir))? {
        let entry = entry?;
        let name = dir.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir(out.join(&name))?;
            link(old, out, &name, edited)?;
        } else if name != edited && name != Path::new("provenance.json") {
            fs::hard_link(entry.path(), out.join(name))?;
        }
    }
    Ok(())
}
