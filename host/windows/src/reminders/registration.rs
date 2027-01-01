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

    pub fn current(
        &self,
        read: impl Fn(&str, &str) -> Result<Option<String>, String>,
    ) -> Result<bool, String> {
        Ok(read(&self.server, "")?.as_ref() == Some(&self.command)
            && read(&self.sender, "CustomActivator")?.as_ref() == Some(&self.clsid))
    }

    pub fn install(
        &self,
        mut set: impl FnMut(&str, &str, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        set(&self.server, "", &self.command)?;
        set(&self.sender, "CustomActivator", &self.clsid)
    }

    fn owns(&self, command: &str) -> bool {
        if command == self.command {
            return true;
        }
        // Opening the files resolves aliases and respects the directory's case rules.
        let canonical = |command: &str| {
            let suffix = format!(r#"" {LAUNCH}"#);
            let program = command.strip_prefix('"')?.strip_suffix(&suffix)?;
            std::fs::canonicalize(program).ok()
        };
        canonical(command).is_some_and(|path| canonical(&self.command).as_ref() == Some(&path))
    }

    pub fn uninstall(
        &self,
        data: &std::path::Path,
        read: impl Fn(&str, &str) -> Result<Option<String>, String>,
        delete: impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.remove(read, delete)?;
        let folder = data.join("modules/notifications");
        for name in ["clicks.json", "toast.png"] {
            match std::fs::remove_file(folder.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn remove(
        &self,
        read: impl Fn(&str, &str) -> Result<Option<String>, String>,
        mut delete: impl FnMut(&str) -> Result<(), String>,
    ) -> Result<bool, String> {
        let command = read(&self.server, "")?;
        let activator = read(&self.sender, "CustomActivator")?;
        if command.is_none() && activator.is_none() {
            return Ok(false);
        }
        if command.as_deref().is_some_and(|c| !self.owns(c))
            || activator.as_ref().is_some_and(|id| id != &self.clsid)
        {
            return Err("Another copy owns these reminders. If you moved or deleted it, post a reminder from this copy, close it and try again.".into());
        }
        if activator.is_some() {
            delete(&self.sender)?;
        }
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
    assert!(moved.current(read).unwrap());
    assert!(!first.current(read).unwrap());
    assert!(!first.current(|_, _| Ok(None)).unwrap());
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

#[test]
fn the_same_program_can_remove_its_registration_through_an_alias() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("Notes.exe");
    std::fs::write(&program, []).unwrap();
    let alias = dir.path().join("notes.exe");
    #[cfg(unix)]
    if !alias.exists() {
        std::os::unix::fs::symlink(&program, &alias).unwrap();
    }
    let first = Registration::new("org.example.notes", program.to_str().unwrap());
    let alias = Registration::new("org.example.notes", alias.to_str().unwrap());
    assert!(alias
        .remove(
            |_, name| Ok(Some(if name.is_empty() {
                first.command.clone()
            } else {
                first.clsid.clone()
            })),
            |_| Ok(())
        )
        .unwrap());
}

#[test]
fn the_sender_can_be_removed_after_its_server_disappears() {
    let keys = Registration::new("org.example.notes", "Notes.exe");
    let mut deleted = Vec::new();
    assert!(keys
        .remove(
            |_, name| Ok((name == "CustomActivator").then(|| keys.clsid.clone())),
            |key| {
                deleted.push(key.to_owned());
                Ok(())
            }
        )
        .unwrap());
    assert!(deleted.contains(&keys.sender));
}

#[test]
fn cleanup_after_a_move_protects_the_owner_and_removes_orphaned_tickets() {
    let data = tempfile::tempdir().unwrap();
    let folder = data.path().join("modules/notifications");
    std::fs::create_dir_all(&folder).unwrap();
    let files = ["clicks.json", "toast.png"].map(|name| folder.join(name));
    for path in &files {
        std::fs::write(path, []).unwrap();
    }
    let keys = Registration::new("org.example.notes", "Notes.exe");
    let delete = |_: &str| panic!("unexpected deletion");
    let other = |_: &str, name: &str| {
        Ok(name
            .is_empty()
            .then(|| format!(r#""missing.exe" {LAUNCH}"#)))
    };
    let error = keys.uninstall(data.path(), other, delete).unwrap_err();
    assert!(error.contains("post a reminder from this copy"));
    assert!(files.iter().all(|path| path.exists()));
    for _ in 0..2 {
        keys.uninstall(data.path(), |_, _| Ok(None), delete)
            .unwrap();
        assert!(files.iter().all(|path| !path.exists()));
    }
}
