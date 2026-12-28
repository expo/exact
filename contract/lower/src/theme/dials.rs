//! The plan's rows of the dials that change while the app runs (LLP 1172.020 E3).

use contract_syntax::scope::{dial_name, dial_slot};
use contract_syntax::{Binding, Component, Expr};
use exact_plan::{builder::PlanBuilder, DerivesId};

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

    /// A scene and a terminal read a changing accent through the root scope. The web
    /// reads the formula from its style sheet.
    pub(crate) fn needs_root_accent(&self) -> bool {
        (self.cx.native_scene || self.profile == crate::Profile::Terminal)
            && self.has_dials()
            && self
                .theme
                .iter()
                .any(|e| e.role.as_deref() == Some("AccentColor") && !e.open.is_empty())
    }
}
