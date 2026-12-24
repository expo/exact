use exact_diag::catalog::{Entry, FixtureFile, ENTRIES};
use exact_diag::{ids, Applicability, Fix};
use exact_op::{Outcome, Request};
use serde_json::{json, Value};

use crate::parse::{nearest, refusal, suggest};

fn files(files: &[FixtureFile]) -> Value {
    files
        .iter()
        .map(|f| json!({ "path": f.path, "text": String::from_utf8_lossy(f.bytes) }))
        .collect()
}

fn summary(entry: &Entry) -> Value {
    json!({
        "id": entry.id.name,
        "layer": entry.layer,
        "class": entry.id.class,
        "severity": entry.id.severity,
        "title": entry.id.title,
    })
}

pub fn run(request: &Request) -> Outcome {
    let Some(name) = request.target.as_deref() else {
        let entries: Vec<_> = ENTRIES
            .iter()
            .map(summary)
            .chain(contract::diagnostics::entries().map(|entry| entry.summary()))
            .collect();
        fn field<'a>(entry: &'a Value, key: &str) -> &'a str {
            entry[key].as_str().expect("diagnostic summary")
        }
        let width = entries
            .iter()
            .map(|e| field(e, "id").len())
            .max()
            .unwrap_or(0);
        let mut text = String::new();
        for entry in &entries {
            text.push_str(&format!(
                "{:<width$}  {:<11}  {}\n",
                field(entry, "id"),
                field(entry, "class"),
                field(entry, "title")
            ));
        }
        return Outcome::new(json!({ "entries": entries }), text);
    };
    let Some(entry) = exact_diag::catalog::find(name) else {
        if let Some(entry) = contract::diagnostics::find(name) {
            return Outcome::new(json!({ "entries": [entry.detail()] }), entry.explain());
        }
        let (line, at) = super::target_at(request);
        let d = refusal(
            ids::EXPLAIN_UNKNOWN_ID,
            format!("no diagnostic has the id `{name}`"),
            line.token(at),
        )
        .expected(if name.starts_with("web.") {
            "a diagnostic id; the static web build's `web.*` ids are in web/REFERENCE.md#refusals"
        } else {
            "a diagnostic id"
        })
        .actual(format!("`{name}`"));
        let ids = ENTRIES.iter().map(|e| e.id.name);
        let guess = nearest(
            name,
            ids.chain(contract::diagnostics::entries().map(|e| e.id)),
        );
        let d = suggest(d, &line, at, guess);
        let list = Fix::command(
            "List the ids",
            Applicability::MachineApplicable,
            ["exact", "explain"],
        );
        return Outcome::refused(vec![d.fix(list)]);
    };
    let mut detail = summary(entry);
    let record: Value =
        serde_json::from_str(entry.record).expect("the table's test holds each record JSON");
    detail["rule"] = json!(entry.rule);
    detail["failing"] = files(entry.input);
    detail["record"] = record;
    detail["repaired"] = if entry.repaired.is_empty() {
        Value::Null
    } else {
        files(entry.repaired)
    };
    Outcome::new(json!({ "entries": [detail] }), entry.explain())
}
