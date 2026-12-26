//! The saving of the values that `refresh` names, linked into the app (LLP 1126.000 D8).
use super::{BuildAction, Own, Selected};
use crate::build::widgets::declared;
use crate::{return_if, Failure, Result};
use contract::snapshot::timelines;
use std::path::{Path, PathBuf};

impl Selected {
    /// An app that carries its own bundle id saves the values of its widgets.
    pub(in crate::build) fn select_widget_values(
        &mut self,
        action: &BuildAction<'_>,
        manifest: &contract::Manifest,
    ) {
        let bundled = matches!(
            action,
            BuildAction::LinkPath { .. } | BuildAction::LinkSimulatorApp
        );
        return_if!(!bundled || manifest.json.pointer("/widgets/0").is_none() => ());
        self.own.get_or_insert(Own::Core);
        self.config.uikit.widget_values = true;
    }

    pub(in crate::build) fn link_widget_values(
        &self,
        app_dir: &Path,
        manifest: &contract::Manifest,
        plan: &exact_plan::Plan,
        registry: &mut String,
        sources: &mut Vec<PathBuf>,
    ) -> Result<()> {
        return_if!(!self.config.uikit.widget_values => Ok(()));
        let entries = declared::entries(app_dir, manifest)?;
        let rows = timelines(&entries, plan)
            .map_err(|errors| Failure::check(contract::format_compile_errors(&errors)))?;
        *registry += "let widgetValues: [(kind: String, names: String)] = [\n";
        for row in rows {
            let names = [vec![row.value], row.resources].concat().join("\0");
            *registry += &format!("  ({:?}, {names:?}),\n", row.kind);
        }
        *registry += "]\n";
        sources.push(crate::root().join("apple/widgets/Values.swift"));
        Ok(())
    }
}
