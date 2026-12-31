//! The two ways Windows finds the same activator (LLP 1271.008 D14).
use super::{escaped, Digest, Sha256};

pub const LAUNCH: &str = "--exact-toast";

/// A package and a separate download need distinct, stable COM classes.
pub(super) fn class(id: &str, packaged: bool) -> String {
    let mut hash = Sha256::digest(format!("exact.toast/{packaged}/{id}"));
    hash[6] = (hash[6] & 15) | 0x80;
    hash[8] = (hash[8] & 63) | 0x80;
    let hex: String = hash[..16].iter().map(|b| format!("{b:02X}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

pub fn manifest(id: &str, program: &str) -> String {
    let clsid = class(id, true);
    let program = escaped(program);
    format!(
        r#"<Extensions xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10" xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10">
  <desktop:Extension Category="windows.toastNotificationActivation">
    <desktop:ToastNotificationActivation ToastActivatorCLSID="{clsid}"/>
  </desktop:Extension>
  <com:Extension Category="windows.comServer">
    <com:ComServer>
      <com:ExeServer Executable="{program}" Arguments="{LAUNCH}" DisplayName="Reminders">
        <com:Class Id="{clsid}" DisplayName="Reminders"/>
      </com:ExeServer>
    </com:ComServer>
  </com:Extension>
</Extensions>"#
    )
}

#[cfg(any(windows, test))]
pub(super) struct Registration {
    pub sender: String,
    pub clsid: String,
    pub server: String,
    pub command: String,
}

#[cfg(any(windows, test))]
impl Registration {
    pub fn new(id: &str, program: &str) -> Self {
        let clsid = format!("{{{}}}", class(id, false));
        Self {
            sender: format!(r"Software\Classes\AppUserModelId\{id}"),
            server: format!(r"Software\Classes\CLSID\{clsid}\LocalServer32"),
            clsid,
            command: format!(r#""{program}" {LAUNCH}"#),
        }
    }

    pub fn install(
        &self,
        mut set: impl FnMut(&str, &str, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        set(&self.server, "", &self.command)?;
        set(&self.sender, "CustomActivator", &self.clsid)
    }

    pub fn remove(
        &self,
        read: impl Fn(&str, &str) -> Result<Option<String>, String>,
        mut delete: impl FnMut(&str) -> Result<(), String>,
    ) -> Result<bool, String> {
        let Some(command) = read(&self.server, "")? else {
            return Ok(false);
        };
        if command != self.command
            || read(&self.sender, "CustomActivator")?.as_deref() != Some(self.clsid.as_str())
        {
            return Err("Another copy owns these reminders. Remove them from that copy.".into());
        }
        delete(&self.sender)?;
        delete(self.server.rsplit_once('\\').unwrap().0)?;
        Ok(true)
    }
}

#[test]
fn packaged_and_portable_copies_have_distinct_stable_activators() {
    let id = "org.example.notes";
    let package = manifest(id, "Notes & Lists.exe");
    assert!(package.contains(r#"Executable="Notes &amp; Lists.exe" Arguments="--exact-toast""#));
    assert_eq!(package.matches(&class(id, true)).count(), 2);
    let first = Registration::new(id, r"C:\My Tools\Notes.exe");
    assert_eq!(first.command, r#""C:\My Tools\Notes.exe" --exact-toast"#);
    assert_eq!(
        first.sender,
        r"Software\Classes\AppUserModelId\org.example.notes"
    );
    assert!(first
        .server
        .ends_with(&format!(r"{}\LocalServer32", first.clsid)));
    let moved = Registration::new(id, "new.exe");
    assert_eq!(first.clsid, moved.clsid);
    let mut values = std::collections::BTreeMap::new();
    moved
        .install(|key, field, value| {
            values.insert((key.to_owned(), field.to_owned()), value.to_owned());
            Ok(())
        })
        .unwrap();
    let read = |key: &str, field: &str| Ok(values.get(&(key.into(), field.into())).cloned());
    assert!(first
        .remove(read, |_| panic!("removed another copy"))
        .is_err());
    let mut deleted = Vec::new();
    assert!(moved
        .remove(read, |key| {
            deleted.push(key.to_owned());
            Ok(())
        })
        .unwrap());
    assert_eq!(
        deleted,
        [
            first.sender,
            format!(r"Software\Classes\CLSID\{}", first.clsid)
        ]
    );
    assert_ne!(class(id, true), class(id, false));
    assert_ne!(class(id, false), class("org.example.other", false));
}
