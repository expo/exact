//! The plan's rows of the dials that change while the app runs (LLP 1172.020 E3).

use contract_syntax::scope::{dial_name, dial_slot};
use contract_syntax::{Binding, Component, Expr};
use exact_kernel_style::StyleId;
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

    /// The `accent-color` of the root, for a design that sets `AccentColor`. A scene and a
    /// terminal read an accent that a dial changes through the root scope. The controls of Android,
    /// Linux and Windows read each accent there; iOS tints the window with it, and macOS its
    /// buttons. The web reads the formula from its style sheet.
    pub(crate) fn root_accent(&self) -> Option<&'static (StyleId, &'static str)> {
        let mut theme = self.theme.iter();
        let accent = theme.find(|e| e.role.as_deref() == Some("AccentColor"))?;
        let scoped = self.cx.native_scene || self.profile == crate::Profile::Terminal;
        if scoped && self.has_dials() && !accent.open.is_empty() {
            return Some(&(StyleId::AccentColor, "auto"));
        }
        matches!(
            self.cx.shortcut_platform,
            Some("android" | "linux" | "windows")
        )
        .then_some(&(StyleId::AccentColor, "AccentColor"))
    }
}

/// The root inherits from the design, so each `inherit` in its `accent-color` is the design's
/// `accent`. A host that has no scope at the root would show the accent of the built app.
pub(crate) fn inherit_accent(value: &mut Expr, accent: &str) {
    match value {
        Expr::Str(text, _) if matches!(text.trim(), "inherit" | "unset") => *text = accent.into(),
        Expr::Ternary(_, yes, no, _) => {
            inherit_accent(yes, accent);
            inherit_accent(no, accent);
        }
        Expr::Match { some, none, .. } => {
            inherit_accent(some, accent);
            inherit_accent(none, accent);
        }
        Expr::Let { body, .. } => inherit_accent(body, accent),
        _ => {}
    }
}
