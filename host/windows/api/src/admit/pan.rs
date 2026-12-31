//! Where Windows can follow a `pan`, and with which options (LLP 1271.005 D15).
use super::*;
use exact_core_plan::page_motion::only_pan_condition;
use exact_core_plan::presentation::{has_gesture, open_pans, starts_pan_at_side};

const CONTROL: &str =
    "Windows does not send `pan` from a text field, a slider or an `iframe`, because it takes the mouse itself. Put `pan` on a box beside it or around it.";

const RUN: &str =
    "Windows does not send `pan` from a `text` inside another `text`. Put it on the outer `text`, or put this `text` beside it in a `row`.";

const RELEASE: &str =
    "Windows sends `panrelease` and `pancancel` only from an element that has `pan`. Add `pan` with an action that takes `dx: number, dy: number`.";

const GESTURE: &str =
    "Windows does not run `gesture`. Move the element with `pan` and `panrelease`, or put buttons beside it that run the same action.";

const START: &str =
    "Windows starts a `pan` anywhere in its element. In place of `-exact-pan-start`, put `pan` on a narrow box at that side.";

const TOUCH: &str =
    "Windows reads `touch-action` on an element with `pan` and on a `canvas`. Move it to that element, or leave it out for Windows.";

const TOUCH_VALUE: &str =
    "Windows needs a literal `touch-action` beside `pan`: `auto`, `none`, `manipulation`, `pinch-zoom`, or directions such as `pan-y` or `pan-left pan-y`.";

impl Report<'_> {
    /// Refuse a drag that would not reach its element.
    pub(super) fn pan(&mut self, kind: NodeType, node: &NodesRow, site: AdmissionSite) {
        let handles = |event| exact_core_plan::handles(self.plan, node, event);
        let gesture = has_gesture(self.plan, node);
        let pans = handles(EventKind::Pan);
        let ends = handles(EventKind::Panrelease) || handles(EventKind::Pancancel);
        let range = kind == NodeType::Control
            && literal(self.plan, node, PropId::Type).is_none_or(|t| t == "range");
        let field = kind == NodeType::TextInput && !exact_core_plan::color_input(self.plan, node);
        let around = exact_core_plan::ancestor_nodes(self.plan, node.parent, node.arm);
        if gesture {
            self.refuse(GESTURE.into(), Some(site));
        } else if ends && !pans {
            self.refuse(RELEASE.into(), Some(site));
        }
        if starts_pan_at_side(self.plan, node) {
            self.refuse(START.into(), Some(site));
        }
        if pans && (field || range || kind == NodeType::WebView) {
            self.refuse(CONTROL.into(), Some(site));
        } else if pans && self.run(kind, &around) {
            self.refuse(RUN.into(), Some(site));
        }
    }

    /// Read a binding that belongs to a drag. False leaves it to the other rules.
    pub(super) fn pan_binding(
        &mut self,
        node: &NodesRow,
        binding: &BindingsRow,
        site: AdmissionSite,
    ) -> bool {
        if binding.is_prop(PropId::Dataset) {
            // `pan` above has named the first two.
            return has_gesture(self.plan, node)
                || starts_pan_at_side(self.plan, node)
                || only_pan_condition(self.plan, node);
        }
        if !binding.is_style(StyleId::TouchAction) {
            return false;
        }
        let value = exact_core_plan::literal_value(self.plan, binding);
        let value = value.as_ref().and_then(|v| v.as_str());
        let read = |v| matches!(v, "auto" | "none" | "manipulation") || open_pans(v).is_some();
        if !exact_core_plan::handles(self.plan, node, EventKind::Pan) {
            self.refuse(TOUCH.into(), Some(site));
        } else if !value.is_some_and(read) {
            self.refuse(TOUCH_VALUE.into(), Some(site));
        }
        true
    }
}
