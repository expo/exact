//! Records built in expressions (LLP 1035.005.000 D3): `Shape(field=expr,
//! …)` names every field of a declared shape once, except one declared with
//! a literal default (`field: type = literal`), and `Shape(base, field=expr,
//! …)` copies `base` with the named fields replaced. Lowering reads the same
//! arguments (`contract-lower`'s `record`). An answer, a stored record and
//! a plan's conformance still need every field (expo/exact#3712).

use super::{checks, err, infer, Scope, Shapes, Ty, TypeError};
use contract_syntax::{Expr, File, Span};

/// Record each shape's defaulted fields, refusing a default its field's type
/// does not accept (unless `best_effort`, which skips bad defaults and keeps
/// registering the rest).
pub(crate) fn declare_defaults(
    file: &File,
    shapes: &mut Shapes,
    best_effort: bool,
) -> Result<(), TypeError> {
    for s in &file.shapes {
        for f in &s.fields {
            let Some(default) = &f.default else {
                continue;
            };
            if let Some((_, want)) = shapes.field(&s.name, &f.name) {
                let have = match infer(default, &Scope::default(), shapes) {
                    Ok(ty) => ty,
                    Err(_) if best_effort => continue,
                    Err(e) => return Err(e),
                };
                if !checks::accepts_expr(want, default, &have, &Scope::default(), shapes) {
                    if best_effort {
                        continue;
                    }
                    return err(
                        "type-argument",
                        format!(
                            "field `{}` of `{}` is `{want}`, and its default is `{have}`",
                            f.name, s.name
                        ),
                        default.span(),
                    );
                }
            }
            (shapes.defaults.entry(s.name.clone()).or_default())
                .insert(f.name.clone(), default.clone());
        }
    }
    Ok(())
}

/// The literal `Shape(…)` takes for `field` when it omits it.
pub fn default<'a>(shapes: &'a Shapes, shape: &str, field: &str) -> Option<&'a Expr> {
    shapes.defaults.get(shape)?.get(field)
}

/// `Shape(field=value, …)` (including `Shape()` when every field has a default),
/// not a copy `Shape(base, …)` or an ordinary function call.
pub fn constructs_shape(expr: &Expr, shapes: &Shapes) -> bool {
    matches!(
        expr,
        Expr::Call(name, args, _)
            if is_record_call(name, shapes)
                && args.iter().all(|a| matches!(a, Expr::NamedArg(..)))
    )
}

/// Every `(field, expr)` a record call supplies: its named arguments, plus any
/// omitted field's declared default when there is no positional base.
pub fn record_fields<'a>(
    shapes: &'a Shapes,
    shape: &str,
    args: &'a [Expr],
) -> Vec<(&'a str, &'a Expr)> {
    let mut out: Vec<(&'a str, &'a Expr)> = args
        .iter()
        .filter_map(|a| match a {
            Expr::NamedArg(n, v, _) => Some((n.as_str(), v.as_ref())),
            _ => None,
        })
        .collect();
    if base(args).is_none() {
        for (n, _) in shapes.map.get(shape).into_iter().flatten() {
            if let Some(v) = default(shapes, shape, n) {
                if !out.iter().any(|(m, _)| *m == n.as_str()) {
                    out.push((n.as_str(), v));
                }
            }
        }
    }
    out
}

/// The compiler shapes an app builds as it builds its own: the Media
/// Session's `MediaMetadata`, by the API's constructor (LLP 1098 D1), and a
/// textarea's `TextDecorations` with its spans (LLP 1114.007), a
/// Markdown node's `AtomFace` (LLP 1045.000 D2), and a capture's `clip=`
/// as Geometry's `DOMRect` (LLP 1020.002 D7).
pub const COMPILER_RECORDS: &[&str] = &[
    "MediaMetadata",
    "TextDecorations",
    "TextDecorationSpan",
    "AtomFace",
    "DOMRect",
];

/// Whether `name(…)` builds a record: a shape the app declares or one of
/// [`COMPILER_RECORDS`], never another compiler shape (`Router`,
/// `Geometry`) or a `fn`.
pub fn is_record_call(name: &str, shapes: &Shapes) -> bool {
    (shapes.declared.contains(name) || COMPILER_RECORDS.contains(&name))
        && !shapes.fns.contains_key(name)
}

/// The base a copy starts from (the one positional argument), if any.
pub fn base(args: &[Expr]) -> Option<&Expr> {
    args.first().filter(|a| !matches!(a, Expr::NamedArg(..)))
}

/// Type `shape(args)`: the shape, once every field is named exactly once
/// (or copied from a base) with a value of its type.
pub(crate) fn infer_record(
    shape: &str,
    args: &[Expr],
    span: Span,
    scope: &Scope,
    shapes: &Shapes,
) -> Result<Ty, TypeError> {
    let fields = &shapes.map[shape];
    let list = || {
        fields
            .iter()
            .map(|(f, _)| f.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let base = base(args);
    if let Some(stray) = args
        .iter()
        .skip(usize::from(base.is_some()))
        .find(|a| !matches!(a, Expr::NamedArg(..)))
    {
        return err(
            "type-record-base",
            format!(
                "`{shape}(…)` takes one positional argument, first: the `{shape}` it copies; every other argument is `field=value`"
            ),
            stray.span(),
        );
    }
    if let Some(b) = base {
        let t = infer(b, scope, shapes)?;
        let want = Ty::Record(shape.to_owned());
        if !checks::can_unify(&want, &t) {
            return err(
                "type-record-base",
                format!(
                    "`{shape}(base, …)` copies a `{shape}`, given `{t}`{}",
                    nominal_note(&want, &t, shapes)
                ),
                b.span(),
            );
        }
    }
    let mut given: Vec<&str> = Vec::new();
    for arg in args {
        let Expr::NamedArg(name, value, at) = arg else {
            continue;
        };
        let Some((_, want)) = shapes.field(shape, name) else {
            return err(
                "type-record-unknown-field",
                format!("`{shape}` has no field `{name}`; its fields are {}", list()),
                *at,
            );
        };
        if given.contains(&name.as_str()) {
            return err(
                "type-record-duplicate",
                format!("`{name}` is given twice in `{shape}(…)`"),
                *at,
            );
        }
        given.push(name);
        let t = infer(value, scope, shapes)?;
        if !checks::accepts_expr(want, value, &t, scope, shapes) {
            return err(
                "type-argument",
                format!(
                    "field `{name}` of `{shape}` is `{want}`, given `{t}`{}",
                    nominal_note(want, &t, shapes)
                ),
                value.span(),
            );
        }
    }
    if base.is_none() {
        let missing: Vec<&str> = fields
            .iter()
            .map(|(f, _)| f.as_str())
            .filter(|f| !given.contains(f) && default(shapes, shape, f).is_none())
            .collect();
        if !missing.is_empty() {
            return err(
                "type-record-missing",
                format!(
                    "`{shape}(…)` names every field without a default, and {} {} missing: declare `field: type = literal` to default one; `{shape}(base, field=value)` copies the rest from `base`",
                    missing
                        .iter()
                        .map(|f| format!("`{f}`"))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if missing.len() == 1 { "is" } else { "are" }
                ),
                span,
            );
        }
    }
    Ok(Ty::Record(shape.to_owned()))
}

const NOMINAL_SHAPE_NOTE: &str = ". The two shapes have the same fields and are distinct types.";

/// Explain a mismatch between distinct app-declared shapes with identical fields.
pub(crate) fn nominal_note(a: &Ty, b: &Ty, shapes: &Shapes) -> &'static str {
    if has_same_field_mismatch(a, b, shapes) {
        NOMINAL_SHAPE_NOTE
    } else {
        ""
    }
}

/// Whether distinct shapes with identical fields occupy the same position in two types.
fn has_same_field_mismatch(a: &Ty, b: &Ty, shapes: &Shapes) -> bool {
    match (a, b) {
        (Ty::Record(na), Ty::Record(nb)) => {
            na != nb
                && shapes.declared.contains(na)
                && shapes.declared.contains(nb)
                && same_fields(na, nb, shapes)
        }
        (Ty::Option(a), Ty::Option(b)) | (Ty::List(a), Ty::List(b)) => {
            has_same_field_mismatch(a, b, shapes)
        }
        (Ty::Action(pa), Ty::Action(pb)) if pa.len() == pb.len() => pa
            .iter()
            .zip(pb)
            .any(|(a, b)| has_same_field_mismatch(a, b, shapes)),
        _ => false,
    }
}

fn same_fields(a: &str, b: &str, shapes: &Shapes) -> bool {
    let (Some(fa), Some(fb)) = (shapes.map.get(a), shapes.map.get(b)) else {
        return false;
    };
    if fa.len() != fb.len() {
        return false;
    }
    if fa == fb {
        return true;
    }
    let mut sa: Vec<_> = fa.iter().collect();
    let mut sb: Vec<_> = fb.iter().collect();
    sa.sort_by(|x, y| x.0.cmp(&y.0));
    sb.sort_by(|x, y| x.0.cmp(&y.0));
    sa == sb
}

#[cfg(test)]
mod tests {
    use super::NOMINAL_SHAPE_NOTE;
    use crate::{check, infer, Ref, Scope, Shapes, Ty, TypeError};

    fn fail(src: &str) -> TypeError {
        let file = contract_syntax::parse(src).unwrap();
        check(&file, |_| false)
            .map(|_| ())
            .expect_err("expected refusal")
    }

    #[test]
    fn from_decls_keeps_valid_defaults_after_a_bad_one() {
        let file = contract_syntax::parse(
            "shape Bad\n  n: number = \"wrong\"\n  ok: bool = true\nshape Good\n  tag: string = \"x\"\ncomponent App\n  view\n    text \"\"\n",
        )
        .unwrap();
        let shapes = Shapes::from_decls(&file);
        assert!(super::default(&shapes, "Bad", "n").is_none());
        assert!(super::default(&shapes, "Bad", "ok").is_some());
        assert!(super::default(&shapes, "Good", "tag").is_some());
    }

    #[test]
    fn public_infer_explains_nominal_mismatches_without_source_ids() {
        let file = contract_syntax::parse(
            "component App\n  derive choice = true ? a : b\n  view\n    text \"ok\"\n",
        )
        .unwrap();
        let mut shapes = Shapes::default();
        let mut scope = Scope::default();
        for (i, (name, shape)) in [("a", "USD"), ("b", "EUR")].into_iter().enumerate() {
            shapes.declared.insert(shape.into());
            shapes
                .map
                .insert(shape.into(), vec![("amount".into(), Ty::Number)]);
            scope.push(vec![(
                name.into(),
                Ref::Local(i as u32),
                Ty::Record(shape.into()),
            )]);
        }
        let error = infer(&file.components[0].derives[0].expr, &scope, &shapes).unwrap_err();
        assert_eq!(error.id, "type-branches", "{error}");
        assert!(error.message.ends_with(NOMINAL_SHAPE_NOTE), "{error}");
    }

    #[test]
    fn list_search_mismatches_explain_nominal_shapes() {
        for method in ["includes", "indexOf"] {
            let error = fail(&format!(
                "shape USD\n  amount: number\nshape EUR\n  amount: number\ncomponent App\n  state xs = [USD(amount=1)]\n  view\n    text `${{xs.{method}(EUR(amount=2))}}`\n"
            ));
            assert_eq!(error.id, "type-argument", "{error}");
            assert!(error.message.ends_with(NOMINAL_SHAPE_NOTE), "{error}");
        }
    }

    #[test]
    fn nominal_shape_hint_fires_only_on_actual_type_mismatches() {
        let shapes = "shape USD\n  amount: number\nshape EUR\n  amount: number\n";

        for (src, id) in [
            (
                format!("{shapes}component App\n  view\n    text formatNumber(1.5, \"currency\", 2)\n"),
                "type-format-style",
            ),
            (
                format!("{shapes}component App\n  view\n    text formatNumber(1.5, \"currency\", \"XYZ\")\n"),
                "type-format-style",
            ),
            (
                format!("{shapes}component App\n  view\n    text formatNumber(1)\n"),
                "type-arity",
            ),
            (
                format!("{shapes}component App\n  props\n    value: Missing\n  view\n    text \"ok\"\n"),
                "type-unknown",
            ),
            (
                "shape asc\n  id: string\nshape desc\n  id: string\ncomponent App\n  state xs = [asc(id=\"a\")]\n  view\n    text `${sortBy(xs, x => x.id, \"up\").length}`\n"
                    .to_string(),
                "type-argument",
            ),
            (
                format!("{shapes}component App\n  state eur = EUR(amount=1)\n  derive bad = USD(amount=eur)\n  view\n    text \"ok\"\n"),
                "type-argument",
            ),
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  state eur = EUR(amount=1)\n  derive bad = usd + eur\n  view\n    text \"ok\"\n"),
                "type-operand",
            ),
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  state eurs = [EUR(amount=1)]\n  derive bad = true ? usd : eurs\n  view\n    text \"ok\"\n"),
                "type-branches",
            ),
        ] {
            let e = fail(&src);
            assert_eq!(e.id, id, "{src}\n{e}");
            assert!(
                !e.message.contains(NOMINAL_SHAPE_NOTE),
                "unexpected nominal hint for {id}: {e}"
            );
        }

        // Actual type mismatches between distinct declared shapes with identical fields get the hint.
        for (src, id) in [
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  view\n    Show(v=usd)\ncomponent Show\n  props\n    v: EUR\n  view\n    text `${{v.amount}}`\n"),
                "type-prop",
            ),
            (
                format!("{shapes}component App\n  provide\n    v = USD(amount=1)\n  view\n    Show()\ncomponent Show\n  inject\n    v: EUR\n  view\n    text `${{v.amount}}`\n"),
                "type-provide",
            ),
            (
                format!("{shapes}component App\n  state eur = EUR(amount=1)\n  action set\n    eur = USD(amount=2)\n  view\n    button \"go\" press=set\n"),
                "type-assign",
            ),
            (
                format!("{shapes}component App\n  state eur: EUR = USD(amount=1)\n  view\n    text `${{eur.amount}}`\n"),
                "type-state-initializer",
            ),
            (
                format!("{shapes}fn take(v: EUR): number = v.amount\ncomponent App\n  state usd = USD(amount=1)\n  view\n    text `${{take(usd)}}`\n"),
                "type-argument",
            ),
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  action take(v: EUR)\n    usd = USD(amount=v.amount)\n  view\n    button \"go\" press=take(usd)\n"),
                "type-argument",
            ),
            (
                format!("{shapes}shape Box\n  item: EUR\ncomponent App\n  state usd = USD(amount=1)\n  derive b = Box(item=usd)\n  view\n    text `${{b.item.amount}}`\n"),
                "type-argument",
            ),
            (
                format!("{shapes}component App\n  state eur = EUR(amount=1)\n  derive copy = USD(eur, amount=2)\n  view\n    text `${{copy.amount}}`\n"),
                "type-record-base",
            ),
            (
                format!("{shapes}component App\n  state a = [USD(amount=1)]\n  state b = [EUR(amount=1)]\n  derive both = a.concat(b)\n  view\n    text `${{both.length}}`\n"),
                "type-argument",
            ),
            (
                format!("{shapes}component App\n  state xs = [USD(amount=1), EUR(amount=2)]\n  view\n    text `${{xs.length}}`\n"),
                "type-list-item",
            ),
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  state eur = EUR(amount=1)\n  derive pick = true ? usd : eur\n  view\n    text `${{pick.amount}}`\n"),
                "type-branches",
            ),
            (
                format!("{shapes}component App\n  state usd = USD(amount=1)\n  state eur = EUR(amount=1)\n  derive same = usd == eur\n  view\n    text `${{same}}`\n"),
                "type-operand",
            ),
            (
                format!("{shapes}component App\n  resource a = load() as shape USD\n  resource b = load() as shape EUR\n  view\n    text `${{a.amount}} ${{b.amount}}`\n"),
                "type-source-signature",
            ),
            (
                format!("{shapes}fn convert(v: USD): EUR = v\ncomponent App\n  view\n    text \"ok\"\n"),
                "type-fn-return",
            ),
            (
                "shape Left\n  a: number\n  b: string\nshape Right\n  b: string\n  a: number\ncomponent App\n  state xs = [Left(a=1, b=\"x\"), Right(b=\"y\", a=2)]\n  view\n    text `${xs.length}`\n"
                    .to_string(),
                "type-list-item",
            ),
        ] {
            let e = fail(&src);
            assert_eq!(e.id, id, "{src}\n{e}");
            assert!(
                e.message.ends_with(NOMINAL_SHAPE_NOTE),
                "expected nominal hint for {id}: {e}"
            );
        }
    }
}
