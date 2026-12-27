//! What the app's widgets need in the app itself: the saving of their values, and the reading of
//! what a person placed (LLP 1126.000 D8, D15).
use super::{BuildAction, Own, Selected};
use crate::build::widgets::{choices, declared};
use crate::{Failure, Result};
use contract::snapshot::{row_lists, timelines};
use std::path::{Path, PathBuf};

impl Selected {
    /// An app that carries its own bundle id has a watch app, and saves the values of its widgets.
    pub(in crate::build) fn select_companions(
        &mut self,
        action: &BuildAction<'_>,
        manifest: &contract::Manifest,
    ) -> Result<()> {
        self.select_watch(action, manifest)?;
        let bundled = matches!(
            action,
            BuildAction::LinkPath { .. } | BuildAction::LinkSimulatorApp
        );
        return_if!(!bundled || manifest.json.pointer("/widgets/0").is_none() => Ok(()));
        self.own.get_or_insert(Own::Core);
        self.config.uikit.widget_values = true;
        Ok(())
    }

    /// Whether the app sends values to its watch app, its widgets or its Live Activities. The
    /// session that does so runs on the main thread.
    pub(in crate::build) fn has_companions(&self) -> bool {
        self.watch_state.is_some()
            || self.config.uikit.widget_values
            || self.config.uikit.activities
    }

    /// Link what the app sends its watch app and its widgets.
    pub(in crate::build) fn link_companions(
        &mut self,
        app_dir: &Path,
        manifest: &contract::Manifest,
        plan: &exact_plan::Plan,
        registry: &mut String,
        sources: &mut Vec<PathBuf>,
    ) -> Result<()> {
        self.link_watch_state(registry, sources);
        return_if!(!self.config.uikit.widget_values => Ok(()));
        let entries = declared::entries(app_dir, manifest)?;
        let refused = |errors: Vec<_>| Failure::check(contract::format_compile_errors(&errors));
        let rows = timelines(&entries, plan).map_err(refused)?;
        let offered = row_lists(manifest, plan).map_err(refused)?;
        let widgets = manifest.widgets()?;
        // The files in the App Group, with the widgets that read them and the names of the values.
        *registry += "let widgetValues: [(file: String, kinds: [String], names: String)] = [\n";
        for row in rows {
            let names = [vec![row.value], row.resources].concat().join("\0");
            let kind = row.kind;
            *registry += &format!("  (\"{kind}.values\", [{kind:?}], {names:?}),\n");
        }
        for row in offered {
            let names = [vec![row.value], row.resources].concat().join("\0");
            let kinds = widgets.iter().filter(|widget| widget.offers(&row.kind));
            let kinds: Vec<_> = kinds.map(|widget| &widget.kind).collect();
            *registry += &format!("  (\"{}.rows\", {kinds:?}, {names:?}),\n", row.kind);
        }
        *registry += "]\n";
        let mut files = vec!["widgets/Values"];
        let placed = contract::placed_widgets(manifest, plan).map_err(refused)?;
        if !placed.is_empty() {
            let kinds = manifest.entity_kinds(&widgets)?;
            let read = widgets
                .iter()
                .filter(|widget| placed.contains(&widget.kind));
            let read: Vec<_> = read.collect();
            self.placed_widgets = Some(choices::placed(&read, &kinds));
            files.extend(["widgets/Placed", "widget/WidgetRows"]);
        }
        for file in files {
            sources.push(crate::root().join(format!("apple/{file}.swift")));
        }
        Ok(())
    }
}
