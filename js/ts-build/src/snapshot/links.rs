//! Check the target of a link without changing the package path seen by the bundler.
use super::{fs, PackageRoots, Path, PathBuf, Stager};
use exact_module_schema::local::linked::includes;

impl Stager<'_> {
    pub(super) fn admits_link(&mut self, rel: &Path, file: &Path) -> bool {
        let mounts = &self.work.mounts.0;
        let mounted = || mounts.values().any(|root| file.starts_with(root));
        let Some((name, scoped)) = PackageRoots::package_parts(rel) else {
            return mounted();
        };
        let mut package = Path::new("node_modules").join(name);
        if let Some(part) = scoped {
            package.push(part);
        }
        if let Some(root) = self.members.get(&package) {
            return file.starts_with(root);
        }
        let mut link = PathBuf::new();
        if self.resolve_source_into(&package, &mut link).is_none() {
            return false;
        }
        let Ok(root) = link.canonicalize() else {
            return false;
        };
        if !file.starts_with(&root) {
            return false;
        }
        if mounted() {
            return true;
        }
        // A mount may name just the generated tables. Resolution still needs
        // the package's own manifest, including its exports map.
        let manifest = root.join("package.json");
        if file == manifest
            && rel == package.join("package.json")
            && mounts.values().any(|path| path.starts_with(&root))
        {
            return true;
        }
        if !manifest.is_file() || manifest.is_symlink() {
            return false;
        }
        for ancestor in self.app.ancestors() {
            let Ok(member) = root.strip_prefix(ancestor) else {
                continue;
            };
            if member.as_os_str().is_empty() {
                continue;
            }
            let path = ancestor.join("package.json");
            if let Some(paths) = &mut self.probes {
                paths.insert(path.clone());
            }
            if path.is_file()
                && !path.is_symlink()
                && fs::read(path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                    .is_some_and(|json| includes(&json, member))
            {
                self.members.insert(package, root);
                return true;
            }
        }
        false
    }
}
