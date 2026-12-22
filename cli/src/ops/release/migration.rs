//! Exact 2 source migration (LLP 1209.008 D4).
use super::*;

pub fn migrate(request: &Request) -> Outcome {
    let inventory = request.flag("stability-inventory");
    let write = request.flag("write");
    let from_exact2 = write || (!inventory && request.flag("from-exact2"));
    let refuse = |reason| Outcome::refused(vec![Diagnostic::new(ids::CHECK_FINDING, reason)]);
    let mut checklist = Vec::new();
    if write {
        checklist = match rewrite(request) {
            Ok(lines) => lines,
            Err(message) => return refuse(message),
        };
    } else if !inventory {
        checklist.extend(include_str!("migration.txt").lines().map(String::from));
        if from_exact2 {
            let project = request.cwd.join(request.target.as_deref().unwrap_or("."));
            if let Err(error) = migration_checklist(&project, &mut checklist) {
                return refuse(format!("Cannot inspect {}: {error}", project.display()));
            }
        }
    }
    let text = if inventory {
        let count = STABILITY_INVENTORY.len();
        format!("1.0 stability inventory: {count} surface families")
    } else {
        checklist.join("\n")
    };
    Outcome::new(
        json!({
            "from_exact2": from_exact2,
            "stability_inventory": inventory.then_some(STABILITY_INVENTORY),
            "os_support_policy": BETA_OS_SUPPORT_POLICY,
            "checklist": checklist,
        }),
        text,
    )
}

fn rewrite(request: &Request) -> Result<Vec<String>, String> {
    let usage = "Run `exact migrate <file.contract> --write` on one source file.";
    let file = request.target.as_deref().ok_or(usage)?;
    if !file.ends_with(".contract") || request.flag("stability-inventory") {
        return Err(usage.into());
    }
    let path = request.cwd.join(file);
    let before = std::fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
    let mut session = contract::CompileSession::new();
    let render = |error| format!("{file}:{error}");
    let after = session
        .migrate_path_source(&path, &before)
        .map_err(|es| es.into_iter().map(render).collect::<Vec<_>>().join("\n"))?;
    let action = if before == after {
        "unchanged"
    } else {
        super::super::fmt::write_atomic_source(&path, after.as_bytes())
            .map_err(|e| format!("{file}: {e}"))?;
        "migrated"
    };
    let mut checklist = vec![format!("{file}: {action}")];
    if before.contains("task") {
        checklist.extend(session.migration_task_warnings(&path, [(path.clone(), before, after)]));
    }
    Ok(checklist)
}

pub(super) fn migration_checklist(root: &Path, steps: &mut Vec<String>) -> std::io::Result<()> {
    let policy = contract::WorkspacePolicy::new(root, 16 * 1024 * 1024, usize::MAX)?;
    for issue in contract::Manifest::authored_diagnostics(&policy) {
        steps.push(format!("app.json#{}: {}", issue.pointer, issue.remedy));
    }
    let (_, files, truncated) = policy.list_contract_files(None, usize::MAX, 128, usize::MAX)?;
    let mut session = contract::CompileSession::with_workspace_policy(policy.clone());
    let mut edits = Vec::new();
    let mut has_tasks = false;
    for file in files {
        let (path, _, source) = policy.read_relative_file(&file, policy.max_file_bytes())?;
        has_tasks |= source.contains("task");
        let after = match session.migrate_path_source(&path, &source) {
            Ok(after) => after,
            Err(errors) => {
                steps.extend(errors.into_iter().map(|e| format!("{file}:{e}")));
                continue;
            }
        };
        let start = steps.len();
        if after.contains("@exact/") {
            for d in session.check_path_source(&path, &after).diagnostics {
                let id = d.error.id;
                if id == "contract-use-standard-unavailable"
                    || id == "contract-module-stream-unsupported"
                {
                    let reason = d.error.message;
                    steps.push(format!("{file}: unavailable in the beta. {reason}"));
                }
            }
        }
        if let Ok(app) = contract_syntax::parse(&after) {
            let names = contract_syntax::scope::summary(&app).sources;
            let midi = ["exactMIDI", "requestMIDIAccess", "sendMIDI"];
            let sampler = ["playSound", "playSounds", "stopSounds", "setSounds"];
            if !app.sounds.is_empty()
                || app.components.iter().any(|c| !c.sequences.is_empty())
                || names.contains("exactTransport")
                || midi.into_iter().any(|name| names.contains(name))
                || sampler.into_iter().any(|name| names.contains(name))
            {
                steps.push(format!("{file}: the sampler, transport, MIDI and sequence playback are unavailable in the beta. Keep these features on Exact 2."));
            }
        }
        if steps.len() == start {
            if after == source {
                steps.push(format!("{file}: unchanged"));
            } else {
                steps.push(format!("{file}: ready for `exact migrate --write`."));
            }
        }
        if after != source {
            edits.push((path, source, after));
        }
    }
    if has_tasks {
        steps.extend(session.migration_task_warnings(policy.root(), edits));
    }
    if truncated {
        steps.push("The directory walk reached its depth limit. Run the checklist in the remaining subdirectory.".into());
    }
    Ok(())
}
