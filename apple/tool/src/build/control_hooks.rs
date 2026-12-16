use super::SwiftHooks;
use std::fmt::Write;

pub const SEARCH_FIELD_HOOKS: &str = "\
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
        if self.file_picker {
            out.push_str(
                "@MainActor @inline(__always) func filePickerType(_ view: SessionView) -> UIView.Type? { SceneFilePicker.self }\n\
                 @MainActor @inline(__always) func filePickerFace(_ view: SessionView, _ id: UInt32) { (view.views[id] as? SceneFilePicker)?.apply(view, id) }\n",
            );
        }
        if self.date_picker {
            out.push_str(
                "@MainActor @inline(__always) func datePickerType(_ view: SessionView) -> UIView.Type? { SceneDatePicker.self }\n\
                 @MainActor @inline(__always) func datePickerFace(_ view: SessionView, _ id: UInt32) { view.syncDatePicker(id) }\n",
            );
        }
        let picker = match (self.date_picker, self.file_picker) {
            (true, true) => "child is SceneDatePicker || child is SceneFilePicker",
            (true, false) => "child is SceneDatePicker",
            (false, true) => "child is SceneFilePicker",
            _ => return,
        };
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
