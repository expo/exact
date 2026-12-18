use super::SwiftHooks;
use std::fmt::Write;

impl SwiftHooks {
    pub(super) fn emit_textarea_type(&self, out: &mut String) {
        let class = if self.growing_textarea {
            "GrowingTextArea"
        } else {
            "SceneTextArea"
        };
        let _ = writeln!(out, "@MainActor @inline(__always) func textAreaViewType(_ view: SessionView) -> UIView.Type? {{ {class}.self }}");
    }

    pub(super) fn emit_control_hooks(&self, out: &mut String) {
        if self.select_control {
            let deliver = if self.captured_shown || self.canvas_field_events {
                "guard let shown = snapshot.shown(target) else { return }; var t = shown.target; var queued = false; let ok = Array(value.utf8).withUnsafeBufferPointer { exact_session_text(session, &t, shown.authority.raw, $0.baseAddress, $0.count, &queued) }; if !ok { refuse(sessionError()) }; if queued { runPosted(shown: true) }"
            } else {
                "var t = target; let ok = Array(value.utf8).withUnsafeBufferPointer { exact_session_text(session, &t, $0.baseAddress, $0.count) }; if !ok { refuse(sessionError()) }; runPosted()"
            };
            let _ = writeln!(
                out,
                "@MainActor @inline(__always) func selectViewType(_ view: SessionView) -> UIView.Type? {{ SceneSelect.self }}\n                 @MainActor @inline(__always) func makeSelectViewHook(_ view: SessionView, _ type: UIView.Type) -> UIView? {{ guard type == SceneSelect.self else {{ return nil }}; let s = SceneSelect(type: .system); s.host = view; return s }}\n                 @MainActor @inline(__always) func selectFaceHook(_ view: SessionView, _ id: UInt32) {{ view.syncSelectFace(id) }}\n                 @MainActor @inline(__always) func resetRecycledSelectHook(_ view: SessionView, _ child: UIView) {{ view.resetRecycledSelect(child) }}\n                 extension SessionView {{ func deliverSelectValue(_ id: UInt32, _ value: String) {{ guard let session, let snapshot, let n = snapshot.node(id), !snapshot.inert(n.node), n.flags & SceneFlag.disabled == 0 else {{ return }}; let target = ExactSceneTarget(revision: snapshot.header.revision, node: n.node, generation: n.generation); {deliver} }} }}"
            );
        }
        let mut pickers = Vec::new();
        if self.file_picker {
            out.push_str(
                "@MainActor @inline(__always) func filePickerType(_ view: SessionView) -> UIView.Type? { SceneFilePicker.self }\n\
                 @MainActor @inline(__always) func filePickerFace(_ view: SessionView, _ id: UInt32) { (view.views[id] as? SceneFilePicker)?.apply(view, id) }\n",
            );
            pickers.push("child is SceneFilePicker".to_owned());
        }
        if self.date_picker.any() {
            let kinds = [
                (self.date_picker.day, "date", "SceneDatePicker"),
                (self.date_picker.time, "time", "SceneTimePicker"),
            ]
            .into_iter()
            .filter(|(enabled, _, _)| *enabled);
            out.push_str("@MainActor func datePickerType(_ view: SessionView, _ kind: UInt32) -> UIView.Type? {\n");
            for (_, kind, class) in kinds.clone() {
                let _ = writeln!(
                    out,
                    "  if kind == SceneKind.{kind}.rawValue {{ return {class}.self }}"
                );
            }
            out.push_str("  return nil\n}\n@MainActor func datePickerFace(_ view: SessionView, _ id: UInt32) {\n");
            for (_, _, class) in kinds {
                let _ = writeln!(out, "  (view.views[id] as? {class})?.apply(view, id)");
                pickers.push(format!("child is {class}"));
            }
            out.push_str("}\n");
        }
        if pickers.is_empty() {
            return;
        }
        let picker = pickers.join(" || ");
        let _ = writeln!(out, "@MainActor @inline(__always) func isSystemPicker(_ view: SessionView, _ child: UIView) -> Bool {{ {picker} }}");
    }
}

#[test]
fn only_content_sizing_selects_the_growing_editor() {
    for enabled in [false, true] {
        let mut hooks = String::new();
        SwiftHooks {
            field: true,
            textarea: true,
            growing_textarea: enabled,
            ..SwiftHooks::default()
        }
        .emit(&mut hooks);
        assert_eq!(hooks.contains("GrowingTextArea.self"), enabled);
    }
}
