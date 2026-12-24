//! The compiler's diagnostic ids, read from the page its tests generate.

use serde_json::{json, Value};

const PAGE: &str = include_str!("../../reference/DIAGNOSTICS.md");

/// One id's entry in `contract/reference/DIAGNOSTICS.md`.
pub struct Entry {
    /// The id, such as `type-unknown-name`.
    pub id: &'static str,
    note: Option<&'static str>,
    example: Option<&'static str>,
    messages: &'static str,
}

fn sections() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGE.split("\n### `")
        .skip(1)
        .filter_map(|entry| entry.split_once('`'))
}

/// Compiler IDs for spelling suggestions, without reading their examples.
pub fn ids() -> impl Iterator<Item = &'static str> {
    sections().map(|(id, _)| id)
}

/// Every entry, in the page's order.
pub fn entries() -> impl Iterator<Item = Entry> {
    sections().map(|(id, body)| Entry::read(id, body))
}

/// The entry of `id`.
pub fn find(id: &str) -> Option<Entry> {
    let (name, body) = sections().find(|(name, _)| *name == id)?;
    Some(Entry::read(name, body))
}

fn fenced(body: &'static str, start: &str) -> Option<&'static str> {
    let (_, rest) = body.split_once(start)?;
    rest.split_once("\n```").map(|(text, _)| text)
}

fn indent(text: &str) -> String {
    let line = |l: &str| format!("  {l}").trim_end().to_string() + "\n";
    text.lines().map(line).collect()
}

impl Entry {
    fn read(id: &'static str, body: &'static str) -> Self {
        let body = body.split("\n## ").next().unwrap();
        let note = body.split("```").next().unwrap().trim();
        Self {
            id,
            note: (!note.is_empty()).then_some(note),
            example: fenced(body, "```contract\n"),
            messages: fenced(body, "```text\n").unwrap_or_default(),
        }
    }

    fn warning(&self) -> bool {
        self.severity() == Some("warning")
    }

    /// The example's severity. An entry without an example does not say it.
    pub fn severity(&self) -> Option<&'static str> {
        self.example?;
        let place = self.messages.split('[').next()?;
        Some(if place.contains("warning") {
            "warning"
        } else {
            "error"
        })
    }

    fn title(&self) -> String {
        format!(
            "Contract compiler {}",
            self.severity().unwrap_or("diagnostic")
        )
    }

    fn doc(&self) -> String {
        format!("contract/reference/DIAGNOSTICS.md#{}", self.id)
    }

    /// The text `exact explain <id>` prints.
    pub fn explain(&self) -> String {
        let mut out = format!("{}: {}\n", self.id, self.title());
        if let Some(note) = self.note {
            out.push_str(&format!("\n{note}\n"));
        }
        if let Some(example) = self.example {
            let label = if self.warning() {
                "Example"
            } else {
                "Failing input"
            };
            out.push_str(&format!("\n{label} (app.contract):\n{}", indent(example)));
        }
        if !self.messages.is_empty() {
            let heading = match self.example {
                Some(_) => "Its report",
                None => "Its messages, with `…` in place of each value",
            };
            out.push_str(&format!("\n{heading}:\n{}", indent(self.messages)));
        }
        out + &format!("\nReference: {}\n", self.doc())
    }

    /// The listing in `exact explain --json`.
    pub fn summary(&self) -> Value {
        let mut detail = json!({
            "id": self.id,
            "layer": "contract",
            "class": "finding",
            "title": self.title(),
            "doc": self.doc(),
        });
        if let Some(severity) = self.severity() {
            detail["severity"] = json!(severity);
        }
        detail
    }

    /// The entry in `exact explain <id> --json`.
    pub fn detail(&self) -> Value {
        let mut detail = self.summary();
        detail["messages"] = json!(self.messages.lines().collect::<Vec<_>>());
        if let Some(note) = self.note {
            detail["note"] = json!(note);
        }
        if let Some(example) = self.example {
            let key = if self.warning() { "example" } else { "failing" };
            detail[key] = json!([{ "path": "app.contract", "text": format!("{example}\n") }]);
        }
        detail
    }
}
