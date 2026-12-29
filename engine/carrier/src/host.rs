//! What a data source asks of its host while it answers a query: kept secrets.
use exact_data_seam::{grants, Answer, DataError, DataSource, Store, StoreWrite, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a source needs from its host to go on with a query.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Need {
    /// The values of these kept secrets. A name without a value is left out of the reply.
    Read(Vec<String>),
    /// Keep each value in order, or forget the secret for `None`.
    Keep(Vec<(String, Option<String>)>),
}

impl Need {
    /// Whether `grants`, a line for each thing the host may serve, covers this need.
    pub fn within(&self, grants: &str) -> Result<(), String> {
        let granted = |name: &str| {
            let mut lines = grants.lines().map(str::split_whitespace);
            lines.any(|line| line.eq(["secret.keep", name]))
        };
        let mut names: Box<dyn Iterator<Item = &String>> = match self {
            Self::Read(names) => Box::new(names.iter()),
            Self::Keep(writes) => Box::new(writes.iter().map(|(name, _)| name)),
        };
        match names.find(|name| !granted(name)) {
            Some(name) => Err(not_granted(name)),
            None => Ok(()),
        }
    }
}

fn not_granted(name: &str) -> String {
    format!("secret {name} is not granted")
}

/// The host's reply to a [`Need`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Given {
    Secrets(BTreeMap<String, String>),
    Kept,
    /// Nobody waits for the query any more. The source hears nothing and keeps nothing.
    Dropped,
    Refused(String),
}

/// Serves the needs of the query that a source is answering. The host gives [`Given::Dropped`]
/// once the session no longer waits for that query, before the work and after it.
pub trait SourceHost {
    fn give(&mut self, need: Need) -> Given;
}

/// `host`, for as long as `waits` says that the session waits for the query. The session can stop
/// waiting while the host works, so this asks again after it.
pub struct While<'a>(pub &'a mut dyn SourceHost, pub &'a dyn Fn() -> bool);

impl SourceHost for While<'_> {
    fn give(&mut self, need: Need) -> Given {
        let Self(host, waits) = self;
        let given = waits().then(|| host.give(need));
        given.filter(|_| waits()).unwrap_or(Given::Dropped)
    }
}

/// A host that keeps no secrets.
pub struct Nothing;

impl SourceHost for Nothing {
    fn give(&mut self, _: Need) -> Given {
        Given::Refused(
            "this host keeps no secrets for a Rust data source; use `exact test`, or a Linux, iOS or macOS build of the app".into(),
        )
    }
}

const NO_REQUEST: &str = "a live query answers now; declare an HTTP resource to send this request";

fn refused(why: impl Into<String>) -> DataError {
    DataError::Unavailable(why.into())
}

/// Ask `data` for one answer, serving its needs through `host`.
pub(crate) fn answer(
    data: &mut impl DataSource,
    source: &str,
    args: &[Value],
    host: &mut dyn SourceHost,
) -> Result<Value, DataError> {
    let mut store = opened(data.grants(), host)?;
    let answer = data.answer(&mut store, source, args);
    if let Some(name) = store.take_ungranted_read() {
        return Err(refused(not_granted(&name)));
    }
    let Answer::Now(value) = answer? else {
        return Err(refused(NO_REQUEST));
    };
    let kept: Vec<_> = store.take_writes().into_iter().map(written).collect();
    if !kept.is_empty() {
        match host.give(Need::Keep(kept)) {
            Given::Kept => {}
            other => return Err(ended(other)),
        }
    }
    Ok(value)
}

/// The store of a query, with the values that the host keeps for the granted names.
fn opened(grants: &str, host: &mut dyn SourceHost) -> Result<Store, DataError> {
    if grants.is_empty() {
        return Ok(Store::default());
    }
    let set = grants::parse(grants).map_err(|errors| refused(grants::refusal(&errors)))?;
    if let Some((name, _)) = set.presence().next() {
        return Err(refused(format!(
            "a Rust data source cannot lock secret {name} behind the person's presence; grant `secret.keep {name}` alone"
        )));
    }
    let names: Vec<_> = set.secrets().map(str::to_owned).collect();
    let values = match names.is_empty() {
        true => BTreeMap::new(),
        false => match host.give(Need::Read(names)) {
            Given::Secrets(values) => values,
            other => return Err(ended(other)),
        },
    };
    let values = values.into_iter().map(|(n, v)| (n, v.into_bytes()));
    Ok(Store::new(grants, values))
}

fn written(write: StoreWrite) -> (String, Option<String>) {
    let text = |bytes| String::from_utf8(bytes).expect("a secret is text");
    (write.name, write.value.map(text))
}

fn ended(given: Given) -> DataError {
    refused(match given {
        Given::Refused(why) => why,
        Given::Dropped => "the session no longer waits for this query".into(),
        _ => "the host gave another thing than the source needs".into(),
    })
}
