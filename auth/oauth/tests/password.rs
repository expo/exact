//! A password grant (RFC 6749 §4.3) signs in over the same session as a browser sign-in: the
//! password is sent once and never stored, and the refresh token rotates (LLP 1172.009 E5).
use exact_auth_oauth::*;
use exact_auth_test_idp::{FaultConfig, IdpConfig, TestIdp, PASSWORD};
use exact_secrets::{CredentialLease, LeasedBackend, OAuthMemoryStore};
use std::cell::RefCell;
use url::Url;

const SECRET: &str = "auth.access_token";

fn config(idp: &TestIdp) -> AuthConfig {
    AuthConfig {
        grant: Grant::Password,
        issuer: idp.issuer().into(),
        authorization_endpoint: String::new(),
        token_endpoint: format!("{}/oauth/token", idp.issuer()),
        client_id: "notes & drafts".into(),
        scopes: vec!["notes".into(), "offline_access".into()],
        callback_uri: String::new(),
        access_secret: SECRET.into(),
    }
}

fn typed(password: &str) -> Credentials {
    Credentials {
        username: "alice".into(),
        password: password.into(),
    }
}

/// The loopback token endpoint, each form sent to it kept.
#[derive(Default)]
struct Recorded(RefCell<Vec<String>>);

impl TokenTransport for &Recorded {
    fn exchange(&self, endpoint: &Url, form: &str) -> Result<TokenResponse, AuthError> {
        self.0.borrow_mut().push(form.into());
        LoopbackHttpTransport.exchange(endpoint, form)
    }
}

#[test]
fn a_password_signs_in_once_and_its_refresh_token_rotates() {
    let idp = TestIdp::spawn(IdpConfig::default()).unwrap();
    let (store, sent) = (OAuthMemoryStore::new(), Recorded::default());
    let mut session = AuthSessionController::new(config(&idp), &store, &sent).unwrap();
    let id = session.begin_password_sign_in().unwrap();
    assert!(session.complete_password(id, &typed(PASSWORD)).unwrap().ok);
    assert_eq!(session.snapshot().subject, "alice");
    let form: Vec<_> = url::form_urlencoded::parse(sent.0.borrow()[0].as_bytes())
        .into_owned()
        .collect();
    let expected = [
        ("grant_type", "password"),
        ("client_id", "notes & drafts"),
        ("username", "alice"),
        ("password", PASSWORD),
        ("scope", "notes offline_access"),
    ];
    assert_eq!(form, expected.map(|(k, v)| (k.into(), v.into())));

    let first = session.read_secret_for_header(SECRET).unwrap().unwrap();
    assert_eq!(session.refresh_access(), Ok(Refreshed::Committed));
    let next = session.read_secret_for_header(SECRET).unwrap().unwrap();
    assert_ne!(first, next);
    assert!(!sent.0.borrow()[1].contains("password="));

    // Another launch reads the login, and no password is asked for or kept.
    let mut again = AuthSessionController::new(config(&idp), &store, &sent).unwrap();
    assert_eq!(again.load_initial().unwrap().subject, "alice");
    let record = store.lease().unwrap().read_credential("auth.session");
    assert!(!record.unwrap().unwrap().contains(PASSWORD));
    assert!(!format!("{:?}", typed(PASSWORD)).contains(PASSWORD));
}

#[test]
fn a_refused_password_leaves_the_account_and_can_be_typed_again() {
    let idp = TestIdp::spawn(IdpConfig::default()).unwrap();
    let store = OAuthMemoryStore::new();
    let mut session =
        AuthSessionController::new(config(&idp), &store, LoopbackHttpTransport).unwrap();
    let id = session.begin_password_sign_in().unwrap();
    let refused = session.complete_password(id, &typed("guess")).unwrap_err();
    assert_eq!(refused, AuthError::InvalidCredentials);
    let outcome = AuthOutcome::from(refused);
    assert!(!outcome.ok && outcome.retryable && outcome.code == "invalid_credentials");
    assert_eq!(session.snapshot().state, AccountState::SignedOut);
    assert!(session.complete_password(id, &typed(PASSWORD)).unwrap().ok);

    // A failure of the endpoint is not the person's.
    session.sign_out().unwrap();
    let id = session.begin_password_sign_in().unwrap();
    idp.set_faults(FaultConfig {
        http_500_token: true,
        ..Default::default()
    });
    let failed = session.complete_password(id, &typed(PASSWORD));
    assert_eq!(failed, Err(AuthError::TokenHttp(500)));
    assert!(session.cancel_sign_in(id));
    assert!(session.begin_password_sign_in().is_ok());
}

#[test]
fn a_sign_out_elsewhere_refuses_a_password_begun_before_it() {
    let idp = TestIdp::spawn(IdpConfig::default()).unwrap();
    let store = OAuthMemoryStore::new();
    let open = || AuthSessionController::new(config(&idp), &store, LoopbackHttpTransport).unwrap();
    let (mut first, mut other) = (open(), open());
    let id = first.begin_password_sign_in().unwrap();
    let theirs = other.begin_password_sign_in().unwrap();
    other.complete_password(theirs, &typed(PASSWORD)).unwrap();
    other.sign_out().unwrap();
    let late = first.complete_password(id, &typed(PASSWORD));
    assert_eq!(late, Err(AuthError::StaleGeneration));
    first.load_initial().unwrap();
    assert_eq!(first.snapshot().state, AccountState::SignedOut);
}

#[test]
fn each_grant_refuses_the_other_ones_steps_and_settings() {
    let idp = TestIdp::spawn(IdpConfig::default()).unwrap();
    let store = OAuthMemoryStore::new();
    let mut session =
        AuthSessionController::new(config(&idp), &store, LoopbackHttpTransport).unwrap();
    let refused = |error| matches!(error, AuthError::InvalidConfig(_));
    assert!(refused(session.begin_sign_in().unwrap_err()));
    let code = AuthConfig {
        grant: Grant::Code,
        authorization_endpoint: format!("{}/oauth/authorize", idp.issuer()),
        callback_uri: "notes://login/callback".into(),
        ..config(&idp)
    };
    let both = AuthConfig {
        grant: Grant::Password,
        ..code.clone()
    };
    assert!(refused(both.validate().unwrap_err()));
    // A host keys an account's storage by this record, so a browser app's must not change.
    let record = serde_json::to_string(&code).unwrap();
    assert!(record.starts_with(r#"{"issuer":"#), "{record}");
    assert_eq!(serde_json::from_str::<AuthConfig>(&record).unwrap(), code);
    let mut browser = AuthSessionController::new(code, &store, LoopbackHttpTransport).unwrap();
    assert!(refused(browser.begin_password_sign_in().unwrap_err()));
}
