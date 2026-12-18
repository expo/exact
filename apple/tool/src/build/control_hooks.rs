use super::SwiftHooks;
use std::fmt::Write;

pub(super) const TEXT_INPUT_HINTS: &str = "  func applyTextInputHints(_ id: UInt32, _ input: TextInputView) -> Bool {\n\
    \x20   guard let snapshot, let r: ExactSceneFieldHints = snapshot.row(id, .fieldhints) else { return false }\n\
    \x20   let value = stringBytes { count in exact_snapshot_side_text(snapshot.raw, SceneTable.fieldhints.rawValue, UInt64(id), count) }\n\
    \x20   let colour = r.coloured != 0 ? packedControlColour(r.light, r.dark) : nil\n\
    \x20   input.textInputSetPlaceholder(value, colour: colour)\n\
    \x20   var keyboard = field_keyboard(r.keyboard)\n\
    \x20   var correction: UITextAutocorrectionType = r.correction_off != 0 ? .no : .default\n\
    \x20   if let field = input as? UITextField { searchKeyboardDefaults(field, &keyboard, &correction) }\n\
    \x20   return input.textInputApplyTraits(\n\
    \x20     field_capitalization(r.capitalization),\n\
    \x20     r.keyboard == 1 ? UIView(frame: .zero) : nil, keyboard,\n\
    \x20     field_returnkey(r.returnkey), fieldContent(r.content),\n\
    \x20     correction, r.spelling_off != 0 ? .no : .default,\n\
    \x20     r.secure != 0)\n\
    \x20 }\n";

pub fn standalone_search_hooks() -> String {
    let hooks = SwiftHooks {
        field: true,
        native_hints: true,
        ..SwiftHooks::default()
    };
    let mut out = format!("import UIKit\nextension SessionView {{\n{TEXT_INPUT_HINTS}}}\n");
    hooks.emit_search_field_hooks(&mut out);
    hooks.emit_control_hooks(&mut out);
    out
}

const SEARCH_FIELD_HOOKS: &str = "\
@MainActor func singleLineFieldType(_ view: SessionView, _ id: UInt32, _ flags: UInt32) -> UIView.Type? {
  if let held = view.views[id] as? UITextField,
    Swift.type(of: held) != SessionView.PlatformTextField.self
      && Swift.type(of: held) != SessionView.PlatformSearchField.self
  {
    return Swift.type(of: held)
  }
  if flags & SceneFlag.fieldBare == 0,
    let r: ExactSceneFieldHints = view.snapshot?.row(id, .fieldhints), r.search != 0
  {
    return SessionView.PlatformSearchField.self
  }
  return SessionView.PlatformTextField.self
}
@MainActor func prepareFieldTypeSwap(
  _ view: SessionView, _ snapshot: Snapshot, _ touched: Set<UInt32>,
  _ gates: inout Set<UInt32>, _ geometry: inout [UInt32], _ replaced: inout [UInt32]
) {
  for id in touched {
    guard let held = view.views[id] as? UITextField, !nativeSearchField(held),
      let n = snapshot.node(id), n.kind == SceneKind.field.rawValue,
      n.flags & SceneFlag.fieldMultiline == 0,
      let next = singleLineFieldType(view, id, n.flags), Swift.type(of: held) != next
    else { continue }
    gates.insert(id)
    geometry.append(id)
    replaced.append(id)
  }
}
";

impl SwiftHooks {
    pub(super) fn emit_search_field_hooks(&self, out: &mut String) {
        out.push_str(SEARCH_FIELD_HOOKS);
    }

    pub(super) fn emit_control_hooks(&self, out: &mut String) {
        if !self.radio_segments {
            out.push_str(
                r#"struct RadioGroups {
  @inline(__always) func dispose() {}
}
"#,
            );
        } else if self.scroll_touch {
            out.push_str("extension RadioSegments: SceneTapTarget {}\n");
        }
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
            View,
            Control,
            Picker,
        }
        use Face::*;
        let system = Some("type: .system");
        let controls = [
            (self.images, "image", "ImageView", None, View),
            (self.vectors, "svg", "VectorView", None, View),
            (self.button, "button", "Button", system, View),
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
                View => {}
            }
        }
        if self.field {
            types.push_str("  case SceneKind.field.rawValue:\n");
            out.push_str("@MainActor func installEditor(_ view: SessionView, _ child: UIView) {\n  if let field = child as? UITextField { view.installField(field) }\n");
            if self.textarea {
                let area = if self.growing_textarea {
                    "GrowingTextArea"
                } else {
                    "SceneTextArea"
                };
                let _ = writeln!(
                    types,
                    "    if node.flags & SceneFlag.fieldMultiline != 0 {{ return {area}.self }}"
                );
                out.push_str(
                    "  if let area = child as? SceneTextArea { view.installTextArea(area) }\n",
                );
            }
            if self.native_hints {
                types.push_str("    return singleLineFieldType(view, node.node, node.flags)\n");
            } else {
                types.push_str("    return (view.views[node.node] as? UITextField).map { Swift.type(of: $0) } ?? SessionView.PlatformTextField.self\n");
            }
            out.push_str("}\n");
        }
        if !types.is_empty() {
            let _ = writeln!(out, "@MainActor func selectedViewType(_ view: SessionView, _ node: ExactSceneNode) -> UIView.Type? {{
  switch node.kind {{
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

#[test]
fn only_native_fields_emit_search_field_hooks() {
    for (field, native_hints, padded_fields) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (true, true, true),
    ] {
        let mut hooks = String::new();
        SwiftHooks {
            field,
            native_hints,
            padded_fields,
            ..SwiftHooks::default()
        }
        .emit(&mut hooks);
        let expected = field && native_hints;
        assert_eq!(
            hooks.contains("func singleLineFieldType("),
            expected,
            "field={field} native_hints={native_hints}"
        );
        assert_eq!(
            hooks.contains("return singleLineFieldType(view, node.node, node.flags)"),
            expected,
            "field={field} native_hints={native_hints}"
        );
        assert_eq!(
            hooks.contains("func prepareFieldTypeSwap("),
            expected,
            "field={field} native_hints={native_hints}"
        );
        assert_eq!(
            hooks.contains("typealias PlatformSearchField = UISearchTextField"),
            field && !padded_fields,
            "field={field} padded_fields={padded_fields}"
        );
    }
}
