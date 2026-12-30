//! Pure top-level and property-access admission helpers for static web `app.ts` modules.
use oxc_ast::ast;
use std::collections::BTreeSet;

/// The names of the consts declared above, each checked already.
pub(super) type Known = BTreeSet<String>;

pub(super) fn check_pure_top_const_init(
    expr: &ast::Expression<'_>,
    known: &Known,
    table_bindings: &Known,
) -> Result<(), String> {
    let expr = expr.get_inner_expression();
    match expr {
        ast::Expression::BooleanLiteral(_)
        | ast::Expression::NullLiteral(_)
        | ast::Expression::NumericLiteral(_)
        | ast::Expression::BigIntLiteral(_)
        | ast::Expression::StringLiteral(_)
        | ast::Expression::RegExpLiteral(_)
        | ast::Expression::ArrowFunctionExpression(_)
        | ast::Expression::FunctionExpression(_) => Ok(()),
        ast::Expression::Identifier(id)
            if id.name == "undefined" || known.contains(id.name.as_str()) =>
        {
            Ok(())
        }
        ast::Expression::Identifier(id) => Err(format!(
            "a top-level const in app.ts reads `{}`, which is not a const declared above it in this file; declare it above, or compute the value inside a function",
            id.name
        )),
        ast::Expression::TemplateLiteral(tpl) => tpl
            .expressions
            .iter()
            .try_for_each(|e| check_pure_top_const_init(e, known, table_bindings)),
        ast::Expression::UnaryExpression(u) => {
            check_pure_top_const_init(&u.argument, known, table_bindings)
        }
        ast::Expression::BinaryExpression(b) => {
            check_pure_top_const_init(&b.left, known, table_bindings)?;
            check_pure_top_const_init(&b.right, known, table_bindings)
        }
        ast::Expression::ConditionalExpression(c) => {
            check_pure_top_const_init(&c.test, known, table_bindings)?;
            check_pure_top_const_init(&c.consequent, known, table_bindings)?;
            check_pure_top_const_init(&c.alternate, known, table_bindings)
        }
        ast::Expression::CallExpression(call) => {
            if let ast::Expression::StaticMemberExpression(m) = call.callee.get_inner_expression() {
                if matches!(m.object.get_inner_expression(), ast::Expression::Identifier(id) if id.name == "Object")
                    && m.property.name == "freeze"
                    && call.arguments.len() == 1
                {
                    if let Some(arg) = call.arguments[0].as_expression() {
                        return check_frozen_literal(arg, known, table_bindings);
                    }
                }
                if matches!(m.object.get_inner_expression(), ast::Expression::Identifier(id) if table_bindings.contains(id.name.as_str()))
                    && call.arguments.len() == 1
                {
                    // `table.<Record>(rows)` seals an immutable table handle; validate `rows`.
                    if let Some(arg) = call.arguments[0].as_expression() {
                        return check_table_rows_arg(arg, known, table_bindings);
                    }
                }
            }
            Err("top-level mutable or stateful initializer is forbidden in app.ts; use primitives, pure functions, or Object.freeze(...) literals".into())
        }
        _ => Err("top-level mutable collection/object is forbidden in app.ts; wrap constant literals in Object.freeze(...) or construct them inside functions".into()),
    }
}

fn check_table_rows_arg(
    expr: &ast::Expression<'_>,
    known: &Known,
    table_bindings: &Known,
) -> Result<(), String> {
    if let ast::Expression::CallExpression(call) = expr.get_inner_expression() {
        if let ast::Expression::StaticMemberExpression(m) = call.callee.get_inner_expression() {
            if matches!(m.object.get_inner_expression(), ast::Expression::Identifier(id) if id.name == "Array")
                && m.property.name == "from"
                && (1..=2).contains(&call.arguments.len())
            {
                let first = call.arguments[0].as_expression().ok_or_else(|| {
                    "spread inside top-level table.Array.from is forbidden in app.ts".to_owned()
                })?;
                check_frozen_literal(first, known, table_bindings)?;
                if let Some(second) = call.arguments.get(1) {
                    let mapper = second.as_expression().ok_or_else(|| {
                        "spread inside top-level table.Array.from is forbidden in app.ts".to_owned()
                    })?;
                    if !matches!(
                        mapper.get_inner_expression(),
                        ast::Expression::ArrowFunctionExpression(_)
                            | ast::Expression::FunctionExpression(_)
                    ) {
                        return Err(
                            "top-level Array.from inside table constructor requires a function literal mapper".into(),
                        );
                    }
                }
                return Ok(());
            }
        }
    }
    check_frozen_literal(expr, known, table_bindings)
}

fn check_frozen_literal(
    expr: &ast::Expression<'_>,
    known: &Known,
    table_bindings: &Known,
) -> Result<(), String> {
    const SPREAD: &str = "spread inside top-level Object.freeze literal is forbidden in app.ts";
    match expr.get_inner_expression() {
        ast::Expression::ArrayExpression(arr) => {
            for elem in &arr.elements {
                if matches!(elem, ast::ArrayExpressionElement::SpreadElement(_)) {
                    return Err(SPREAD.into());
                }
                if let Some(e) = elem.as_expression() {
                    check_frozen_literal(e, known, table_bindings)?;
                }
            }
        }
        ast::Expression::ObjectExpression(obj) => {
            for prop in &obj.properties {
                let ast::ObjectPropertyKind::ObjectProperty(p) = prop else {
                    return Err(SPREAD.into());
                };
                if p.computed {
                    return Err(
                        "computed key inside top-level Object.freeze literal is forbidden in app.ts"
                            .into(),
                    );
                }
                if matches!(p.kind, ast::PropertyKind::Get | ast::PropertyKind::Set) {
                    return Err(
                        "accessors inside top-level Object.freeze literal are forbidden in app.ts"
                            .into(),
                    );
                }
                check_frozen_literal(&p.value, known, table_bindings)?;
            }
        }
        other => return check_pure_top_const_init(other, known, table_bindings),
    }
    Ok(())
}

pub(super) fn check_top_const_decls(
    v: &ast::VariableDeclaration<'_>,
    known: &mut Known,
    table_bindings: &Known,
) -> Result<(), String> {
    if v.kind != ast::VariableDeclarationKind::Const {
        return Err("top-level mutable state (`let`/`var`) is forbidden in app.ts".into());
    }
    for d in &v.declarations {
        let init = d
            .init
            .as_ref()
            .ok_or_else(|| "top-level const in app.ts needs an initializer".to_owned())?;
        check_pure_top_const_init(init, known, table_bindings)?;
        if let ast::BindingPattern::BindingIdentifier(id) = &d.id {
            known.insert(id.name.to_string());
        }
    }
    Ok(())
}

pub(super) fn static_string_expr(expr: &ast::Expression<'_>) -> Option<String> {
    match expr.get_inner_expression() {
        ast::Expression::StringLiteral(s) => s.value.as_str().map(ToOwned::to_owned),
        ast::Expression::TemplateLiteral(tpl) if tpl.expressions.is_empty() => tpl
            .quasis
            .first()?
            .value
            .cooked
            .as_ref()?
            .as_str()
            .map(str::to_owned),
        ast::Expression::BinaryExpression(b) if b.operator == ast::BinaryOperator::Addition => {
            Some(static_string_expr(&b.left)? + &static_string_expr(&b.right)?)
        }
        _ => None,
    }
}

pub(super) fn is_forbidden_prop_name(name: &str) -> bool {
    matches!(
        name,
        "constructor"
            | "__proto__"
            | "prototype"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
    )
}

pub(super) fn is_math_ident(expr: &ast::Expression<'_>) -> bool {
    matches!(expr.get_inner_expression(), ast::Expression::Identifier(id) if id.name == "Math")
}

pub(super) fn is_object_or_reflect_ident(expr: &ast::Expression<'_>) -> bool {
    matches!(
        expr.get_inner_expression(),
        ast::Expression::Identifier(id) if matches!(id.name.as_str(), "Object" | "Reflect")
    )
}

pub(super) fn restricted_object(expr: &ast::Expression<'_>) -> bool {
    is_math_ident(expr) || is_object_or_reflect_ident(expr)
}

pub(super) fn key_name<'a>(key: &'a ast::PropertyKey<'_>) -> Option<&'a str> {
    match key {
        ast::PropertyKey::StaticIdentifier(id) => Some(id.name.as_str()),
        ast::PropertyKey::StringLiteral(s) => s.value.as_str(),
        _ => None,
    }
}

pub(super) fn check_object_pattern_purity(
    pat: &ast::ObjectPattern<'_>,
    rhs_is_math: bool,
) -> Result<(), String> {
    for prop in &pat.properties {
        if prop.computed {
            return Err("computed destructuring key is forbidden in app.ts".into());
        }
        if let Some(name) = key_name(&prop.key) {
            if is_forbidden_prop_name(name) {
                return Err(format!("app.ts cannot destructure property `{name}`"));
            }
            if rhs_is_math && name == "random" {
                return Err("app.ts cannot access `Math.random`".into());
            }
        }
    }
    Ok(())
}
