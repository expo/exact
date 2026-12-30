//! Prepare every binding before Swift can reject a provider.
use super::*;

impl Packages {
    /// A test can import only a Swift provider the app would link.
    pub fn swift_adapter(&self, package: &str) -> Result<&str, String> {
        let provider = self
            .providers
            .iter()
            .find(|p| p.package == package)
            .ok_or_else(|| format!("{package} is not selected. Use it in the Mac app first."))?;
        if provider.library.is_some()
            || !self
                .operations
                .iter()
                .any(|op| op.module == provider.module)
        {
            return Err(format!(
                "Choose a Swift module with calls. {package} has no Swift call adapter."
            ));
        }
        Ok(&provider.module)
    }

    pub(super) fn provider_inputs(
        &self,
        ctx: &Build<'_>,
        mode: Composition<'_>,
        search: &[String],
        plugin_inputs: &str,
    ) -> Result<Vec<(&Provider, Vec<PathBuf>)>, String> {
        let mut inputs = Vec::with_capacity(self.providers.len());
        for provider in &self.providers {
            let name = &provider.module;
            let glue = ctx.out.join(format!("{name}Bindings.swift"));
            if plugin_inputs.is_empty() {
                fs::write(&glue, &provider.bindings)
            } else {
                fs::write(&glue, format!("{}{plugin_inputs}", provider.bindings))
            }
            .map_err(|e| e.to_string())?;
            let mut files = provider.sources.clone();
            if provider.package == local::MAPS && files.iter().any(|p| p.ends_with("MapUser.swift"))
            {
                for file in &mut files {
                    let name = file.file_name().unwrap().to_string_lossy();
                    if let Some(source) = local::maps::under_user(&name) {
                        *file = ctx.out.join(&*name);
                        fs::write(file, source).map_err(|e| e.to_string())?;
                    }
                }
            }
            files.push(glue);
            inputs.push((provider, files));
        }
        #[cfg(target_os = "macos")]
        if let Some(dir) = self.editor.as_deref() {
            editor::export(dir, ctx, mode, self, search)?;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (mode, search);
        Ok(inputs)
    }
}

impl Provider {
    pub(super) fn compiler_flags(
        &self,
        ctx: &Build<'_>,
        flags: &[String],
    ) -> Result<Vec<String>, String> {
        let mut options = flags.to_vec();
        if ctx.sdk_name != "macosx" && local::app_owned(&self.package) && self.library.is_none() {
            crate::build::widgets::collect_shortcuts(
                ctx.out,
                &self.module,
                &self.sources,
                &mut options,
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(options)
    }
}
