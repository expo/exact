//! An in-memory deployment for one test. The two drivers deliver the same frames. A connection
//! owns subscriptions and identity versions, while rows and mutation receipts survive a reconnect.
use base64::{engine::general_purpose::STANDARD, Engine};
use contract_syntax::Span;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

type Fields = Map<String, Value>;
type Request = (String, u64);

#[derive(Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Call {
    udf_path: String,
    args: [Fields; 1],
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
enum Edit {
    Add {
        query_id: u64,
        #[serde(flatten)]
        call: Call,
    },
    Remove {
        query_id: u64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
enum Frame {
    Connect {
        session_id: String,
    },
    Authenticate {
        base_version: u32,
        token_type: String,
        value: Option<String>,
    },
    ModifyQuerySet {
        base_version: u32,
        new_version: u32,
        modifications: Vec<Edit>,
    },
    Mutation {
        request_id: u64,
        #[serde(flatten)]
        call: Call,
    },
    Event,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    table: String,
    field: Option<String>,
    #[serde(default)]
    private: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Mutation {
    args: Option<Fields>,
    insert: Option<String>,
    set: Fields,
    result: Value,
    error: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Fixture {
    tables: BTreeMap<String, Vec<Fields>>,
    queries: BTreeMap<String, Query>,
    mutations: BTreeMap<String, Mutation>,
    tokens: BTreeMap<String, String>,
    drop_before: Option<String>,
    drop_after: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Change {
    mutation: Option<String>,
    args: Option<Fields>,
    identity: Option<String>,
    drop_before: Option<String>,
    drop_after: Option<String>,
    expire: Option<String>,
}

#[derive(Default)]
struct Client {
    session: Option<String>,
    token: Option<String>,
    identity: u32,
    query_set: u32,
    time: u64,
    queries: BTreeMap<u64, Subscription>,
}

struct Subscription {
    call: Call,
    last: Option<Vec<Value>>,
}

struct Cut {
    name: String,
    after: bool,
    at: Span,
    retry: Option<(Request, Call)>,
}

/// A missing frame means the connection dropped.
pub(super) type Delivery = (u64, Option<String>);

pub(super) struct Deployment {
    data: Fixture,
    clients: BTreeMap<u64, Client>,
    receipts: BTreeMap<Request, (Call, String)>,
    time: u64,
    cut: Option<Cut>,
    pub out: Vec<Delivery>,
}

fn stamp(time: u64) -> String {
    STANDARD.encode(time.to_le_bytes())
}

impl Client {
    fn version(&self) -> Value {
        json!({"ts":stamp(self.time),"querySet":self.query_set,"identity":self.identity})
    }
}

impl Deployment {
    pub fn new(json: &str, at: Span) -> Result<Self, String> {
        let mut data: Fixture = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let before = data.drop_before.take();
        let after = data.drop_after.take();
        let mut server = Self {
            data,
            clients: BTreeMap::new(),
            receipts: BTreeMap::new(),
            time: 0,
            cut: None,
            out: Vec::new(),
        };
        if before.is_some() || after.is_some() {
            server.drop_next(before, after, at)?;
        }
        Ok(server)
    }

    fn drop_next(
        &mut self,
        before: Option<String>,
        after: Option<String>,
        at: Span,
    ) -> Result<(), String> {
        let (name, after) = match (before, after) {
            (Some(name), None) => (name, false),
            (None, Some(name)) => (name, true),
            _ => return Err("Give either dropBefore or dropAfter and a mutation name".into()),
        };
        if let Some((_, why)) = self.unmet() {
            return Err(why);
        }
        if !self.data.mutations.contains_key(&name) {
            return Err(format!(
                "Declare {name:?} in mutations before dropping its connection"
            ));
        }
        self.cut = Some(Cut {
            name,
            after,
            at,
            retry: None,
        });
        Ok(())
    }

    pub fn unmet(&self) -> Option<(Span, String)> {
        let cut = self.cut.as_ref()?;
        let why = if cut.retry.is_some() {
            "was not retried with the same session and request ID. Advance the clock past the retry"
        } else {
            "was never sent. Trigger the write after arranging the drop"
        };
        Some((cut.at, format!("Convex mutation {:?} {why}", cut.name)))
    }

    pub fn change(&mut self, json: &str, at: Span) -> Result<(), String> {
        let c: Change = serde_json::from_str(json).map_err(|e| e.to_string())?;
        match (c.mutation, c.expire, c.drop_before, c.drop_after) {
            (Some(name), None, None, None) => {
                self.write(&name, c.args.unwrap_or_default(), c.identity)?
                    .map_err(|_| {
                        format!("Another client cannot run {name:?}, which is declared with error")
                    })?;
                self.broadcast()
            }
            _ if c.args.is_some() || c.identity.is_some() => {
                Err("Give args and identity with a mutation".into())
            }
            (None, Some(token), None, None) => {
                let mut expired = false;
                for (&id, client) in &self.clients {
                    if client.token.as_ref() == Some(&token) {
                        expired = true;
                        let error = json!({"type":"AuthError","error":"Convex token identity expired",
                            "baseVersion":client.identity, "authUpdateAttempted":false});
                        self.out.push((id, Some(error.to_string())));
                    }
                }
                if !expired {
                    return Err("Expire a token that a connected client is using".into());
                }
                self.data.tokens.remove(&token);
                Ok(())
            }
            (None, None, before, after) => self.drop_next(before, after, at),
            _ => Err("Give one Convex mutation, expire, dropBefore or dropAfter".into()),
        }
    }

    pub fn open(&mut self, id: u64) {
        self.clients.insert(id, Client::default());
    }

    pub fn connected(&self, id: u64) -> bool {
        self.clients.contains_key(&id)
    }

    pub fn close(&mut self, id: u64) {
        self.clients.remove(&id);
    }

    pub fn reset(&mut self) {
        self.clients.clear();
        self.out.clear();
    }

    pub fn send(&mut self, id: u64, text: &str) -> Result<(), String> {
        let frame: Frame =
            serde_json::from_str(text).map_err(|e| format!("Invalid Convex frame: {e}"))?;
        let client = self.clients.get_mut(&id).ok_or("Closed Convex socket")?;
        let start = client.version();
        let mut changes = Vec::new();
        match frame {
            Frame::Connect { session_id } if client.session.is_none() => {
                client.session = Some(session_id);
                return Ok(());
            }
            Frame::Connect { .. } => return Err("Send Connect just once per socket".into()),
            _ if client.session.is_none() => {
                return Err("Send Connect before other Convex frames".into())
            }
            Frame::Authenticate {
                base_version,
                token_type,
                value,
            } => {
                if client.identity != base_version {
                    return Err("Unexpected Convex identity version".into());
                }
                client.token = match (token_type.as_str(), value) {
                    ("None", _) => None,
                    ("User", Some(token)) if self.data.tokens.contains_key(&token) => Some(token),
                    _ => {
                        let error = json!({"type":"AuthError","error":"Token refused",
                            "baseVersion":base_version,"authUpdateAttempted":true});
                        self.out.push((id, Some(error.to_string())));
                        return Ok(());
                    }
                };
                client.identity += 1;
            }
            Frame::ModifyQuerySet {
                base_version,
                new_version,
                modifications,
            } => {
                if client.query_set != base_version || new_version <= base_version {
                    return Err("Unexpected Convex query set version".into());
                }
                for change in modifications {
                    match change {
                        Edit::Add { query_id, call } => {
                            client
                                .queries
                                .insert(query_id, Subscription { call, last: None });
                        }
                        Edit::Remove { query_id } => {
                            client.queries.remove(&query_id);
                            changes.push(json!({"type":"QueryRemoved","queryId":query_id}));
                        }
                    }
                }
                client.query_set = new_version;
            }
            // The client sends a write under way at expiry again after it renews the token.
            Frame::Mutation { .. }
                if client
                    .token
                    .as_ref()
                    .is_some_and(|t| !self.data.tokens.contains_key(t)) =>
            {
                return Ok(())
            }
            Frame::Mutation { request_id, call } => return self.mutation(id, request_id, call),
            Frame::Event => return Ok(()),
        }
        self.transition(id, start, changes)
    }

    fn mutation(&mut self, id: u64, request: u64, call: Call) -> Result<(), String> {
        let client = &self.clients[&id];
        let name = &call.udf_path;
        let key = (client.session.clone().ok_or("Missing session")?, request);
        let mut drop_after = false;
        if let Some(cut) = &mut self.cut {
            match &cut.retry {
                Some((expected, original)) if expected == &key => {
                    if original != &call {
                        return Err(
                            "The retried Convex mutation changed its name or arguments".into()
                        );
                    }
                    self.cut = None;
                }
                None if &cut.name == name => {
                    cut.retry = Some((key.clone(), call.clone()));
                    if !cut.after {
                        self.close(id);
                        self.out.push((id, None));
                        return Ok(());
                    }
                    drop_after = true;
                }
                _ => {}
            }
        }
        if let Some((original, reply)) = self.receipts.get(&key) {
            if original != &call {
                return Err(
                    "The client reused a Convex request ID for a different mutation".into(),
                );
            }
            self.out.push((id, Some(reply.clone())));
            return self.transition(id, client.version(), Vec::new());
        }
        let user = client
            .token
            .as_ref()
            .and_then(|t| self.data.tokens.get(t))
            .cloned();
        let result = self.write(name, call.args[0].clone(), user)?;
        let success = result.is_ok();
        let mut reply = json!({"type":"MutationResponse","requestId":request,
            "success":success,"result":result.unwrap_or_else(Value::String),"logLines":[]});
        if success {
            reply["ts"] = json!(stamp(self.time + 1));
        }
        let reply = reply.to_string();
        self.receipts.insert(key, (call, reply.clone()));
        if drop_after {
            self.close(id);
            self.out.push((id, None));
        } else {
            self.out.push((id, Some(reply)));
        }
        if success {
            self.broadcast()?;
        }
        Ok(())
    }

    // A mismatched fixture fails the test. A refused mutation reaches the app as an error.
    fn write(
        &mut self,
        name: &str,
        mut args: Fields,
        user: Option<String>,
    ) -> Result<Result<Value, String>, String> {
        let rule = self
            .data
            .mutations
            .get(name)
            .ok_or_else(|| format!("Declare {name:?} in mutations"))?;
        if rule.args.as_ref().is_some_and(|expected| *expected != args) {
            return Err(format!(
                "The arguments of {name:?} differ from args in the test"
            ));
        }
        if let Some(message) = &rule.error {
            return Ok(Err(message.clone()));
        }
        if let Some(table) = &rule.insert {
            args.extend(rule.set.clone());
            if let Some(user) = user {
                args.insert("owner".into(), Value::String(user));
            }
            self.data
                .tables
                .entry(table.clone())
                .or_default()
                .push(args);
        }
        Ok(Ok(rule.result.clone()))
    }

    fn broadcast(&mut self) -> Result<(), String> {
        for id in self.clients.keys().copied().collect::<Vec<_>>() {
            self.transition(id, self.clients[&id].version(), Vec::new())?;
        }
        Ok(())
    }

    fn transition(&mut self, id: u64, start: Value, mut changes: Vec<Value>) -> Result<(), String> {
        let client = self.clients.get_mut(&id).unwrap();
        let user = client.token.as_ref().and_then(|t| self.data.tokens.get(t));
        for (&key, subscription) in &mut client.queries {
            let call = &subscription.call;
            let name = &call.udf_path;
            let args = &call.args[0];
            let q = self
                .data
                .queries
                .get(name)
                .ok_or_else(|| format!("Declare {name:?} in queries"))?;
            let rows = self.data.tables.get(&q.table).into_iter().flatten();
            let rows = rows
                .filter(|row| {
                    !q.private
                        || user.is_some_and(|u| {
                            row.get("owner").and_then(Value::as_str) == Some(u.as_str())
                        })
                })
                .filter(|row| args.iter().all(|(k, v)| row.get(k) == Some(v)));
            let mut values = Vec::new();
            for row in rows {
                let value = match &q.field {
                    None => Value::Object(row.clone()),
                    Some(field) => row
                        .get(field)
                        .ok_or_else(|| format!("Missing field {field:?} for {name:?}"))?
                        .clone(),
                };
                values.push(value);
            }
            if subscription.last.as_ref() != Some(&values) {
                changes.push(json!({"type":"QueryUpdated","queryId":key,"value":values,"logLines":[],"journal":null}));
                subscription.last = Some(values);
            }
        }
        self.time += 1;
        client.time = self.time;
        let frame = json!({"type":"Transition","startVersion":start,"endVersion":client.version(),"modifications":changes});
        self.out.push((id, Some(frame.to_string())));
        Ok(())
    }
}

#[test]
fn a_dropped_request_needs_the_original_session_number_and_arguments() {
    let at = Span::point(3, 2);
    let mut server = Deployment::new(
        r#"{"mutations":{"todos:add":{"insert":"todos"}},"dropBefore":"todos:add"}"#,
        at,
    )
    .unwrap();
    let connect = |session| json!({"type":"Connect","sessionId":session}).to_string();
    let add = |id, text| {
        json!({"type":"Mutation","requestId":id,"udfPath":"todos:add","args":[{"text":text}]})
            .to_string()
    };
    assert!(server.unmet().unwrap().1.contains("never sent"));
    server.open(1);
    server.send(1, &connect("a")).unwrap();
    server.send(1, &add(0, "Milk")).unwrap();
    assert!(server.data.tables.is_empty());
    for (id, session, request) in [(2, "b", 0), (3, "a", 1)] {
        server.open(id);
        server.send(id, &connect(session)).unwrap();
        server.send(id, &add(request, "Milk")).unwrap();
        assert_eq!(server.unmet().unwrap().0, at);
    }
    assert!(server
        .send(3, &add(0, "Tea"))
        .unwrap_err()
        .contains("arguments"));
    server.send(3, &add(0, "Milk")).unwrap();
    assert!(server.unmet().is_none());
    assert_eq!(server.data.tables["todos"].len(), 3);
}

#[cfg(test)]
fn connected(fixture: Value, tokens: &[&str]) -> Deployment {
    let mut server = Deployment::new(&fixture.to_string(), Span::point(1, 1)).unwrap();
    for (id, token) in (1..).zip(tokens) {
        server.open(id);
        for frame in [
            json!({"type":"Connect","sessionId":id.to_string()}),
            json!({"type":"Authenticate","baseVersion":0,"tokenType":"User","value":token}),
        ] {
            server.send(id, &frame.to_string()).unwrap();
        }
    }
    server.out.clear();
    server
}

#[test]
fn a_retry_under_another_name_is_refused() {
    let mut server = connected(
        json!({"tokens":{"t":"one"}, "dropBefore":"add",
            "mutations":{"add":{"insert":"rows"},"other":{"insert":"rows"}}}),
        &["t", "t"],
    );
    let write = |name| json!({"type":"Mutation","requestId":0,"udfPath":name,"args":[{}]});
    server.send(1, &write("add").to_string()).unwrap();
    server.open(3);
    server
        .send(3, r#"{"type":"Connect","sessionId":"1"}"#)
        .unwrap();
    let why = server.send(3, &write("other").to_string()).unwrap_err();
    assert!(why.contains("name or arguments"), "{why}");
    assert!(server.data.tables.is_empty());
}

#[test]
fn a_write_under_way_when_its_token_expires_waits_for_the_next_sign_in() {
    let mut server = connected(
        json!({"tokens":{"old":"one","new":"one"},"mutations":{"add":{"insert":"rows"}}}),
        &["old", "old"],
    );
    server
        .change(r#"{"expire":"old"}"#, Span::point(2, 1))
        .unwrap();
    let write = r#"{"type":"Mutation","requestId":0,"udfPath":"add","args":[{}]}"#;
    server.send(2, write).unwrap();
    assert!(server.data.tables.is_empty());
    let renew = json!({"type":"Authenticate","baseVersion":1,"tokenType":"User","value":"new"});
    server.send(2, &renew.to_string()).unwrap();
    server.send(2, write).unwrap();
    assert_eq!(server.data.tables["rows"][0]["owner"], "one");
}

#[test]
fn another_client_cannot_run_a_refused_mutation() {
    let mut server = connected(
        json!({"mutations":{"add":{"error":"Row limit reached"}}}),
        &[],
    );
    let why = server
        .change(r#"{"mutation":"add"}"#, Span::point(2, 1))
        .unwrap_err();
    assert!(why.contains("declared with error"), "{why}");
}
