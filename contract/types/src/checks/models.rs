//! `send shown = loadModel("world", "stage", url)` and `send shown = unloadModel("world", "stage")`
//! (LLP 1183.007 L6).

use super::{err, infer, Scope, Shapes, Ty, TypeError};
use contract_syntax::{Expr, Span};

/// The parameter types of either send: the canvas whose game reserves the place, the place, and
/// for a load the URL of the converted model.
pub(crate) fn send(
    source: &str,
    args: &[Expr],
    scope: &Scope,
    shapes: &Shapes,
    result: &Ty,
    span: Span,
) -> Result<Vec<Ty>, TypeError> {
    let usage = if source == exact_plan::LOAD_MODEL_SEND {
        "`loadModel` takes the name of the game's canvas as a literal, the name of a place and the URL of a converted model: `send shown = loadModel(\"world\", \"stage\", url)`"
    } else {
        "`unloadModel` takes the name of the game's canvas as a literal and the name of a place: `send shown = unloadModel(\"world\", \"stage\")`"
    };
    for arg in args {
        if matches!(arg, Expr::NamedArg(..)) || infer(arg, scope, shapes)? != Ty::String {
            return err("type-model-argument", usage, arg.span());
        }
    }
    if *result != Ty::Bool {
        return err(
            "type-model-argument",
            "`loadModel` answers `true` once the model is on the device, and `unloadModel` answers `false`: declare `mutation shown as shape bool`",
            span,
        );
    }
    Ok(vec![Ty::String; args.len()])
}
