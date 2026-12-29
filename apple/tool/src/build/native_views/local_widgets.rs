//! A Mac app can declare its widgets in Contract or supply a Swift bundle (LLP 1126.001 WP16).
use super::{Packages, Path, Plan, WidgetFiles};
use serde_json::Value;
use std::fs;

#[derive(Debug)]
pub enum MacWidgets {
    Own(WidgetFiles),
    Declared(crate::mac_widgets::MacWidgets),
}

pub(super) fn package(
    app: &Path,
    plan: &Plan,
    map: Option<&contract::SourceMap>,
) -> Result<Option<Box<MacWidgets>>, String> {
    // The host also accepts app.json without an app section. Only parse a
    // Contract manifest when the app declares widgets.
    let json = fs::read(app.join("app.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let Some(json) = json else { return Ok(None) };
    let declared = if json.get("widgets").is_some() {
        crate::mac_widgets::select_mapped(app, plan, map)?
    } else {
        None
    };
    let Some(value) = json.pointer("/host/macos/widgetBundle") else {
        return Ok(declared.map(|widget| Box::new(MacWidgets::Declared(widget))));
    };
    let name = value
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Set /host/macos/widgetBundle to the Swift source folder.")?;
    if declared.is_some() {
        return Err("Choose widgets or host.macos.widgetBundle for the Mac extension.".into());
    }
    let files =
        crate::build::widgets::own::sources(app, name, "macos").map_err(|e| e.to_string())?;
    Ok(Some(Box::new(MacWidgets::Own(files))))
}

impl Packages {
    pub(super) fn check_widget_scheme<'a>(
        &self,
        field: &str,
        mut schemes: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
        let declaration = match self.mac_widgets.as_deref() {
            Some(MacWidgets::Own(_)) => "host.macos.widgetBundle",
            Some(MacWidgets::Declared(_)) => "widgets",
            None => return Ok(()),
        };
        if schemes.any(|s| s.eq_ignore_ascii_case("exact3")) {
            return Err(format!(
                "The extension declared by {declaration} uses exact3. Choose another scheme in {field}."
            ));
        }
        Ok(())
    }

    pub fn declared_widgets(&self) -> Option<&crate::mac_widgets::MacWidgets> {
        match self.mac_widgets.as_deref()? {
            MacWidgets::Declared(widgets) => Some(widgets),
            MacWidgets::Own(_) => None,
        }
    }
}
