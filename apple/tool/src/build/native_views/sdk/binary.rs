use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Project {
    pub group_tree: Reference,
}

#[derive(Deserialize)]
pub(super) struct Reference {
    guid: String,
    path: PathBuf,
    #[serde(default)]
    children: Vec<Reference>,
}

impl Reference {
    pub fn index(self, paths: &mut BTreeMap<String, PathBuf>) {
        if self
            .path
            .extension()
            .is_some_and(|ext| ext == "xcframework")
        {
            paths.insert(self.guid, self.path);
        }
        for child in self.children {
            child.index(paths);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Phase {
    #[serde(rename = "type")]
    kind: String,
    build_files: Vec<File>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    file_reference: Option<String>,
    platform_filters: Vec<Filter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Library {
    library_identifier: String,
    library_path: String,
    supported_platform: String,
    supported_platform_variant: Option<String>,
    supported_architectures: Vec<String>,
}

fn member(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    reject_if!(path.file_name()!=Some(OsStr::new(name)) || path.is_symlink() || !path.is_dir() =>
        "expected a directory inside {} for {name:?}",root.display());
    Ok(path)
}

impl Graph {
    pub(super) fn binary(
        &mut self,
        path: &Path,
        build: &Path,
        arch: &str,
        platform: &str,
        variant: Option<&str>,
    ) -> Result<(), String> {
        let canonical = |p: &Path| {
            p.canonicalize()
                .map_err(|e| format!("{}: {e}", p.display()))
        };
        let path = canonical(path)?;
        let build = canonical(build)?;
        let mut allowed =
            path.starts_with(build.join("artifacts")) || path.starts_with(build.join("checkouts"));
        for package in self.packages.values() {
            allowed |= path.starts_with(canonical(package)?);
        }
        reject_if!(!allowed => "{} lies outside SDK/ and SwiftPM dependencies. Move the local binary target into its SDK package.",path.display());
        let plist = path.join("Info.plist");
        reject_if!(plist.is_symlink() => "{} may not be a symlink",plist.display());
        let json = run(
            "/usr/bin/plutil",
            &strings(&[
                "-extract",
                "AvailableLibraries",
                "json",
                "-o",
                "-",
                plist.to_str().ok_or("non-UTF-8 xcframework path")?,
            ]),
        )
        .map_err(String::from)?;
        let libraries: Vec<Library> =
            serde_json::from_str(&json).map_err(|e| format!("{}: {e}", plist.display()))?;
        let mut matches = libraries.iter().filter(|l| {
            l.supported_platform == platform
                && l.supported_platform_variant.as_deref() == variant
                && l.supported_architectures.iter().any(|a| a == arch)
        });
        let destination = format!("{arch} {platform} {}", variant.unwrap_or("device"));
        let library = matches
            .next()
            .ok_or_else(|| format!("{} needs a slice for {destination}", path.display()))?;
        reject_if!(matches.next().is_some() => "{} has multiple slices for {destination}",path.display());
        reject_if!(!library.library_path.ends_with(".framework") => "{} needs a .framework for {destination}",path.display());
        let slice = member(&path, &library.library_identifier)?;
        let framework = member(&slice, &library.library_path)?;
        if !self.frameworks.values().any(|other| other == &framework) {
            unique(&mut self.frameworks, &framework, "framework")?;
        }
        Ok(())
    }
}

impl Target {
    pub(super) fn binaries<'a>(
        &'a self,
        paths: &'a BTreeMap<String, PathBuf>,
        selected: impl Fn(&[Filter]) -> bool + 'a,
    ) -> impl Iterator<Item = &'a PathBuf> {
        self.frameworks_build_phase
            .iter()
            .chain(&self.build_phases)
            .filter(|phase| phase.kind == "com.apple.buildphase.frameworks")
            .flat_map(|phase| &phase.build_files)
            .filter(move |file| selected(&file.platform_filters))
            .filter_map(|file| paths.get(file.file_reference.as_ref()?))
    }
}
