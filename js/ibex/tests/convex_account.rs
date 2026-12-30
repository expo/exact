//! The guide's Convex account (docs/site/pages/typescript.md) in an actor. The test is the host
//! and a deployment. It uses the bytecode from the TypeScript compiler's
//! `convex_account_bytecode` test.
use exact_engine_api::Reply;
use exact_js_api::{CompiledModule, EngineConfig, ExecutionMode};
use exact_js_ibex::actor::sockets::{SocketEvent, SocketMessage, SocketRequest};
use exact_js_ibex::actor::ActorRead;
use exact_js_ibex::{IbexActorRuntime as Actor, IbexAppCarrier as Carrier};
use exact_plan::{builder::PlanBuilder, TypeKind, Value};
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

/// The default of `@convex-dev/auth`.
const TOKEN_SECONDS: u64 = 60;
/// The refresh comes ten seconds before the token expires.
const REFRESH_MS: f64 = 50_000.;

#[derive(Default)]
struct Connection {
    heard: Vec<Json>,
    query_set: u64,
    identity: u64,
    ts: u64,
    signed_in: bool,
    closed: bool,
}

impl Connection {
    fn tokens(&self) -> Vec<&str> {
        let auth = self.heard.iter().filter(|m| m["type"] == "Authenticate");
        auth.filter_map(|m| m["value"].as_str()).collect()
    }

    fn count(&self, kind: &str) -> usize {
        self.heard.iter().filter(|m| m["type"] == kind).count()
    }
}

struct World {
    actor: Actor,
    app: Carrier,
    now: f64,
    connections: BTreeMap<u64, Connection>,
    issued: Vec<String>,
    refuses: bool,
    session_ended: bool,
    rows: Vec<&'static str>,
    /// The values that the app received, as text.
    seen: Vec<String>,
}

fn message(value: &Json) -> SocketEvent {
    SocketEvent::Message(SocketMessage::Text(value.to_string()))
}

fn stamp(ts: u64) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.encode(ts.to_le_bytes())
}

impl World {
    fn new() -> Self {
        let bytes = std::fs::read(std::env::var_os("CONVEX_ACCOUNT").unwrap()).unwrap();
        assert!(bytes.starts_with(CompiledModule::ACTOR_PROFILE));
        let mut plan = PlanBuilder::new(0, 0);
        let text = plan.primitive(TypeKind::String);
        let bool = plan.primitive(TypeKind::Bool);
        let rows = plan.list(text);
        let fields = [("signedIn", bool), ("refused", text), ("closed", text)];
        let account = plan.record("Account", &fields);
        plan.source("account", &[], account);
        plan.source("messages", &[text], rows);
        plan.source("signIn", &[text, text], text);
        plan.source("signOut", &[], text);
        let config = EngineConfig::default();
        let app = Carrier::from_plan(plan.finish().unwrap(), bytes, config.clone()).unwrap();
        let actor = Actor::new(config, 1, ExecutionMode::StatefulActor, []).unwrap();
        Self {
            actor,
            app,
            now: 0.,
            connections: BTreeMap::new(),
            issued: Vec::new(),
            refuses: false,
            session_ended: false,
            rows: vec!["one"],
            seen: Vec::new(),
        }
    }

    fn start(&mut self, name: &str, args: &[&str]) {
        let args = Value::list(args.iter().map(|&arg| Value::str(arg)).collect()).to_bytes();
        let instance = self.actor.instance();
        (self
            .actor
            .start_local_call(&instance, &self.app, name, &args))
        .unwrap();
        self.settle();
    }

    /// Play the deployment, deliver what is due and pull the iterators until nothing moves.
    fn settle(&mut self) {
        loop {
            let requests = self.actor.take_sockets();
            let mut moved = !requests.is_empty();
            for (id, request) in requests {
                self.serve(id, request);
            }
            self.actor.drive_timers(self.now);
            while self.actor.run_timer().is_some() {
                moved = true;
            }
            for (ticket, read) in self.actor.take_reads() {
                moved = true;
                match read {
                    ActorRead::Open => {}
                    ActorRead::Value(bytes) => {
                        (self.seen).push(format!("{:?}", Value::from_bytes(&bytes).unwrap()));
                    }
                    ActorRead::End => continue,
                }
                self.actor.resume_read(&ticket, false);
            }
            for (_, reply) in self.actor.take_replies() {
                moved = true;
                self.seen.push(match reply {
                    Reply::Called(Ok(bytes)) => format!("{:?}", Value::from_bytes(&bytes)),
                    other => format!("{other:?}"),
                });
            }
            if !moved {
                return;
            }
        }
    }

    fn advance(&mut self, ms: f64) {
        let end = self.now + ms;
        while let Some(wait) = self.actor.next_timer_ms().filter(|w| self.now + w <= end) {
            self.now += wait;
            self.settle();
        }
        self.now = end;
        self.settle();
    }

    fn serve(&mut self, id: u64, request: SocketRequest) {
        match request {
            SocketRequest::Open { url, .. } => {
                assert_eq!(url, "wss://a.example.test/api/1.51.0/sync");
                self.connections.insert(id, Connection::default());
                (self.actor).hear_socket(id, SocketEvent::Open(String::new()));
            }
            SocketRequest::Close { code, .. } => self.close(id, code, ""),
            SocketRequest::Send(SocketMessage::Text(text)) => {
                self.answer(id, serde_json::from_str(&text).unwrap());
            }
            SocketRequest::Send(other) => panic!("{other:?}"),
        }
    }

    fn close(&mut self, id: u64, code: u16, reason: &str) {
        self.connections.get_mut(&id).unwrap().closed = true;
        let reason = reason.into();
        (self.actor).hear_socket(id, SocketEvent::Closed { code, reason });
    }

    fn answer(&mut self, id: u64, m: Json) {
        let c = self.connections.get_mut(&id).unwrap();
        c.heard.push(m.clone());
        match m["type"].as_str().unwrap() {
            "Connect" => {}
            "Authenticate" => {
                let base = m["baseVersion"].as_u64().unwrap();
                let known = (self.issued.iter()).any(|token| m["value"] == token.as_str());
                if self.refuses || !known {
                    let refusal = json!({"type":"AuthError","error":"No provider matches","baseVersion":base,"authUpdateAttempted":true});
                    self.actor.hear_socket(id, message(&refusal));
                    return;
                }
                c.signed_in = true;
                self.transition(id, None, Some(base + 1));
            }
            "ModifyQuerySet" => {
                let version = m["newVersion"].as_u64();
                self.transition(id, version, None);
            }
            "Mutation" => {
                let args = &m["args"][0];
                let result = match m["udfPath"].as_str().unwrap() {
                    "auth:signInWithUsernamePassword" if args["password"] != "a long password" => {
                        json!({"status":"error","userError":{"error":"INVALID_CREDENTIALS"}})
                    }
                    "auth:signInWithUsernamePassword" => {
                        json!({"status":"complete","tokens":self.issue()})
                    }
                    "auth:refreshSession" if self.session_ended => json!({"kind":"noSession"}),
                    "auth:refreshSession" => json!({"kind":"rotated","tokens":self.issue()}),
                    "auth:signOut" => {
                        self.session_ended = true;
                        Json::Null
                    }
                    other => panic!("{other}"),
                };
                let ts = self.connections[&id].ts + 1;
                let reply = json!({"type":"MutationResponse","requestId":m["requestId"],"success":true,"result":result,"ts":stamp(ts),"logLines":[]});
                self.actor.hear_socket(id, message(&reply));
                self.transition(id, None, None);
            }
            other => panic!("{other}"),
        }
    }

    fn issue(&mut self) -> Json {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        let n = self.issued.len();
        let part = |value: Json| URL_SAFE_NO_PAD.encode(value.to_string());
        let claims = json!({"sub":"kit","iat":1000,"exp":1000 + TOKEN_SECONDS,"n":n});
        let token = format!(
            "{}.{}.SIGNATURE{n}",
            part(json!({"alg":"none"})),
            part(claims)
        );
        self.issued.push(token.clone());
        json!({"accessToken": token, "refreshToken": format!("REFRESH{n}"), "refreshTokenExpiresAt": 0, "userId": "kit"})
    }

    fn transition(&mut self, id: u64, query_set: Option<u64>, identity: Option<u64>) {
        let c = self.connections.get_mut(&id).unwrap();
        let version =
            |c: &Connection| json!({"querySet":c.query_set,"identity":c.identity,"ts":stamp(c.ts)});
        let start = version(c);
        c.query_set = query_set.unwrap_or(c.query_set);
        c.identity = identity.unwrap_or(c.identity);
        c.ts += 1;
        let queries = (c.heard.iter())
            .filter_map(|m| m["modifications"].as_array())
            .flatten()
            .filter(|change| change["type"] == "Add" && c.signed_in)
            .map(|change| json!({"type":"QueryUpdated","queryId":change["queryId"],"value":self.rows,"logLines":[],"journal":null}))
            .collect::<Vec<_>>();
        let update = json!({"type":"Transition","startVersion":start,"endVersion":version(c),"modifications":queries});
        self.actor.hear_socket(id, message(&update));
    }

    fn live(&self) -> Vec<u64> {
        let open = self.connections.iter().filter(|(_, c)| !c.closed);
        open.map(|(&id, _)| id).collect()
    }

    fn sign_in(&mut self) -> u64 {
        self.start("signIn", &["kit", "a long password"]);
        let [id] = self.live().try_into().unwrap();
        id
    }

    /// Whether the app received a value with this text since the last question.
    fn saw(&mut self, text: &str) -> bool {
        self.settle();
        let seen = std::mem::take(&mut self.seen).join("\n");
        for token in &self.issued {
            assert!(!seen.contains(token.as_str()), "{seen}");
        }
        assert!(!seen.contains("REFRESH"), "{seen}");
        seen.contains(text)
    }
}

#[test]
#[ignore = "needs the guide's account at CONVEX_ACCOUNT"]
fn a_convex_account_replaces_its_token_and_ends() {
    let mut w = World::new();
    w.start("account", &[]);
    assert!(w.connections.is_empty());
    let id = w.sign_in();
    assert!(w.saw("Bool(true)"));
    let c = &w.connections[&id];
    assert_eq!(c.heard[0]["type"], "Connect");
    assert_eq!(c.tokens(), [&w.issued[0]]);
    w.start("messages", &["general"]);
    assert!(w.saw("one"));

    w.advance(REFRESH_MS - 1.);
    assert_eq!(w.issued.len(), 1);
    w.advance(1.);
    assert_eq!(w.live(), [id]);
    let c = &w.connections[&id];
    assert_eq!(c.tokens(), [&w.issued[0], &w.issued[1]]);
    let subscriptions = c.count("ModifyQuerySet");
    w.saw("");
    w.rows.push("two");
    w.transition(id, None, None);
    assert!(w.saw("two"));
    assert_eq!(w.connections[&id].count("ModifyQuerySet"), subscriptions);

    // The next connection carries the newest token, and the reason goes away.
    w.close(id, 1012, "Service restart");
    assert!(w.saw("Service restart"));
    w.advance(2000.);
    let [next] = w.live().try_into().unwrap();
    assert_eq!(w.connections[&next].tokens(), [&w.issued[1]]);
    assert!(w.saw("two"));
    w.close(next, 1006, "");
    assert!(w.saw("The connection ended (1006)"));
    w.advance(5000.);

    w.start("signOut", &[]);
    assert!(w.session_ended);
    assert!(w.saw("Bool(false)"));
    assert!(w.live().is_empty());
    let connections = w.connections.len();
    w.advance(REFRESH_MS * 2.);
    assert_eq!(w.connections.len(), connections);
    assert_eq!(w.actor.take_diagnostics(), []);
}

#[test]
#[ignore = "needs the guide's account at CONVEX_ACCOUNT"]
fn a_convex_account_says_why_nobody_is_signed_in() {
    let mut w = World::new();
    w.start("account", &[]);
    w.start("signIn", &["kit", "wrong"]);
    assert!(w.saw("Check the name and the password."));
    assert!(w.live().is_empty());

    w.refuses = true;
    w.start("signIn", &["kit", "a long password"]);
    assert!(w.saw("Convex refused this sign-in."));
    assert!(w.live().is_empty());
    // The first token and three new ones.
    assert_eq!(w.issued.len(), 4);

    w.refuses = false;
    w.sign_in();
    assert!(w.saw("Bool(true)"));
    w.session_ended = true;
    w.advance(REFRESH_MS);
    assert!(w.saw("The sign-in ended. Sign in again."));
    assert!(w.live().is_empty());
    assert_eq!(w.actor.take_diagnostics(), []);
}
