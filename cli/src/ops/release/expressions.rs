//! Delivery preflight for one archived iOS executable (LLP 1172.014 E2, E7).
use super::*;
use exact_apple_tool::build::delivery::{LinkedExpressions, EXPRESSION_RECORD};
use exact_delivery::{
    encode_hex,
    prepare::{self, PlanCheck},
};
use exact_trust::sha256_bytes;
use sha2::{Digest, Sha256};

pub(super) struct Build {
    links: LinkedExpressions,
    digest: [u8; 32],
}

impl Build {
    pub fn load(executable: &Path) -> Result<Self, String> {
        let bundle = executable
            .parent()
            .ok_or("Supply the executable inside the archived .app.")?;
        let path = bundle.with_file_name(EXPRESSION_RECORD);
        let restore =
            |p: &Path, e| format!("Restore {} from the release build ({e}).", p.display());
        let raw = prepare::document(&path).map_err(|e| restore(&path, e))?;
        let links: LinkedExpressions = serde_json::from_slice(&raw).map_err(|e| {
            format!(
                "Invalid {} ({e}). Restore the build record.",
                path.display()
            )
        })?;
        if links.version != 1 || links.target != "ios-arm64" || !links.bodies.is_sorted() {
            return Err("Use a version 1 iOS expression record from the release build.".into());
        }
        let mut file = prepare::open_input(executable).map_err(|e| restore(executable, e))?;
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
        if links.executable_sha256 != encode_hex(hash.finalize().into()) {
            return Err(
                "Executable digest mismatch. Use the executable archived with this record.".into(),
            );
        }
        Ok(Self {
            links,
            digest: sha256_bytes(&raw),
        })
    }
}

impl PlanCheck for Build {
    fn record_sha256(&self) -> [u8; 32] {
        self.digest
    }

    fn verify(&self, bootstrap_sha256: &str, bytes: &[u8]) -> Result<(), String> {
        if self.links.bootstrap_sha256.as_deref() != Some(bootstrap_sha256) {
            return Err(
                "Bootstrap digest mismatch. Use delivery.json from the selected build.".into(),
            );
        }
        let plan = exact_plan::Plan::decode(bytes)
            .map_err(|e| format!("Cannot read hello.plan ({e:?}). Rebuild the candidate."))?;
        // A plan with only static text needs no evaluator, even for its string operands.
        let admission = exact_core_link::DYNAMIC.admit_on(
            exact_core_plan::AdmissionHost::UIKit,
            &plan,
            |_, _| {},
        )?;
        if !exact_core_plan::needs_session(&plan, &admission.used, |_| true) {
            return Ok(());
        }
        let mut missing = 0;
        let mut offsets = Vec::new();
        plan.each_code(&mut |row| {
            if row.len == 0 {
                return;
            }
            let key = plan.code_at(row);
            if self
                .links
                .bodies
                .binary_search_by(|b| b.as_slice().cmp(&key))
                .is_err()
            {
                missing += 1;
                if offsets.len() < 4 && !offsets.contains(&row.offset) {
                    offsets.push(row.offset);
                }
            }
        });
        if missing != 0 {
            let noun = if missing == 1 { "use" } else { "uses" };
            return Err(format!(
                "evaluator.body-unlinked: {missing} {noun} in hello.plan at code offsets {offsets:?} for executable {}. Ship a new binary or revert the edit.",
                self.links.executable_sha256
            ));
        }
        Ok(())
    }
}

pub(super) fn receipt(mut out: Outcome, build: Option<&Build>) -> Outcome {
    if !out.result.is_object() {
        return out;
    }
    let mut coverage = json!({"status":"not checked"});
    let summary = if let Some(build) = build {
        let exe = &build.links.executable_sha256;
        coverage = json!({
            "status":"checked","builds":1,"executable_sha256":exe,
            "bootstrap_sha256":build.links.bootstrap_sha256,
            "record_sha256":encode_hex(build.digest),
            "not_checked":["styles","native providers","bytecode execution","other installed builds","Android"]
        });
        format!("iOS expression coverage checked for one build ({exe}). Styles, native providers, bytecode execution, other installed builds and Android not checked.")
    } else {
        "iOS expression coverage not checked.".to_string()
    };
    out.result["ios_expressions"] = coverage;
    out.text.push_str(&format!(" {summary}"));
    out
}
