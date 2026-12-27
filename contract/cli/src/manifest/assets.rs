//! The files under `assets/` that only the app's modules name, for every host or for one.

use super::Manifest;
use exact_plan::Plan;
use std::collections::BTreeSet;
use std::path::Path;

fn walk(app: &Path, path: &str, files: &mut BTreeSet<String>) -> std::io::Result<()> {
    let file = app.join(path);
    let kind = file.symlink_metadata()?;
    if kind.is_symlink() {
        return Err(std::io::Error::other("it is a link"));
    }
    if !kind.is_dir() {
        std::fs::File::open(file)?;
        files.insert(path.into());
        return Ok(());
    }
    for entry in std::fs::read_dir(file)? {
        let name = entry?.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') {
            walk(app, &format!("{path}/{name}"), files)?;
        }
    }
    Ok(())
}

impl Manifest {
    /// The files that `assets` and `host.<host>.assets` list, such as `assets/word.wav`, with
    /// those of each listed folder.
    pub fn assets(&self, app_dir: &Path, host: &str) -> Result<BTreeSet<String>, String> {
        let mut files = BTreeSet::new();
        let lists = [&self.json["assets"], &self.json["host"][host]["assets"]];
        let listed = lists.into_iter().filter_map(|list| list.as_array());
        for path in listed.flatten().filter_map(|path| path.as_str()) {
            walk(app_dir, path, &mut files).map_err(|e| {
                format!("app.json: `assets` lists {path:?}, which cannot be read: {e}")
            })?;
        }
        Ok(files)
    }

    /// The files that `assets` lists only under other hosts. This host's app does not hold them.
    pub fn omitted_assets(&self, app_dir: &Path, host: &str) -> Result<BTreeSet<String>, String> {
        let mut files = BTreeSet::new();
        for other in self.json["host"].as_object().into_iter().flatten() {
            files.append(&mut self.assets(app_dir, other.0)?);
        }
        Ok(&files - &self.assets(app_dir, host)?)
    }

    /// Refuse a plan that names a file which the app for `host` leaves out. The other hosts package
    /// what the plan names.
    pub fn check_assets(&self, app_dir: &Path, host: &str, plan: &Plan) -> Result<(), String> {
        let omitted = match host {
            "ios" | "macos" | "android" => self.omitted_assets(app_dir, host)?,
            _ => return Ok(()),
        };
        let mut names = plan.strings.iter();
        match names.find(|name| omitted.contains(name.trim_start_matches("./"))) {
            Some(name) => Err(format!("app.json: only other hosts list {name:?} in `assets`, and the {host} app uses it. List it in `host.{host}.assets` too, or move it to `assets`")),
            None => Ok(()),
        }
    }

    /// Delete the files of other hosts from `out`, which holds a copy of the `assets` folder. An
    /// APK names that folder `app_assets`. An app whose `plan` names one of them is refused.
    pub fn omit_assets(
        &self,
        app: &Path,
        host: &str,
        out: &Path,
        plan: &Plan,
    ) -> Result<(), String> {
        self.check_assets(app, host, plan)?;
        let prefix = if host == "android" { "app_" } else { "" };
        for name in self.omitted_assets(app, host)? {
            let file = out.join(format!("{prefix}{name}"));
            if file.exists() {
                std::fs::remove_file(file).map_err(|e| format!("leave out {name}: {e}"))?;
            }
        }
        Ok(())
    }
}
