//! Session authority tests: hierarchical budgets, epoch leases, revocation, and denial sinks.
use exact_grants::policy::{AppGrantPolicy, ModuleGraphInput, ResolvedPolicy};
use exact_grants::{HttpMethod, Operation, Origin};
use exact_service_authority::{BudgetDebit, CapSecSession, DenialReason, DenialRecord, DenialSink};
use std::sync::{Arc, Mutex};

const POLICY_JSON: &str = r#"{
    "version": 1,
    "app": [
        {
            "cap": "net.fetch",
            "target": { "kind": "origin", "origin": "https://api.example.com" },
            "methods": ["GET", "POST"]
        },
        {
            "cap": "net.fetch",
            "target": { "kind": "origin", "origin": "https://cdn.example.com" },
            "methods": ["GET"]
        }
    ],
    "packages": {
        "sdk-a@1.0.0": {
            "allowImporters": ["app"],
            "grants": [
                {
                    "cap": "net.fetch",
                    "target": { "kind": "origin", "origin": "https://api.example.com" },
                    "methods": ["GET"]
                }
            ],
            "limits": {
                "net.fetch": { "maxCalls": 3, "maxResponseBytes": 64, "maxConcurrent": 1 }
            }
        },
        "sdk-b@1.0.0": {
            "allowImporters": ["app"],
            "grants": [
                {
                    "cap": "net.fetch",
                    "target": { "kind": "origin", "origin": "https://api.example.com" },
                    "methods": ["GET"]
                }
            ],
            "limits": {
                "net.fetch": { "maxCalls": 3, "maxResponseBytes": 64, "maxConcurrent": 2 }
            }
        }
    },
    "limits": {
        "net.fetch": { "maxCalls": 4, "maxResponseBytes": 128, "maxConcurrent": 2 }
    }
}"#;

fn build_resolved_policy() -> Arc<ResolvedPolicy> {
    let policy = AppGrantPolicy::parse_json(POLICY_JSON).expect("valid policy");
    let mut graph = ModuleGraphInput::default();
    graph
        .packages
        .insert("sdk-a@1.0.0".into(), "sha256-a".into());
    graph
        .packages
        .insert("sdk-b@1.0.0".into(), "sha256-b".into());
    graph.edges.insert(
        "app".into(),
        ["sdk-a@1.0.0".into(), "sdk-b@1.0.0".into()]
            .into_iter()
            .collect(),
    );
    Arc::new(policy.resolve(&graph).expect("resolves cleanly"))
}

#[test]
fn hierarchical_budgets_and_session_epoch_leases_across_turn_and_session_resets() {
    let policy = build_resolved_policy();
    let session = CapSecSession::new(policy);
    let op = Operation::FetchMethod {
        origin: Origin::new("https", "api.example.com", 443),
        method: HttpMethod::Get,
    };

    // App maxCalls = 4; sdk-a maxCalls = 3; sdk-b maxCalls = 3.
    // 2 calls from sdk-a + 2 calls from sdk-b hit the shared app ceiling of 4.
    for _ in 0..2 {
        drop(
            session
                .authorize_op("sdk-a@1.0.0", &op, BudgetDebit::one_call())
                .unwrap(),
        );
    }
    for _ in 0..2 {
        drop(
            session
                .authorize_op("sdk-b@1.0.0", &op, BudgetDebit::one_call())
                .unwrap(),
        );
    }
    let exhausted = session
        .authorize_op("sdk-b@1.0.0", &op, BudgetDebit::one_call())
        .err()
        .expect("5th aggregate call must hit parent app maxCalls=4");
    assert_eq!(exhausted.reason, DenialReason::BudgetExhausted);

    // Hold an in-flight lease on sdk-a (maxConcurrent=1) across reset_turn().
    session.reset_turn();
    let held_lease = session
        .authorize_op("sdk-a@1.0.0", &op, BudgetDebit::one_call())
        .unwrap();
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 1);

    // reset_turn() resets calls, but preserves active in_flight concurrency counts.
    session.reset_turn();
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 1);
    let blocked_conc = session
        .authorize_op("sdk-a@1.0.0", &op, BudgetDebit::one_call())
        .err()
        .expect("active in_flight lease must still block maxConcurrent=1 after reset_turn");
    assert_eq!(blocked_conc.reason, DenialReason::BudgetExhausted);

    // reset_session() bumps session_epoch and clears in_flight.
    let new_epoch = session.reset_session();
    assert!(new_epoch > held_lease.session_epoch());
    let new_lease = session
        .authorize_op("sdk-a@1.0.0", &op, BudgetDebit::one_call())
        .unwrap();
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 1);

    // Dropping the stale lease from epoch 1 is a no-op and does not decrement epoch 2's in_flight.
    drop(held_lease);
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 1);
    drop(new_lease);
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 0);

    // revoke() bumps epoch, clears live accounts, and refuses subsequent authorization and debits.
    let lease = session
        .authorize_op("sdk-a@1.0.0", &op, BudgetDebit::one_call())
        .unwrap();
    let revoked_epoch = session.revoke();
    assert!(revoked_epoch > new_epoch);
    assert_eq!(session.in_flight_count("sdk-a@1.0.0", "net.fetch"), 0);
    assert_eq!(
        session.debit_response_bytes(&lease, 0).unwrap_err().reason,
        DenialReason::Revoked
    );
    assert_eq!(
        session
            .authorize_op("app", &op, BudgetDebit::one_call())
            .err()
            .unwrap()
            .reason,
        DenialReason::Revoked
    );
}

#[test]
fn seeded_reentrant_denial_sink_never_deadlocks_and_third_party_denials_never_suggest_grants() {
    let policy = build_resolved_policy();
    let captured: Arc<Mutex<Vec<DenialRecord>>> = Arc::new(Mutex::new(Vec::new()));

    struct ReentrantSink {
        captured: Arc<Mutex<Vec<DenialRecord>>>,
        session_slot: Arc<Mutex<Option<CapSecSession>>>,
    }
    impl DenialSink for ReentrantSink {
        fn on_denial(&self, record: &DenialRecord) {
            self.captured.lock().unwrap().push(record.clone());
            // Re-enter `CapSecSession` lock inside `on_denial`: deadlocks immediately if
            // `authorize_op` failed to drop `Mutex<LiveSessionState>` before calling sink.
            if let Some(sess) = self.session_slot.lock().unwrap().as_ref() {
                let _ = sess.session_epoch();
                let _ = sess.turn_id();
            }
        }
    }

    let session_slot = Arc::new(Mutex::new(None));
    let sink = Arc::new(ReentrantSink {
        captured: captured.clone(),
        session_slot: session_slot.clone(),
    });
    let session = CapSecSession::new(policy).with_denial_sink(sink);
    *session_slot.lock().unwrap() = Some(session.clone());

    // Third-party package denied for DELETE on api.example.com (MethodDenied, no suggested grant).
    let del_op = Operation::FetchMethod {
        origin: Origin::new("https", "api.example.com", 443),
        method: HttpMethod::Delete,
    };
    let pkg_denial = session
        .authorize_op("sdk-a@1.0.0", &del_op, BudgetDebit::one_call())
        .err()
        .unwrap();
    assert_eq!(pkg_denial.reason, DenialReason::MethodDenied);
    assert!(pkg_denial.untrusted);
    assert_eq!(pkg_denial.suggested_minimal_grant, None);

    // App principal denied for evil.example.com gets untrusted=true + sanitized minimal hint.
    let app_op = Operation::FetchMethod {
        origin: Origin::new("https", "evil.example.com", 443),
        method: HttpMethod::Get,
    };
    let app_denial = session
        .authorize_op("app", &app_op, BudgetDebit::one_call())
        .err()
        .unwrap();
    assert_eq!(app_denial.reason, DenialReason::OutsideGrant);
    assert!(app_denial.untrusted);
    assert!(app_denial.suggested_minimal_grant.is_some());
    assert_eq!(captured.lock().unwrap().len(), 2);
}
