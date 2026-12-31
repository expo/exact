//! `color(…)` as an argument of a surface, and the hosts that cannot pass it yet (LLP 1009 D3).
use crate::{CompileError, SourceMap};
use contract_syntax::Span;
use exact_core_plan::{surface_colour, surface_colours};
use exact_plan::Plan;

/// One refusal for each such argument that `target` cannot pass to its surface.
pub(crate) fn refusals(plan: &Plan, target: &str, map: Option<&SourceMap>) -> Vec<CompileError> {
    let mut errors = Vec::new();
    if !plan.has_surface_colors() {
        return errors;
    }
    for (index, node) in plan.nodes.iter().enumerate() {
        let args = node
            .surface
            .iter()
            .flat_map(|&id| plan.surface(id).args.iter());
        for arg in args {
            let Some(text) = surface_colour(plan, arg) else {
                continue;
            };
            let name = plan.str(plan.surface_arg(arg).name);
            let message = if !matches!(
                target,
                "web" | "android" | "ios" | "macos" | "linux" | "windows"
            ) {
                format!("`{name}=color(…)` passes a colour to a surface, which {target} does not do yet. The web, Android, iOS, macOS, Linux and Windows do. For {target}, keep the colours in the surface and pass a number or a boolean that says which to draw")
            } else if target != "web" && reads_the_host(plan, text) {
                format!("`{name}=color(\"{text}\")` names a token with a `-exact-platform-color()`, which only a surface on the web gets. For {target}, name a token whose colours the design writes, or a colour role")
            } else {
                continue;
            };
            errors.push(CompileError::from(contract_lower::LowerError {
                id: "surface-color-target",
                span: map
                    .and_then(|map| map.node(index))
                    .map_or(Span::default(), |(_, (span, _))| span),
                message,
            }));
        }
    }
    errors
}

/// Whether the token has a colour that the platform looks up by its own name, in some mode.
fn reads_the_host(plan: &Plan, text: &str) -> bool {
    surface_colours(plan, text)
        .flat_map(|colour| [Some(colour.value), colour.own])
        .flatten()
        .any(|css| css.contains("-exact-platform-color("))
}
