//! Delivery preflight for one archived iOS executable (LLP 1172.014 E2, E7).
use super::*;
use exact_apple_tool::build::delivery::{BuildRecord, EXPRESSION_RECORD};
use exact_delivery::encode_hex;
use exact_delivery::prepare::{open_input, PlanCheck};
use exact_trust::sha256_bytes;
use sha2::{Digest, Sha256};
use std::{cell::Cell, io::Read};

pub(super) struct Build {
    record: BuildRecord,
    digest: [u8; 32],
    missing: Cell<(usize, usize, Option<&'static str>)>,
}

impl Build {
    pub fn load(cwd: &Path, selection: &str) -> Result<Self, String> {
        let older = selection.strip_prefix("v2:");
        let (pin, path) = older.unwrap_or(selection).split_once(':').ok_or(
            "Use --ios-build RECORD_SHA256:EXECUTABLE with the digest from the trusted build receipt.")?;
        let executable = cwd.join(path);
        let bundle = executable
            .parent()
            .filter(|p| p.file_name().is_some())
            .ok_or("Supply the executable inside the archived .app.")?;
        let path = bundle.with_file_name(EXPRESSION_RECORD);
        let open = |p: &Path| {
            open_input(p)
                .map_err(|e| format!("Restore {} from the release build ({e}).", p.display()))
        };
        let mut raw = Vec::new();
        open(&path)?
            .read_to_end(&mut raw)
            .map_err(|e| e.to_string())?;
        let digest = sha256_bytes(&raw);
        if encode_hex(digest) != pin {
            return Err("Record digest mismatch. Restore the original record.".into());
        }
        let invalid = "Use a version 2 or 3 record from the iOS release build.";
        let record: BuildRecord = serde_json::from_slice(&raw)
            .map_err(|e| format!("Invalid build record ({e}). {invalid}"))?;
        if !record.supported() {
            return Err(invalid.into());
        }
        let mut hash = Sha256::new();
        std::io::copy(&mut open(&executable)?, &mut hash).map_err(|e| e.to_string())?;
        if record.executable_sha256 != encode_hex(hash.finalize().into()) {
            return Err("Executable digest mismatch. Restore the original app.".into());
        }
        if older.is_none() && record.links.table_ids.is_none() {
            return Err("This v2 record cannot say which plan tables the app can read. Pin a v3 record from the iOS release your users run. If you have tested this update on the older release, use --ios-build v2:RECORD_SHA256:EXECUTABLE to check only its expressions and styles.".into());
        }
        Ok(Self {
            record,
            digest,
            missing: Cell::default(),
        })
    }

    pub fn receipt(&self, mut out: Outcome) -> Outcome {
        let (bodies, styles, table) = self.missing.get();
        if out.result.is_null() {
            if bodies == 0 && styles == 0 && table.is_none() {
                return unchecked(out);
            }
            out.result = json!({"plan_decoding":"pending"});
        }
        let exe = &self.record.executable_sha256;
        let expressions_status = if bodies == 0 { "checked" } else { "refused" };
        let style_status = if styles == 0 { "partial" } else { "refused" };
        let exclusions = [
            "other style readers, including display scope and paint options",
            "runtime results of open style expressions, animation playback and layout admission",
            "other plan decoder limits",
            "native providers",
            "imported modules",
            "bytecode execution (app.ibc)",
            "origin collection writes",
            "other installed builds",
            "Android",
            "update safety",
        ];
        let table_status = match (table, self.record.links.table_ids) {
            (Some(_), _) => "refused",
            (_, Some(_)) => "checked",
            _ => "not checked",
        };
        let coverage = |status, scope, key: &str, value| {
            json!({
                "status":status, "scope":scope, (key):value,
                "builds":1, "executable_sha256":exe,
                "bootstrap_sha256":self.record.bootstrap_sha256,
                "record_sha256":encode_hex(self.digest), "record_trust":"operator-supplied build digest",
                "not_checked":exclusions
            })
        };
        out.result["ios_expressions"] = coverage(
            expressions_status,
            "hello.plan evaluator wire bytes",
            "missing_uses",
            json!(bodies),
        );
        out.result["ios_styles"] = coverage(
            style_status,
            "hello.plan generated UIKit style cases and selected reader keys",
            "missing_bindings",
            json!(styles),
        );
        out.result["ios_tables"] = coverage(
            table_status,
            "hello.plan Format 7 table IDs",
            "first_unreadable",
            json!(table),
        );
        out.text.push_str(&format!(" iOS hello.plan expressions {expressions_status}, style coverage {style_status}, table IDs {table_status} for one build ({exe}) using the supplied build digest. The check excludes {}.", exclusions.join(", ")));
        out
    }
}

impl PlanCheck for Build {
    fn record_sha256(&self) -> [u8; 32] {
        self.digest
    }

    fn verify(&self, bootstrap_sha256: &str, bytes: &[u8]) -> Result<(), String> {
        if self.record.bootstrap_sha256.as_deref() != Some(bootstrap_sha256) {
            return Err(
                "iOS expressions and styles not checked. Bootstrap digest mismatch. Use delivery.json from the selected build.".into(),
            );
        }
        let plan = exact_plan::Plan::decode(bytes)
            .map_err(|e| format!("Cannot read hello.plan ({e:?}). Rebuild the candidate."))?;
        let mut missing = 0;
        let mut offsets = Vec::new();
        self.record.each_missing(&plan, |offset| {
            missing += 1;
            if offsets.len() < 4 && !offsets.contains(&offset) {
                offsets.push(offset);
            }
        })?;
        let mut count = 0;
        let mut names = Vec::new();
        self.record
            .each_missing_style(&plan, |name, offset| {
                count += 1;
                if names.len() < 4 {
                    use contract_lower::{style_names::STYLE_NAMES, tags::AttrTarget};
                    let property = STYLE_NAMES
                        .iter()
                        .find_map(|&(attr, _, ref target)| {
                            matches!(target, AttrTarget::Styles([id]) if id.name() == name)
                                .then_some(attr)
                        })
                        .unwrap_or(name);
                    names.push(format!("{property} at offset {offset}"));
                }
            })
            .map_err(|e| format!("iOS expressions and styles not checked. {e}"))?;
        let table = self.record.first_unreadable(&plan);
        self.missing.set((missing, count, table));
        let mut gaps = Vec::new();
        if let Some(name) = table {
            gaps.push(format!(
                "there is no reader for the {name} table in hello.plan"
            ));
        }
        if missing != 0 {
            let noun = if missing == 1 { "use" } else { "uses" };
            gaps.push(format!("evaluator.body-unlinked: {missing} {noun} in hello.plan at code offsets {offsets:?}"));
        }
        if count != 0 {
            let names = names.join(", ");
            let noun = if count == 1 { "binding" } else { "bindings" };
            gaps.push(format!(
                "style.value-unlinked: {count} {noun} in hello.plan ({names})"
            ));
        }
        if !gaps.is_empty() {
            return Err(format!(
                "{} for executable {}. Ship a new binary or revert the edit.",
                gaps.join(". "),
                self.record.executable_sha256
            ));
        }
        Ok(())
    }
}

pub(super) fn unchecked(mut out: Outcome) -> Outcome {
    out.result = json!({"plan_decoding":"pending"});
    for key in ["ios_expressions", "ios_styles", "ios_tables"] {
        out.result[key] = json!({"status":"not checked"});
    }
    out
}
