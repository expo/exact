//! A linked module supplies the session and children of the Android media browser.
use super::{libraries::Libraries, write, Result};
use exact_module_schema::android::Component;
use std::path::Path;

pub(super) const BASE: &str = "dev.exact.media.CatalogService";
pub(super) const ACTION: &str = "android.media.browse.MediaBrowserService";

pub(super) struct Browser {
    name: String,
    linked: bool,
}

pub(super) fn name(manifest: &contract::Manifest) -> Option<&str> {
    manifest.json["host"]["android"]["mediaBrowserService"]["name"].as_str()
}

pub(super) fn declared(app: &Path, config: &serde_json::Value) -> Result<Option<Browser>> {
    if config["host"]["android"]["mediaBrowserService"].is_null() {
        return Ok(None);
    }
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    Ok(Some(Browser {
        name: name(&manifest)
            .ok_or("Set host.android.mediaBrowserService.name to the module class.")?
            .into(),
        linked: false,
    }))
}

fn filter() -> String {
    format!(r#"<intent-filter><action android:name="{ACTION}"/></intent-filter>"#)
}

pub(super) fn is_browser(component: &Component) -> bool {
    component.filters.contains(&filter())
}

impl Browser {
    // Give a remedy at preflight. Kotlin checks the actual type in release.kt.
    pub(super) fn inspect(&mut self, source: &str) {
        let Some((package, class)) = self.name.rsplit_once('.') else {
            return;
        };
        let tokens: Vec<_> = source
            .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
            .filter(|s| !s.is_empty())
            .collect();
        self.linked |= tokens.windows(2).any(|w| w == ["package", package])
            && tokens
                .windows(3)
                .any(|w| w[..2] == ["class", class] && matches!(w[2], BASE | "CatalogService"));
    }

    pub(super) fn check(&self) -> Result<()> {
        if self.linked {
            return Ok(());
        }
        Err(format!("host.android.mediaBrowserService names {}. In a linked Android module, extend {BASE} directly and implement createSession and children.", self.name))
    }

    pub(super) fn stage(&self, dir: &Path, libraries: &mut Libraries) -> Result<()> {
        self.check()?;
        write(dir, "CatalogService.kt", include_str!("CatalogService.kt"))?;
        libraries.declare(Component {
            element: "service".into(),
            name: self.name.clone(),
            attributes: [("exported".into(), "true".into())].into(),
            metadata: Default::default(),
            properties: Default::default(),
            filters: vec![filter()],
        });
        Ok(())
    }
}
