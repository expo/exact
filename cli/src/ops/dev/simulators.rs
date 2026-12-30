//! The choice of an iOS Simulator for `exact dev` (LLP 1199).

use super::{ios, terminal::TerminalGuard, InteractiveHost};
use exact_apple_tool::interactive::{self, HumanSimulator, Selection};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::Path,
};

// A cancelled picker returns None. Only an explicit choice should be remembered.
// Without `term`, there is no terminal to ask.
pub(super) fn resolve_simulator(
    app: &Path,
    host: &InteractiveHost,
    sim_arg: Option<&str>,
    force_pick: bool,
    term: Option<&mut Option<TerminalGuard>>,
) -> Result<Option<(HumanSimulator, bool)>, String> {
    let candidates = interactive::list_available().map_err(|e| e.to_string())?;
    let remembered = interactive::read_remembered(app);
    let remembered = remembered.as_deref();
    let choices = if force_pick {
        interactive::sort_candidates(&candidates, remembered)
    } else {
        let env = std::env::var("EXACT_SIM").ok();
        let query = sim_arg.or_else(|| env.as_deref().filter(|s| !s.trim().is_empty()));
        let installed = if query.is_some_and(|q| !q.trim().is_empty()) {
            BTreeSet::new()
        } else {
            installed_for_app(app, host, &candidates)
        };
        match interactive::select_simulator(&candidates, query, &installed, remembered) {
            Selection::Chosen { device, .. } => {
                if let (None, Some(note)) = (query, also_booted(&device, &candidates)) {
                    eprintln!("{note}");
                }
                return Ok(Some((device, query.is_some())));
            }
            Selection::Ambiguous(list) if term.is_some() => list,
            Selection::Ambiguous(list) => return Err(format_ambiguous(&list)),
            // The list is empty if no Simulator is available, and then the message says so.
            Selection::NotFound(msg) => return Err(msg + &simulator_list(&candidates)),
        }
    };
    let chosen = pick_simulator_interactive(&choices, remembered, term.unwrap_or(&mut None))?;
    Ok(chosen.map(|sim| (sim, true)))
}

fn installed_for_app(
    app: &Path,
    host: &InteractiveHost,
    candidates: &[HumanSimulator],
) -> BTreeSet<String> {
    let booted: Vec<_> = candidates
        .iter()
        .filter(|d| d.is_booted())
        .cloned()
        .collect();
    if booted.len() < 2 {
        return BTreeSet::new();
    }
    ios::bundle_id(app, host)
        .map(|id| interactive::installed_on(&booted, &id))
        .unwrap_or_default()
}

fn pick_simulator_interactive(
    candidates: &[HumanSimulator],
    remembered: Option<&str>,
    term: &mut Option<TerminalGuard>,
) -> Result<Option<HumanSimulator>, String> {
    if candidates.is_empty() {
        return Err(
            "no available iOS 16+ simulator was found; install an iOS simulator runtime in Xcode"
                .into(),
        );
    }
    let prompt_fn = || -> Result<Option<HumanSimulator>, String> {
        let mut err = io::stderr();
        let _ = writeln!(err, "\nSelect an iOS Simulator:");
        for (i, sim) in candidates.iter().enumerate() {
            let suffix = match (sim.is_booted(), remembered == Some(sim.udid.as_str())) {
                (true, true) => " [booted, last]",
                (true, false) => " [booted]",
                (false, true) => " [last]",
                (false, false) => "",
            };
            let number = i + 1;
            let _ = writeln!(err, "  {number}) {} ({}){suffix}", sim.name, sim.os_label());
        }
        let count = candidates.len();
        let _ = write!(err, "Enter 1-{count} (default 1, q to cancel): ");
        let _ = err.flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("q") {
            return Ok(None);
        }
        if trimmed.is_empty() {
            return Ok(Some(candidates[0].clone()));
        }
        let idx: usize = trimmed
            .parse()
            .map_err(|_| format!("invalid selection `{trimmed}`"))?;
        if idx == 0 || idx > candidates.len() {
            return Err(format!(
                "selection {idx} is out of range 1..={}",
                candidates.len()
            ));
        }
        Ok(Some(candidates[idx - 1].clone()))
    };
    match term {
        Some(guard) => guard.suspend(prompt_fn),
        None => prompt_fn(),
    }
}

pub(super) fn simulator_label(sim: &HumanSimulator) -> String {
    format!("{} ({}, {})", sim.name, sim.os_label(), sim.udid)
}

/// Names the other running Simulators, when `exact dev` chose one of them by itself.
pub(super) fn also_booted(chosen: &HumanSimulator, all: &[HumanSimulator]) -> Option<String> {
    let mut others = all.to_vec();
    others.retain(|sim| sim.is_booted() && sim.udid != chosen.udid);
    (!others.is_empty()).then(|| {
        format!(
            "exact dev (iOS): chose {}. To use another booted Simulator, pass `--sim <udid|name>`.{}",
            simulator_label(chosen),
            simulator_list(&others)
        )
    })
}

fn format_ambiguous(list: &[HumanSimulator]) -> String {
    format!(
        "Multiple iOS Simulators match. Pass `--sim <udid|name>` or use `--pick` on a TTY.{}",
        simulator_list(list)
    )
}

fn simulator_list(list: &[HumanSimulator]) -> String {
    let line = |sim| format!("\n  - {}", simulator_label(sim));
    list.iter().map(line).collect()
}

pub(super) fn simulator_json(sim: &HumanSimulator) -> Value {
    json!({
        "udid": sim.udid,
        "name": sim.name,
        "runtime": sim.runtime,
    })
}
