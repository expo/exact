//! Kept credentials for one hostless test (LLP 1172.009 E5, E12).
use contract_syntax::{Span, Step};
use exact_secrets::{MemoryBackend, TypedBackend};
use std::path::Path;

#[derive(Default)]
pub(crate) struct Secrets {
    store: MemoryBackend,
    account: Option<String>,
    kept: Vec<String>,
}

impl Secrets {
    fn declared(root: &Path) -> Result<Self, String> {
        Ok(Self {
            account: contract::Manifest::read(root)?.auth()?.map(|a| a.secret),
            kept: contract::kept_secret_names(root),
            ..Self::default()
        })
    }

    fn allows(&self, name: &str) -> bool {
        self.account.as_deref() == Some(name) || self.kept.iter().any(|key| key == name)
    }

    pub fn seed(&self, name: &str, value: &str) -> Result<(), String> {
        self.store
            .write_typed(name, Some(value))
            .map_err(|e| e.to_string())
    }

    pub fn present(&self, name: &str) -> Result<bool, String> {
        self.store
            .read_typed(name)
            .map(|v| v.is_some())
            .map_err(|e| e.to_string())
    }

    pub fn signed_in(&self) -> Result<bool, String> {
        self.account
            .as_ref()
            .map_or(Ok(false), |name| self.present(name))
    }

    pub fn sign_out(&self) -> Result<(), String> {
        if let Some(name) = &self.account {
            self.store
                .write_typed(name, None)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn fill(&self, headers: &mut [(String, String)], seal: &str) -> Result<String, String> {
        let mut labels = String::new();
        for field in headers.iter_mut().filter(|(_, v)| v.contains('\u{1}')) {
            let mut filled = exact_auth_door::fill(
                vec![field.clone()],
                seal,
                |key| self.allows(key),
                |key| {
                    labels.push_str(&format!(" {} <secret {key}>", field.0));
                    self.store.read_typed(key).map_err(Into::into)
                },
            )?;
            *field = filled.pop().unwrap();
        }
        Ok(labels)
    }
}

/// Check the same declarations for a selected test file and a live case.
pub fn check_test_secrets<'a>(
    root: &Path,
    steps: impl Iterator<Item = &'a Step>,
) -> Result<(), (Span, String)> {
    checked(root, steps).map(drop)
}

pub(crate) fn checked<'a>(
    root: &Path,
    steps: impl Iterator<Item = &'a Step>,
) -> Result<Secrets, (Span, String)> {
    let mut steps = steps
        .filter_map(|step| Some((step.span(), step.secret_step()?)))
        .peekable();
    let Some(&(span, _)) = steps.peek() else {
        return Ok(Secrets::default());
    };
    let secrets = Secrets::declared(root).map_err(|why| (span, why))?;
    for (span, (word, name)) in steps {
        if !secrets.allows(name) {
            let why = format!("`{word}` needs a declared name. Declare `secret.keep {name}` or use the name in app.json auth.secret.");
            return Err((span, why));
        }
    }
    Ok(secrets)
}

/// Report a host restriction without quoting the line containing the value.
pub fn secret_refusal(step: &Step, host: &str) -> Option<String> {
    let (word, _) = step.secret_step()?;
    Some(format!(
        "{host} tests do not support `{word}`. Run this case with `exact test` without a host."
    ))
}

#[test]
fn the_responder_gets_the_credential_and_the_report_gets_only_the_name() {
    let secrets = Secrets {
        kept: vec!["app.session".into()],
        ..Secrets::default()
    };
    secrets.seed("app.session", "abc").unwrap();
    let mut headers = [(
        "Authorization".into(),
        "Bearer \u{1}sealapp.session\u{1}".into(),
    )];
    let report = secrets.fill(&mut headers, "seal").unwrap();
    assert_eq!(headers[0].1, "Bearer abc");
    assert_eq!(report, " Authorization <secret app.session>");
}
