//! Link the scene's visibility and focus where a plan reads them (LLP 1212.003 D3).

use super::{canvas, core_product::Selected, origin::Origin, session_archive::SessionArchive};
use std::fmt::Write;

impl Selected {
    /// Link the page's visibility and the counts of its frames when the app reads them.
    pub(super) fn link_page(
        &self,
        (plan, manifest): (&exact_plan::Plan, &contract::Manifest),
        (worker, resident): (bool, bool),
        (session, canvas, origin): (
            Option<SessionArchive>,
            Option<canvas::Configuration>,
            Option<&Origin>,
        ),
        (header, registry): (&mut String, &mut String),
    ) {
        let frames = exact_core_plan::host_facts::reads_frames(plan);
        if frames || manifest.frame_health_core() {
            registry.push_str(include_str!("../../../frame-health/UIUpdateCounts.swift"));
            registry.push_str(include_str!("../../../frame-health/UpdateLink.swift"));
        }
        let account = origin.is_some_and(|origin| {
            origin.account.is_some() && (origin.archive.page || origin.archive.frame_counts)
        });
        let page = account
            || resident
            || session.is_some_and(|archive| archive.page)
            || canvas.is_some_and(|canvas| canvas.page);
        self.emit_page(page, frames, worker, account, header, registry);
    }

    pub(super) fn emit_page(
        &self,
        selected: bool,
        frames: bool,
        worker: bool,
        account: bool,
        header: &mut String,
        registry: &mut String,
    ) {
        let visibility = selected || frames || self.config.uikit.page || self.is_dynamic_core();
        if self.config.uikit.scene_capture {
            header.push_str("int32_t exact_session_screen_captured(void *, bool);\n");
            registry.push_str(include_str!("../../../page/ScreenCapture.swift"));
            if !visibility {
                registry.push_str("@MainActor func followPage(_: UIViewController, _ view: SessionView) { followScreenCapture(view) }\n");
            }
        }
        return_if!(!visibility);
        if account {
            registry.push_str(include_str!("../../../page/AccountPage.swift"));
        }
        let owner = if account {
            "account_view"
        } else if worker {
            "worker"
        } else {
            "session"
        };
        if frames {
            let attach = format!("exact_{owner}_frame_counts");
            writeln!(header, "bool {attach}(void *, const void *);").unwrap();
            header.push_str(
                "void *exact_frame_counts_create(void);
void exact_frame_counts_set(void *, uint32_t, uint32_t);
void exact_frame_counts_free(void *);
",
            );
            writeln!(registry, "let attachFrameCounts = {attach}").unwrap();
            registry.push_str(include_str!("../../../frame-health/WindowFrames.swift"));
        }
        let entry = format!("exact_{owner}_window_visibility");
        writeln!(header, "int32_t {entry}(void *, bool, bool);").unwrap();
        writeln!(registry, "let setSessionPage = {entry}").unwrap();
        registry.push_str(include_str!("../../../page/PageVisibility.swift"));
    }
}

#[cfg(test)]
mod tests {
    use super::super::core_product::{registered_product, Own};
    use super::super::session_archive::SessionArchive;

    #[test]
    fn only_a_frame_reader_links_the_window_counter() {
        for reads in [false, true] {
            let source = if reads {
                "type Counts = { late: number }\ncomponent App:\n  resource counts = exactFrames() as shape Counts\n  view:\n    text `${counts.late}`\n"
            } else {
                "component App:\n  view:\n    text \"Hello\"\n"
            };
            let plan = contract::compile(source).unwrap();
            let archive = SessionArchive::for_plan(&plan, false, None).unwrap_or_default();
            let own = registered_product(&plan, Own::Core, false, false);
            assert_eq!(archive.frame_counts, reads);
            let flags = own.config.product_rustflags();
            assert_eq!(flags.contains(&"exact_frame_counts"), reads);
            assert_eq!(flags.contains(&"exact_page"), reads);
            for worker in [false, true] {
                let (mut header, mut registry) = (String::new(), String::new());
                own.emit_page(
                    false,
                    archive.frame_counts,
                    worker,
                    false,
                    &mut header,
                    &mut registry,
                );
                assert_eq!(registry.contains("class WindowFrames"), reads);
                assert_eq!(header.contains("exact_frame_counts_set"), reads);
            }
        }
    }

    /// P9: only a plan that reads the scene links its observer.
    #[test]
    fn a_page_reader_or_a_live_source_links_the_scene() {
        let page = |field: &str, ty: &str| {
            format!("type Page = {{ {field}: {ty} }}\ncomponent App:\n  resource page = exactPage() as shape Page\n  view:\n    text `${{page.{field}}}`\n")
        };
        let live = "source title() -> string:\n  url \"https://rooms.example/title\"\n  live\ncomponent App:\n  resource room = title()\n  view:\n    text room\n";
        for (source, selected) in [
            (page("visibilityState", "string"), true),
            (page("hasFocus", "bool"), true),
            (page("liquidGlass", "bool"), false),
            (live.into(), true),
            (page("platform", "string"), false),
            (
                "component App:\n  view:\n    text \"Hello\"\n".into(),
                false,
            ),
        ] {
            let plan = contract::compile(&source).unwrap();
            let archive = SessionArchive::for_plan(&plan, false, None);
            assert_eq!(archive.is_some_and(|a| a.page), selected, "{source}");
            assert!(!archive.is_some_and(|a| a.wall_clock), "{source}");
            let mut own = registered_product(&plan, Own::Core, false, false);
            own.configure_plan_providers(&plan, &serde_json::Value::Null, (false, false, false))
                .unwrap();
            let glass = source.contains("liquidGlass");
            assert_eq!(
                own.config.product_rustflags().contains(&"exact_page_glass"),
                glass
            );
            let mut sources = Vec::new();
            own.link_screen_requests(
                "exact_session_",
                &mut String::new(),
                &mut String::new(),
                &mut sources,
            )
            .unwrap();
            assert_eq!(
                sources.iter().any(|p| p.ends_with("PageGlass.swift")),
                glass
            );
            for (worker, account, entry) in [
                (false, true, "exact_account_view_window_visibility"),
                (false, false, "exact_session_window_visibility"),
                (true, false, "exact_worker_window_visibility"),
            ] {
                let (mut header, mut registry) = (String::new(), String::new());
                own.emit_page(false, false, worker, account, &mut header, &mut registry);
                assert_eq!(header.contains(entry), selected, "{source}");
                assert_eq!(registry.contains("func followPage("), selected);
                assert_eq!(
                    registry.contains("exact_account_scene_state"),
                    selected && account
                );
                assert_eq!(header.is_empty() && registry.is_empty(), !selected);
            }
        }
    }
}
