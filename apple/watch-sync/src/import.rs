//! The watch host performs an import under one writer lease and stops at the
//! first failure. The Keychain and the import metadata share no transaction.
//! Readers refuse the store while a journal is pending or if the generation
//! changes during a read.
//!
//! Only a missing item means absent metadata. A failed read or invalid record
//! must stop the operation, including before first unlock (LLP 1172.009.000 D4).
use serde_json::{json, Value};

/// How many replaced phones' identities are remembered.
pub const RETIRED: usize = 32;

/// The last finished import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Record {
    pub sender: String,
    pub revision: u64,
    /// Sorted names that a later import or retirement may delete.
    pub names: Vec<String>,
    /// Recently replaced phones, oldest first. Ignore their delayed snapshots.
    pub retired: Vec<String>,
}

/// An import that began. A retirement names no sender.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Journal {
    pub sender: Option<String>,
    pub revision: u64,
    /// Every name the import writes or deletes, sorted.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Meta {
    pub received: Option<Record>,
    pub journal: Option<Journal>,
}

/// A complete snapshot validated for this pairing. The host checks the sender,
/// positive revision and selected grants before offering it to the importer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Incoming {
    pub sender: String,
    pub revision: u64,
    /// The names it carries that this binary selects, sorted.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Journal(Journal),
    /// Expire what other processes cached from the store (complication timelines).
    Invalidate,
    /// Write the snapshot's value for this name or delete it if absent.
    Write(String),
    /// Delete a name an earlier import wrote and this one does not carry.
    Delete(String),
    Record(Record),
    Generation,
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nothing to write, and no import is unfinished.
    Current,
    /// An unfinished import stays owed, and this snapshot cannot finish it.
    Blocked,
    Import(Vec<Step>),
}

/// Expire cached values before the first write so readers cannot serve the old
/// account. Expire them again before clearing the journal so nothing cached
/// during the import outlives it.
fn steps(journal: Journal, values: Vec<Step>, record: Option<Record>) -> Vec<Step> {
    let mut steps = vec![Step::Journal(journal), Step::Invalidate];
    steps.extend(values);
    steps.extend(record.map(Step::Record));
    steps.extend([Step::Generation, Step::Invalidate, Step::Clear]);
    steps
}

fn merged(left: &[String], right: &[String]) -> Vec<String> {
    let mut names: Vec<String> = left.iter().chain(right).cloned().collect();
    names.sort();
    names.dedup();
    names
}

impl Meta {
    fn known(&self) -> Vec<String> {
        merged(
            self.received.as_ref().map_or(&[], |r| &r.names),
            self.journal.as_ref().map_or(&[], |j| &j.names),
        )
    }
}

/// Only a finished store answers `Current`. A pending journal requires an
/// import that finishes it or a refusal.
pub fn decide(meta: &Meta, incoming: &Incoming) -> Decision {
    let old = meta.received.as_ref();
    let journal = meta.journal.as_ref();
    let unfinished = if journal.is_some() {
        Decision::Blocked
    } else {
        Decision::Current
    };
    if journal.is_some_and(|j| {
        j.sender.as_deref() == Some(&incoming.sender) && j.revision > incoming.revision
    }) {
        return Decision::Blocked;
    }
    if old.is_some_and(|r| r.retired.contains(&incoming.sender)) {
        return unfinished;
    }
    if let Some(r) = old.filter(|r| r.sender == incoming.sender) {
        // A new binary can select different names in the same sealed snapshot.
        if r.revision > incoming.revision
            || (journal.is_none() && r.revision == incoming.revision && r.names == incoming.names)
        {
            return unfinished;
        }
    }
    let known = meta.known();
    let mut values: Vec<Step> = incoming.names.iter().cloned().map(Step::Write).collect();
    values.extend(
        known
            .iter()
            .filter(|n| !incoming.names.contains(n))
            .cloned()
            .map(Step::Delete),
    );
    let mut retired = old.map(|r| r.retired.clone()).unwrap_or_default();
    if let Some(previous) = old.filter(|r| r.sender != incoming.sender) {
        if retired.len() >= RETIRED {
            retired.remove(0);
        }
        retired.push(previous.sender.clone());
    }
    Decision::Import(steps(
        Journal {
            sender: Some(incoming.sender.clone()),
            revision: incoming.revision,
            names: merged(&incoming.names, &known),
        },
        values,
        Some(Record {
            sender: incoming.sender.clone(),
            revision: incoming.revision,
            names: incoming.names.clone(),
            retired,
        }),
    ))
}

/// Delete replicas this binary no longer selects. A pending deletion can finish
/// locally unless a name it may already have deleted is selected again.
pub fn retire(meta: &Meta, allowed: &[String]) -> Decision {
    if !allowed.is_empty()
        && meta.journal.as_ref().is_some_and(|j| {
            j.sender.is_some() || j.names.iter().any(|name| allowed.contains(name))
        })
    {
        return Decision::Blocked;
    }
    let removed: Vec<_> = meta
        .known()
        .into_iter()
        .filter(|n| !allowed.contains(n))
        .collect();
    if removed.is_empty() && meta.journal.is_none() {
        return Decision::Current;
    }
    let record = meta.received.clone().map(|mut r| {
        r.names.retain(|n| allowed.contains(n));
        r
    });
    Decision::Import(steps(
        Journal {
            sender: None,
            revision: 0,
            names: removed.clone(),
        },
        removed.into_iter().map(Step::Delete).collect(),
        record,
    ))
}

/// What a reader samples before its first read and after its last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub journal: bool,
    pub generation: u64,
}

/// Whether values read between two marks are one finished import's. An import
/// that starts and finishes between two reads leaves both journals clear, so the
/// generation is compared too.
pub fn coherent(before: Option<&Mark>, after: Option<&Mark>) -> bool {
    matches!((before, after), (Some(a), Some(b)) if !a.journal && !b.journal && a.generation == b.generation)
}

/// The phone's identity and the last revision it spent.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sent {
    pub sender: String,
    pub revision: u64,
}

/// The identity and revision the next snapshot carries. Nothing is spent yet.
pub fn candidate(sent: Option<&Sent>, proposed: &str) -> Option<Sent> {
    Some(Sent {
        sender: identity(sent.map_or(proposed, |s| &s.sender)).ok()?,
        revision: sent.map_or(0, |s| s.revision).checked_add(1)?,
    })
}

/// Spend `next` when it is still the candidate: the snapshot it numbers fits
/// the transport and is about to be handed over.
pub fn reserve(sent: Option<&Sent>, next: &Sent) -> Option<Sent> {
    (candidate(sent, &next.sender).as_ref() == Some(next)).then(|| next.clone())
}

/// Only the last reservation can be returned, and only on a definite refusal.
pub fn release(sent: &Sent, refused: &Sent) -> Option<Sent> {
    (sent == refused && sent.revision > 0).then(|| Sent {
        sender: sent.sender.clone(),
        revision: sent.revision - 1,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidMetadata;

fn identity(sender: &str) -> Result<String, InvalidMetadata> {
    (1..=64)
        .contains(&sender.len())
        .then(|| sender.to_owned())
        .ok_or(InvalidMetadata)
}

fn names(value: &Value) -> Result<Vec<String>, InvalidMetadata> {
    let mut names = Vec::new();
    for item in value.as_array().ok_or(InvalidMetadata)? {
        let name = item.as_str().ok_or(InvalidMetadata)?;
        if !exact_grants::valid_name(name) || name.starts_with(exact_grants::PRESENCE_PREFIX) {
            return Err(InvalidMetadata);
        }
        names.push(name.to_owned());
    }
    names.sort();
    names.dedup();
    Ok(names)
}

impl Record {
    pub fn read(value: &Value) -> Result<Self, InvalidMetadata> {
        let sent = Sent::read(value)?;
        let previous = value["retired"].as_array().ok_or(InvalidMetadata)?;
        if sent.revision == 0 || previous.len() > RETIRED {
            return Err(InvalidMetadata);
        }
        let mut retired = Vec::new();
        for item in previous {
            let sender = identity(item.as_str().ok_or(InvalidMetadata)?)?;
            if sender == sent.sender || retired.contains(&sender) {
                return Err(InvalidMetadata);
            }
            retired.push(sender);
        }
        Ok(Self {
            sender: sent.sender,
            revision: sent.revision,
            names: names(&value["names"])?,
            retired,
        })
    }

    pub fn json(&self) -> Value {
        json!({"sender": self.sender, "revision": self.revision, "names": self.names, "retired": self.retired})
    }
}

impl Journal {
    pub fn read(value: &Value) -> Result<Self, InvalidMetadata> {
        let revision = value["revision"].as_u64().ok_or(InvalidMetadata)?;
        let sender = match (value.get("sender"), revision) {
            (Some(Value::Null), 0) => None,
            (Some(Value::String(s)), 1..) => Some(identity(s)?),
            _ => return Err(InvalidMetadata),
        };
        Ok(Self {
            sender,
            revision,
            names: names(&value["names"])?,
        })
    }

    pub fn json(&self) -> Value {
        json!({"sender": self.sender, "revision": self.revision, "names": self.names})
    }
}

impl Sent {
    pub fn read(value: &Value) -> Result<Self, InvalidMetadata> {
        Ok(Self {
            sender: identity(value["sender"].as_str().ok_or(InvalidMetadata)?)?,
            revision: value["revision"].as_u64().ok_or(InvalidMetadata)?,
        })
    }

    pub fn json(&self) -> Value {
        json!({"sender": self.sender, "revision": self.revision})
    }
}
