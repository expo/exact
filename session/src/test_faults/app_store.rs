//! The secrets and files that an app reaches in a hostless test.
use super::*;

/// The store that the app's `exact:secrets` import or its Rust data source reaches in a
/// hostless test. A `fail secret`
/// fails the next operation on its name and leaves the value as it is. The verifier's walk
/// has no table: it asks for each call once, so its store is always empty and keeps no write.
pub(crate) struct KeptSecrets(pub(crate) Option<Faults>);

impl KeptSecrets {
    fn table(
        &self,
        name: &str,
        write: Option<&str>,
    ) -> Result<Option<std::sync::MutexGuard<'_, Table>>, String> {
        let Some(faults) = &self.0 else {
            return Ok(None);
        };
        let mut table = faults.lock();
        // Check the report against the value even if the store refuses this write.
        if let Some(value) = write {
            table.secrets.disclosure.record(name, value);
        }
        if table.secret_faults.remove(name).is_some() {
            return Err(format!("`fail secret {name:?}` failed this operation"));
        }
        Ok(Some(table))
    }
}

impl exact_service_secrets::SecretStore for KeptSecrets {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        let Some(mut table) = self.table(name, None)? else {
            return Ok(None);
        };
        let value = table.secrets.read(name);
        // The report looks for the newest values of a name, and a value in use is one of them.
        if let Some(value) = &value {
            table.secrets.disclosure.record(name, value);
        }
        Ok(value)
    }

    fn write(
        &self,
        name: &str,
        seen: Option<Option<&str>>,
        value: Option<&str>,
    ) -> Result<bool, String> {
        let table = self.table(name, value)?;
        Ok(table.is_none_or(|mut t| t.secrets.write(name, seen, value)))
    }
}

/// What the Rust data source of `app` may ask for in a hostless test: its secrets, and files in a
/// folder that ends with the test. The verifier's walk has a folder of its own.
pub(crate) fn served(app: &Path, faults: Option<&Faults>) -> Files {
    let secrets = KeptSecrets(faults.cloned());
    let (app, faults, mut own) = (app.to_owned(), faults.cloned(), None);
    Files::new(Box::new(secrets), move || {
        let mut table = faults.as_ref().map(Faults::lock);
        let kept = table.as_mut().map_or(&mut own, |table| &mut table.files);
        let folder = match kept {
            Some(folder) => folder,
            none => none.insert(tempfile::tempdir().map_err(|e| e.to_string())?),
        };
        let below = |name| folder.path().join(name);
        Ok(Folders {
            grants: contract::data_grants(&app)?,
            data: below("data"),
            cache: below("cache"),
            tmp: below("tmp"),
        })
    })
}

impl exact_engine_carrier::SourceHost for KeptSecrets {
    fn give(&mut self, need: Need) -> Given {
        use exact_service_secrets::SecretStore;
        let given = match need {
            Need::Read(names) => names
                .into_iter()
                .filter_map(|name| Some(self.read(&name).transpose()?.map(|value| (name, value))))
                .collect::<Result<_, _>>()
                .map(Given::Secrets),
            Need::Keep(writes) => writes
                .iter()
                .try_for_each(|(name, value)| self.write(name, None, value.as_deref()).map(drop))
                .map(|()| Given::Kept),
            Need::Storage(_) => return Nothing.give(need),
        };
        given.unwrap_or_else(Given::Refused)
    }
}
