use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub(super) struct Store {
    setup: String,
    pub(super) folder: TempDir,
}

fn fixture(app: &Path, module: &str, function: &str) -> Result<PathBuf, String> {
    let dir = exact_module_schema::local::linked::module(app, module, None)?;
    let path = dir.join("previews").join(format!("{function}.swift"));
    let fail = |e: std::io::Error| format!("Preview setup {}: {e}", path.display());
    let source = path.canonicalize().map_err(fail)?;
    let previews = dir.canonicalize().map_err(fail)?.join("previews");
    if !source.starts_with(previews) {
        return Err(format!(
            "Keep preview setup {module}/{function} inside modules/{module}/previews."
        ));
    }
    Ok(source)
}

impl Store {
    fn seed(app: &Path, setup: &str) -> Result<Self, String> {
        let (module, function) = setup.split_once('/').expect("validated preview setup");
        let source = fixture(app, module, function)?;
        let fail = |e: std::io::Error| format!("Preview setup {}: {e}", source.display());
        // A separate executable cannot open the app's providers or enter the app bundle.
        let work = tempfile::tempdir().map_err(fail)?;
        let main = work.path().join("PreviewSetup.swift");
        fs::write(
            &main,
            format!(
                r#"import Foundation
@main enum PreviewSetup {{
  static func main() {{
    do {{
      try {function}(URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true))
    }} catch {{
      FileHandle.standardError.write(Data("\(error)\n".utf8))
      exit(1)
    }}
  }}
}}
"#
            ),
        )
        .map_err(fail)?;
        let exe = work.path().join("seed");
        let run = |command: &mut Command| {
            let output = command.env_remove(super::DATA_DIR).output().map_err(fail)?;
            if output.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "Preview setup {setup} ({}): {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ))
            }
        };
        run(Command::new("xcrun")
            .args(["--sdk", "macosx", "swiftc", "-parse-as-library"])
            .arg(&source)
            .arg(main)
            .arg("-o")
            .arg(&exe))?;
        let folder = tempfile::tempdir().map_err(fail)?;
        run(Command::new(exe).arg(folder.path()))?;
        Ok(Self {
            setup: setup.to_owned(),
            folder,
        })
    }
}

pub(super) fn prepare(
    app: &Path,
    setup: Option<&str>,
    current: Option<&Store>,
    reset: bool,
    explicit_folder: bool,
) -> Result<Option<Store>, String> {
    match setup {
        None if current.is_some() => Err("This preview lost its setup. Restore setup or restart exact dev to open it without the fixture.".into()),
        None => Ok(None),
        Some(_) if explicit_folder => Err("Preview setup creates a private folder. Omit --data-dir to run it.".into()),
        Some(name) if !reset && current.is_some_and(|s| s.setup == name) => Ok(None),
        Some(name) => Store::seed(app, name).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_only_the_same_setup_and_reset_requires_a_new_seed() {
        let app = tempfile::tempdir().unwrap();
        let store = Store {
            setup: "words/empty".into(),
            folder: tempfile::tempdir().unwrap(),
        };
        let edit =
            |setup, reset, explicit| prepare(app.path(), setup, Some(&store), reset, explicit);
        let same = Some("words/empty");
        assert!(edit(same, false, false).unwrap().is_none());
        assert!(edit(None, false, false)
            .err()
            .unwrap()
            .contains("lost its setup"));
        assert!(edit(same, false, true)
            .err()
            .unwrap()
            .contains("--data-dir"));
        fs::create_dir_all(app.path().join("modules/words/previews")).unwrap();
        for (setup, reset, file) in [
            (same, true, "empty.swift"),
            (Some("words/threeWords"), false, "threeWords.swift"),
        ] {
            let error = edit(setup, reset, false).err().unwrap();
            assert!(error.contains(file), "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn linked_module_keeps_fixtures_inside_its_previews_folder() {
        use std::os::unix::fs::symlink;
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        fs::write(root.join("package.json"), r#"{"workspaces":["app"]}"#).unwrap();
        let app = root.join("app");
        let module = root.join("shared");
        let previews = module.join("previews");
        fs::create_dir_all(&previews).unwrap();
        fs::create_dir_all(app.join("modules")).unwrap();
        symlink(&module, app.join("modules/words")).unwrap();
        let external = tempfile::tempdir().unwrap();
        symlink(external.path(), app.join("modules/external")).unwrap();
        assert!(fixture(&app, "external", "empty")
            .unwrap_err()
            .contains("npm workspace"));
        let source = previews.join("empty.swift");
        fs::write(&source, "").unwrap();
        assert_eq!(
            fixture(&app, "words", "empty").unwrap(),
            source.canonicalize().unwrap()
        );
        let outside = module.join("other.swift");
        fs::write(&outside, "").unwrap();
        symlink(outside, previews.join("other.swift")).unwrap();
        assert!(fixture(&app, "words", "other")
            .unwrap_err()
            .contains("inside modules/words/previews"));
    }
}
