use super::lengths::{open_results, Source};
use super::*;

#[derive(Default)]
pub(crate) struct OpenLengths<'a> {
    pub fixed: Vec<(Value, Declaration)>,
    pub terms: Vec<(&'a str, &'a str, math::Source)>,
    pub unread: Vec<(&'a str, Missing<'a>)>,
}

pub(crate) enum Missing<'a> {
    Invalid,
    Whole,
    Part,
    Partial(&'a str),
    Template(&'a str),
}

/// Whether a text that can reach the `translate` of `binding` holds a percentage.
pub(crate) fn moves_by_percent(plan: &Plan, index: usize, binding: &BindingsRow) -> bool {
    let id = StyleId::TranslatePercent;
    binding.is_style(id)
        && open_results(plan, binding.expr, index, id)
            .into_iter()
            .any(|(source, _)| {
                matches!(source, Source::Literal(id) | Source::Part(id) if plan.str(id).contains('%'))
            })
}

/// A choice can return a complete literal on one arm and a live calculation
/// on another. Check and emit both with the same readers.
pub(crate) fn open_lengths<'a>(
    plan: &'a Plan,
    binding: &BindingsRow,
    index: usize,
    parse: exact_core_plan::StyleLink,
) -> OpenLengths<'a> {
    let mut out = OpenLengths::default();
    let Some(id) = binding.style_id().filter(|&id| is_length(id)) else {
        return out;
    };
    if let Some(pair) = fixed_length(plan, binding, parse) {
        out.fixed.push(pair);
        return out;
    }
    let live = crate::style_operand(id).is_some_and(|p| p.accepts_math_input());
    let font = id == StyleId::FontSize;
    for (source, kept) in open_results(plan, binding.expr, index, id) {
        let (text, suffix) = match source {
            Source::Literal(id) => {
                let text = plan.str(id);
                let value = Value::str(text);
                if !needs_link(plan, binding, &value) {
                    continue;
                }
                if let Some(decl @ Declaration::Set(_)) =
                    parse(plan, binding, &value).filter(lowers)
                {
                    out.fixed.push((value, decl));
                    continue;
                }
                if !names_function(text) && in_column(plan, binding, &value, Column::Web).is_none()
                {
                    continue;
                }
                (text, Missing::Whole)
            }
            Source::Template(head, tail) => {
                let (prefix, suffix) = (plan.str(head), plan.str(tail));
                if live {
                    let tree = if font {
                        calc::font_size_template(prefix, suffix)
                    } else {
                        math::link_segments();
                        calc::box_template(prefix, suffix)
                    };
                    if let Some(term) = tree
                        .map(math::Source::Template)
                        .filter(|s| s.lower(&mut Vec::new()).is_some())
                    {
                        out.terms.push((prefix, suffix, term));
                        continue;
                    }
                }
                (prefix, Missing::Template(suffix))
            }
            // The rest of a shared numeric reader's template must be fixed.
            Source::Partial(head, _, true) if live => (plan.str(head), Missing::Invalid),
            Source::Partial(head, tail, _) => (plan.str(head), Missing::Partial(plan.str(tail))),
            Source::Invalid(head) => (plan.str(head), Missing::Invalid),
            Source::Part(id) => {
                let text = plan.str(id);
                if !names_function(text) {
                    let value = Value::str(&format!("1{text}"));
                    if !needs_link(plan, binding, &value)
                        || !matches!(parse(plan, binding, &value), Some(Declaration::Set(_)))
                    {
                        continue;
                    }
                }
                (text, Missing::Part)
            }
            _ => continue,
        };
        if !kept {
            out.unread.push((text, suffix));
        }
    }
    out
}

/// Whether the math table of a product can hold the value.
pub(crate) fn lowers(value: &Declaration) -> bool {
    let Declaration::Set(StyleValue::Math(id)) = value else {
        return true;
    };
    let source = math::Source::Dimension(*id);
    source.lower(&mut Vec::new()).is_some()
}

/// The calculation a helper returns for constant arguments, when a product links it whole.
fn fixed_length(
    plan: &Plan,
    binding: &BindingsRow,
    parse: exact_core_plan::StyleLink,
) -> Option<(Value, Declaration)> {
    let value = exact_core_plan::fixed_template(plan, binding)?;
    let decl = parse(plan, binding, &value).filter(lowers)?;
    let whole = matches!(
        decl,
        Declaration::Set(StyleValue::Math(_) | StyleValue::Inset(_))
    );
    (whole
        || binding.is_style(StyleId::LineHeight)
        || value.as_str().and_then(calc::math_function).is_some())
    .then_some((value, decl))
}

/// Whether the first parenthesis in `text` opens a CSS length function.
fn names_function(text: &str) -> bool {
    let name = text
        .split_once('(')
        .and_then(|(before, _)| before.rsplit(|c: char| !c.is_ascii_alphanumeric()).next());
    name.is_some_and(|name| {
        ["calc", "min", "max", "clamp", "env", "var"]
            .iter()
            .any(|function| function.eq_ignore_ascii_case(name))
    })
}
