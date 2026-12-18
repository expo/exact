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
                "@MainActor @inline(__always) func makeSelectViewHook(_ view: SessionView, _ type: UIView.Type) -> UIView? {{ guard type == SceneSelect.self else {{ return nil }}; let s = SceneSelect(type: .system); s.host = view; return s }}\n                 @MainActor @inline(__always) func resetRecycledSelectHook(_ view: SessionView, _ child: UIView) {{ view.resetRecycledSelect(child) }}\n                 extension SessionView {{ func deliverSelectValue(_ id: UInt32, _ value: String) {{ guard let session, let snapshot, let n = snapshot.node(id), !snapshot.inert(n.node), n.flags & SceneFlag.disabled == 0 else {{ return }}; let target = ExactSceneTarget(revision: snapshot.header.revision, node: n.node, generation: n.generation); {deliver} }} }}"
            );
        }
        let controls = [
            (self.slider, "range", "Slider", false),
            (self.select_control, "select", "Select", false),
            (self.switch_control, "switch", "Switch", false),
            (self.file_picker, "file", "FilePicker", true),
            (self.date_picker.day, "date", "DatePicker", true),
            (self.date_picker.time, "time", "TimePicker", true),
        ];
        let mut types = String::new();
        let mut faces = String::new();
        let mut pickers = Vec::new();
        for (enabled, kind, class, picker) in controls {
            if !enabled {
                continue;
            }
            let case = format!("  case SceneKind.{kind}.rawValue:");
            let _ = writeln!(types, "{case} return Scene{class}.self");
            if picker {
                let _ = writeln!(
                    faces,
                    "{case} (view.views[id] as? Scene{class})?.apply(view, id)"
                );
                pickers.push(format!("child is Scene{class}"));
            } else {
                let _ = writeln!(faces, "{case} view.sync{class}Face(id)");
            }
        }
        if types.is_empty() {
            return;
        }
        let _ = writeln!(out, "@MainActor func controlViewType(_ view: SessionView, _ kind: UInt32) -> UIView.Type? {{
  switch kind {{
{types}  default: return nil
  }}
}}
@MainActor func applyControlFace(_ view: SessionView, _ id: UInt32, _ kind: UInt32) {{
  switch kind {{
{faces}  default: break
  }}
}}");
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
