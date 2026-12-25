//! Kept credentials for one hostless test (LLP 1172.009 E5, E12).
use contract::SecretNames;
use exact_secrets::{MemoryBackend, TypedBackend};
use std::{cell::OnceCell, path::PathBuf};

#[derive(Default)]
pub(crate) struct Secrets {
    root: PathBuf,
    /// Read when a step or a request first needs a secret.
    names: OnceCell<Result<SecretNames, String>>,
    store: MemoryBackend,
}

/// Why a request was not signed.
pub(crate) struct Unsigned {
    /// The app declares the secret and this case's store lacks it.
    pub absent: bool,
    pub why: String,
}

impl Secrets {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            ..Self::default()
        }
    }

    fn names(&self) -> Result<&SecretNames, String> {
        let read = || SecretNames::read(&self.root);
        self.names.get_or_init(read).as_ref().map_err(Clone::clone)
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
        let account = self.names()?.account.as_ref();
        account.map_or(Ok(false), |name| self.present(name))
    }

    pub fn sign_out(&self) -> Result<(), String> {
        if let Some(name) = &self.names()?.account {
            self.store
                .write_typed(name, None)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn fill(&self, headers: &mut [(String, String)], seal: &str) -> Result<String, Unsigned> {
        let failed = |absent| move |why| Unsigned { absent, why };
        let names = self.names().map_err(failed(false))?;
        let (mut labels, mut absent) = (String::new(), false);
        for field in headers.iter_mut().filter(|(_, v)| v.contains('\u{1}')) {
            let mut filled = exact_auth_door::fill(
                vec![field.clone()],
                seal,
                |key| names.allows(key),
                |key| {
                    labels.push_str(&format!(" {} <secret {key}>", field.0));
                    let value = self.store.read_typed(key)?;
                    absent = value.is_none();
                    Ok(value)
                },
            )
            .map_err(failed(absent))?;
            *field = filled.pop().unwrap();
        }
        Ok(labels)
    }
}

#[test]
fn the_responder_gets_the_credential_and_the_report_gets_only_the_name() {
    let secrets = Secrets {
        names: OnceCell::from(Ok(SecretNames {
            account: None,
            kept: vec!["app.session".into()],
        })),
        ..Secrets::default()
    };
    secrets.seed("app.session", "abc").unwrap();
    let mut headers = [(
        "Authorization".into(),
        "Bearer \u{1}sealapp.session\u{1}".into(),
    )];
    let report = secrets.fill(&mut headers, "seal").ok().unwrap();
    assert_eq!(headers[0].1, "Bearer abc");
    assert_eq!(report, " Authorization <secret app.session>");
}
