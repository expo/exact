//! The plan's rows of the dials that change while the app runs (LLP 1172.020 E3).

use crate::sites::Origin;
use contract_syntax::scope::{dial_name, dial_slot};
use contract_syntax::{Binding, Component, Expr};
use exact_kernel_style::StyleId;
use exact_plan::{builder::PlanBuilder, BindingKind, BindingsRow, DerivesId};

/// The `dials` row of `derive`, when it is a dial's.
pub(crate) fn declare(b: &mut PlanBuilder, root: &Component, derive: &Binding, id: DerivesId) {
    let Some(name) = dial_name(&derive.name) else {
        return;
    };
    let slot = dial_slot(name);
    let state = root.states.iter().find(|s| s.name == slot);
    if let Some(Expr::Number(initial, _)) = state.map(|s| &s.expr) {
        b.dial(name, id, *initial);
    }
}

impl crate::Lowerer<'_> {
    /// Whether the app can change a dial of its design. A snapshot cannot.
    pub(crate) fn has_dials(&self) -> bool {
        let mut derives = self.root.derives.iter();
        derives.any(|b| dial_name(&b.name).is_some())
    }

    /// Give the root of a scene the design's accent where that follows a dial. A host reads the
    /// accent of the built app once, and takes one that changes from an `accent-color`. The web
    /// has the formula in its style sheet.
    pub(crate) fn root_accent(
        &mut self,
        bindings: &mut Vec<BindingsRow>,
        origins: &mut Option<Vec<Origin>>,
    ) {
        let accent = |e: &super::ThemeEntry| e.role.as_deref() == Some("AccentColor");
        if !(self.cx.native_scene && self.has_dials())
            || (bindings.iter())
                .any(|b| b.kind == BindingKind::Style && b.id == StyleId::AccentColor as u16)
            || !(self.theme.iter()).any(|e| accent(e) && !e.open.is_empty())
        {
            return;
        }
        let auto = self.fixed(true, "auto");
        bindings.push(crate::style_row(StyleId::AccentColor, auto, crate::IMPLIED));
        if let Some(origins) = origins {
            origins.push(Origin::Tag);
        }
    }
}
