use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

pub(super) struct Store {
    setup: String,
    pub(super) folder: TempDir,
}

impl Store {
    fn seed(app: &Path, setup: &str) -> Result<Self, String> {
        let (module, function) = setup.split_once('/').expect("validated preview setup");
        let source = app
            .join("modules")
            .join(module)
            .join("previews")
            .join(format!("{function}.swift"));
        let fail = |e: std::io::Error| format!("Preview setup {}: {e}", source.display());
        let source = source.canonicalize().map_err(fail)?;
        if !source.starts_with(
            app.canonicalize()
                .map_err(fail)?
                .join("modules")
                .join(module)
                .join("previews"),
        ) {
            return Err(format!(
                "Keep preview setup {setup} inside modules/{module}/previews."
            ));
        }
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
