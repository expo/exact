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
                "@MainActor @inline(__always) func resetRecycledSelectHook(_ view: SessionView, _ child: UIView) {{ view.resetRecycledSelect(child) }}\n                 extension SessionView {{ func deliverSelectValue(_ id: UInt32, _ value: String) {{ guard let session, let snapshot, let n = snapshot.node(id), !snapshot.inert(n.node), n.flags & SceneFlag.disabled == 0 else {{ return }}; let target = ExactSceneTarget(revision: snapshot.header.revision, node: n.node, generation: n.generation); {deliver} }} }}"
            );
        }
        enum Face {
            Button,
            Control,
            Picker,
        }
        use Face::*;
        let system = Some("type: .system");
        let controls = [
            (self.button, "button", "Button", system, Button),
            (self.slider, "range", "Slider", None, Control),
            (self.select_control, "select", "Select", system, Control),
            (self.switch_control, "switch", "Switch", Some(""), Control),
            (self.file_picker, "file", "FilePicker", None, Picker),
            (self.date_picker.day, "date", "DatePicker", None, Picker),
            (self.date_picker.time, "time", "TimePicker", None, Picker),
        ];
        let mut types = String::new();
        let mut factories = String::new();
        let mut faces = String::new();
        let mut pickers = Vec::new();
        for (enabled, kind, class, args, face) in controls {
            if !enabled {
                continue;
            }
            let case = format!("  case SceneKind.{kind}.rawValue:");
            let _ = writeln!(types, "{case} return Scene{class}.self");
            if let Some(args) = args {
                let _ = writeln!(
                    factories,
                    "  if type == Scene{class}.self {{
    let control = Scene{class}({args})
    control.host = view
    return control
  }}"
                );
            }
            match face {
                Picker => {
                    let _ = writeln!(
                        faces,
                        "{case} (view.views[id] as? Scene{class})?.apply(view, id)"
                    );
                    pickers.push(format!("child is Scene{class}"));
                }
                Control => {
                    let _ = writeln!(faces, "{case} view.sync{class}Face(id)");
                }
                // Buttons and fields also update through controlFace outside a revision.
                Button => {}
            }
        }
        if !types.is_empty() {
            let _ = writeln!(out, "@MainActor func controlViewType(_ view: SessionView, _ kind: UInt32) -> UIView.Type? {{
  switch kind {{
{types}  default: return nil
  }}
}}");
        }
        if !factories.is_empty() {
            let _ = writeln!(out, "@MainActor func makeControlView(_ view: SessionView, _ type: UIView.Type) -> UIView? {{
{factories}  return nil
}}");
        }
        if !faces.is_empty() {
            let _ = writeln!(out, "@MainActor func applyControlFace(_ view: SessionView, _ id: UInt32, _ kind: UInt32) {{
  switch kind {{
{faces}  default: break
  }}
}}");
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
