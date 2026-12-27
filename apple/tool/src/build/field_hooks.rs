//! What the fields of an app link.
use super::super::{captured_inputs, core_archive::CoreArchivePlan, SwiftFiles};
use super::SwiftHooks;
use crate::selection;
use exact_plan::Plan;
use std::path::PathBuf;

/// The app and the host whose fields are selected.
pub(in super::super) struct FieldScope<'a> {
    pub plan: &'a Plan,
    pub app: &'a str,
    /// An edit can add any field to the running app.
    pub reloadable: bool,
    pub canvas: bool,
    pub origin: bool,
    pub account: bool,
    pub simulator: bool,
}

impl SwiftHooks {
    /// Selects the hooks and adds the sources. Returns whether the host links the `textarea`.
    pub(in super::super) fn select_fields(
        &mut self,
        config: &mut CoreArchivePlan,
        scope: FieldScope<'_>,
        sources: &mut Vec<PathBuf>,
    ) -> bool {
        let FieldScope {
            plan,
            app,
            reloadable,
            canvas,
            origin,
            account,
            simulator,
        } = scope;
        let enabled = |test: fn(&Plan) -> bool| reloadable || test(plan);
        config.field_length = (!origin || account) && enabled(selection::field_length);
        config.field_graphemes = config.field_length && enabled(selection::field_graphemes);
        self.field_length = self.field && config.field_length;
        self.padded_fields = self.field && enabled(selection::field_insets);
        self.spaced_fields = self.field && enabled(selection::spaced_field);
        let textarea = self.field && enabled(selection::textarea);
        self.field_decorations = config.uikit.field_decorations;
        self.decoration_checks = simulator && app == "field-decorations" && self.field_decorations;
        if simulator {
            let pads_runs = enabled(exact_core_plan::pads_runs);
            self.select_text_checks(app, config, pads_runs, sources);
        }
        config.uikit.keyboard_accessory = textarea && enabled(selection::keyboard_accessory);
        sources.swift(
            config.uikit.keyboard_accessory,
            "keyboard/TextAreaAccessory",
        );
        self.growing_textarea = textarea && enabled(selection::growing_textarea);
        sources.swift(
            textarea && enabled(selection::textarea_dismissal),
            "swift/TextAreaDismissal",
        );
        self.field_selection = self.field && enabled(selection::field_selection);
        config.selection_events = self.field_selection;
        self.selection_actions = self.field && enabled(selection::selection_actions);
        sources.swift(self.selection_actions, "scene/ActionButtons");
        sources.swift(self.selection_actions, "selection/SelectionActions");
        config.writing_suggestions = self.select_typing(plan, reloadable);
        config.composition =
            self.field && captured_inputs::add_composition_sources(sources, plan, reloadable);
        let paste = reloadable && !canvas && !origin;
        self.textarea = textarea;
        self.select_paste(plan, paste, sources);
        (config.paste, config.paste_html) = (self.paste, self.paste_html);
        textarea
    }
}

#[test]
fn keyboard_accessory_links_only_for_the_opt_in_or_reload() {
    for (attribute, reloadable, expected) in [
        ("", false, false),
        (r#"enterkeyhint="done""#, false, false),
        (r#"-exact-keyboard-accessory="done""#, false, true),
        ("", true, true),
    ] {
        let plan = contract::compile(&format!(
            "component App:\n  view:\n    textarea aria-label=\"Words\" {attribute}\n"
        ))
        .unwrap();
        let mut config = CoreArchivePlan::default();
        let mut sources = Vec::new();
        SwiftHooks {
            field: true,
            ..Default::default()
        }
        .select_fields(
            &mut config,
            FieldScope {
                plan: &plan,
                app: "words",
                reloadable,
                canvas: false,
                origin: false,
                account: false,
                simulator: false,
            },
            &mut sources,
        );
        assert_eq!(config.uikit.keyboard_accessory, expected);
        assert_eq!(
            sources
                .iter()
                .any(|p| p.ends_with("TextAreaAccessory.swift")),
            expected
        );
    }
}
