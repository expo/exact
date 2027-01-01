//! Options inherited by compiler workers and child builds. Each program takes a fresh
//! monitor so a failed edit cannot stop the next one.

use crate::CompileError;
use contract_syntax::{
    budget::{Budget, Excess},
    File,
};
use exact_diag::{memory, CompilationBudget, ComponentSites};
use serde_json::Value;

pub(crate) const ID: &str = "compile-budget";
const SITES: &str = "EXACT_COMPILER_MAX_SITES";
const MEMORY: &str = "EXACT_COMPILER_MAX_MEMORY";

/// The two optional command-line overrides.
#[derive(Default)]
pub struct Limits {
    sites: Option<usize>,
    memory: Option<u64>,
}

impl Limits {
    /// Parse one flag, refusing repeated, empty and overflowing values.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), &'static str> {
        match name {
            "max-sites" if self.sites.is_none() => {
                self.sites = value.parse().ok().filter(|&n| n > 0);
                self.sites.ok_or("a positive site count")?;
            }
            "max-memory" if self.memory.is_none() => {
                self.memory = Some(size(value)?);
            }
            _ => return Err("one value per limit"),
        }
        Ok(())
    }

    /// Apply before starting compiler threads, as for the component cost report.
    pub fn request(&self) {
        if let Some(n) = self.sites {
            std::env::set_var(SITES, n.to_string());
        }
        if let Some(n) = self.memory {
            std::env::set_var(MEMORY, n.to_string());
        }
    }
}

pub(crate) fn size(value: &str) -> Result<u64, &'static str> {
    let invalid = "a positive size in bytes, KiB, MiB or GiB (for example 8GiB)";
    let (digits, unit) = value.split_at(value.bytes().take_while(u8::is_ascii_digit).count());
    let scale = match unit {
        "" | "B" => 1,
        "KiB" => 1024,
        "MiB" => 1024 * 1024,
        "GiB" => 1024 * 1024 * 1024,
        _ => return Err(invalid),
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale))
        .filter(|&n| n > 0)
        .ok_or(invalid)
}

pub(crate) fn attach(file: &mut File, manifest: &Value) {
    let project = &manifest["compiler"];
    let sites = std::env::var(SITES)
        .ok()
        .and_then(|s| s.parse().ok())
        .or_else(|| project["maxSites"].as_u64().and_then(|n| n.try_into().ok()));
    let memory = std::env::var(MEMORY)
        .ok()
        .and_then(|s| s.parse().ok())
        .or_else(|| size(project["maxMemory"].as_str()?).ok());
    if sites.is_some() || memory.is_some() {
        Budget::attach(file, sites, memory, |_| memory::bytes());
    }
}

pub(crate) fn refusal(e: &Excess) -> CompileError {
    let (metric, unit, flag) = if e.memory {
        (memory::METRIC, "bytes", "--max-memory")
    } else {
        ("expansion sites", "sites", "--max-sites")
    };
    let mut message = format!(
        "Compilation stopped at phase={} pass={} with {metric} observed={} limit={} unit={unit}.",
        e.phase, e.pass, e.observed, e.limit
    );
    if !e.components.is_empty() {
        message.push_str(" Component sites");
        for (name, sites) in &e.components {
            message.push_str(&format!(" {name}={sites}"));
        }
        message.push('.');
    }
    message.push_str(&format!(" Reduce repeated content or raise {flag}."));
    CompileError {
        pass: "compile",
        id: ID.into(),
        message,
        span: e.span,
        file: None,
        related: Box::new([]),
    }
}

/// Native packaging tools can return a rendered compiler error, including its source location.
pub fn from_host(message: &str) -> Option<exact_diag::Diagnostic> {
    let body = message
        .split_once("[compile-budget] ")
        .map_or(message, |(_, body)| body);
    let fields = parse_record(body)?;
    Some(diagnostic(message, fields))
}

fn diagnostic(message: &str, budget: Box<CompilationBudget>) -> exact_diag::Diagnostic {
    use exact_diag::{ids, Applicability, Diagnostic, Fix};
    let id = ids::COMPILE_BUDGET;
    let mut diagnostic = Diagnostic::new(id, message).fix(Fix::command(
        "Explain the compiler budget",
        Applicability::None,
        ["exact", "explain", id.name],
    ));
    diagnostic.budget = Some(budget);
    diagnostic
}

impl CompileError {
    /// The same refusal in a build or development envelope.
    pub fn budget_diagnostic(&self) -> Option<exact_diag::Diagnostic> {
        Some(diagnostic(&self.message, self.budget()?))
    }

    pub(crate) fn budget(&self) -> Option<Box<CompilationBudget>> {
        if self.id != ID {
            return None;
        }
        parse_record(&self.message)
    }
}

// The field names travel through the compiler's text interface, including native packagers.
fn parse_record(message: &str) -> Option<Box<CompilationBudget>> {
    let message = message.strip_prefix("Compilation stopped at ")?;
    let (header, rest) = message.split_once(". ")?;
    let field = |key: &str| header.split_whitespace().find_map(|s| s.strip_prefix(key));
    let unit = field("unit=")?;
    let mut components = Vec::new();
    if let Some(counts) = rest.strip_prefix("Component sites ") {
        for pair in counts.split_once(". ")?.0.split_whitespace() {
            let (name, n) = pair.rsplit_once('=')?;
            components.push(ComponentSites {
                name: name.into(),
                sites: n.parse().ok()?,
            });
        }
    }
    Some(Box::new(CompilationBudget {
        phase: field("phase=")?.into(),
        pass: field("pass=")?.parse().ok()?,
        metric: if unit == "bytes" {
            memory::METRIC
        } else {
            unit
        }
        .into(),
        unit: unit.into(),
        observed: field("observed=")?.parse().ok()?,
        limit: field("limit=")?.parse().ok()?,
        components,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_crossings_survive_selection_and_lowering() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let source = "component App:\n  view:\n    column:\n      Row()\n      Row()\ncomponent Row:\n  view:\n    text \"ok\"\n";
        // The second expansion starts within the first selection pass.
        for (phase, crossing) in [("select", 1), ("expand", 3), ("lower", 1)] {
            let mut file = contract_syntax::parse(source).unwrap();
            let count = AtomicUsize::new(0);
            Budget::attach(&mut file, None, Some(100), move |at| {
                Some(
                    if at == phase && count.fetch_add(1, Ordering::Relaxed) + 1 == crossing {
                        101
                    } else {
                        100
                    },
                )
            });
            let err = crate::compile_file(file, None).err().expect("must refuse");
            let record = err.budget().unwrap();
            assert_eq!(record.phase, phase, "{err}");
            assert_eq!(record.pass, 1);
            assert_eq!((record.observed, record.limit), (101, 100));
            assert_eq!(
                record.components,
                [ComponentSites {
                    name: "Row".into(),
                    sites: 2
                }]
            );
        }
    }

    #[test]
    fn a_sample_inside_lowering_stops_at_the_current_node() {
        let rows = "      text \"row\"\n".repeat(1100);
        let src = format!("component App:\n  view:\n    column:\n{rows}");
        let mut file = contract_syntax::parse(&src).unwrap();
        let entered = std::sync::atomic::AtomicBool::new(false);
        Budget::attach(&mut file, None, Some(100), move |phase| {
            let over = phase == "lower" && entered.swap(true, std::sync::atomic::Ordering::Relaxed);
            over.then_some(101)
        });
        let err = crate::compile_file(file, None).err().expect("must refuse");
        assert_eq!(err.budget().unwrap().phase, "lower");
        assert_eq!(err.span.line, 1026);
    }

    #[test]
    fn malformed_limits_never_disable_a_budget() {
        for value in ["0", "-1", "1.5GiB", "1Bextra", "18446744073709551615GiB"] {
            assert!(
                Limits::default().set("max-memory", value).is_err(),
                "{value}"
            );
        }
        for value in ["", "0", "-1", "one", "18446744073709551616"] {
            assert!(
                Limits::default().set("max-sites", value).is_err(),
                "{value}"
            );
        }
    }
}
