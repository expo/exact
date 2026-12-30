//! The box lengths an Apple release can read without a generated case (LLP 1172.014 E7).
use crate::{Declaration, Links};
use alloc::boxed::Box;
use exact_core::style_ir::literal::{self, Baked, Literal};
use exact_core::style_ir::{CalcExpr, InsetLength, StylePropId, StyleValue as V};
use exact_plan::{BindingsRow, Plan, Value};

/// Key in the style record. Older releases with the full evaluator lack this reader.
pub const READER: &str = "box lengths v1";

pub fn parse(_: &Plan, binding: &BindingsRow, value: &Value) -> Option<Declaration> {
    let property = crate::rule_of(binding, None)?.style()?;
    let v = match value {
        Value::Number(n) => Literal::Number(*n),
        v => Literal::Str(v.as_str()?),
    };
    read(property, v).map(Declaration::Set)
}

/// A product without its own table can read a mounted literal directly.
pub fn mounted(_: &Plan, _: Links) -> Option<Box<dyn Baked>> {
    Some(Box::new(Lengths))
}

struct Lengths;
impl Baked for Lengths {
    fn get(&self, _: Option<u32>, property: StylePropId, _: bool, value: Literal<'_>) -> Option<V> {
        read(property, value)
    }

    fn paint(&self, _: u32, _: u16, _: Literal<'_>) -> Option<u32> {
        None
    }
}

fn read(property: StylePropId, value: Literal<'_>) -> Option<V> {
    if !property.accepts_math_input() || property == StylePropId::FONT_SIZE {
        return None;
    }
    let Literal::Str(text) = value else {
        return literal::value_in(property, value, None);
    };
    let text = text.trim_ascii();
    if let Some(number) = text.strip_suffix("rem") {
        let n = exact_num::css_f32(number)?;
        return property
            .accepts_font_relative(n)
            .then_some(V::Rem(n.to_bits()));
    }
    if let Some(number) = text.strip_suffix("em") {
        let n = exact_num::css_f32(number)?;
        return property
            .accepts_font_relative(n)
            .then_some(V::Em(n.to_bits()));
    }
    if let Some(number) = text.strip_suffix("px") {
        return literal::value_in(property, Literal::Number(exact_num::css_f64(number)?), None);
    }
    if let Some(percent) = text.strip_suffix('%') {
        let n = exact_num::css_f32(percent)?;
        if !property.accepts_font_relative(n) {
            return None;
        }
        let bits = literal::basis_points(percent.strip_prefix('-').unwrap_or(percent))?;
        return Some(V::Percent(if n < 0. { -bits } else { bits }));
    }
    if let Some(sum) = text.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        return calculation(sum.trim_ascii());
    }
    inset(text, 0)
}

fn inset(text: &str, adjustment: i32) -> Option<V> {
    let name = text.strip_prefix("env(")?.strip_suffix(')')?.trim_ascii();
    let edge = match name.strip_prefix("safe-area-inset-")? {
        "top" => 0,
        "right" => 1,
        "bottom" => 2,
        "left" => 3,
        _ => return None,
    };
    Some(V::Inset(InsetLength { adjustment, edge }))
}

/// The full linker keeps higher precision sums in a separate math table.
fn units(number: &str, scale: f64) -> Option<i32> {
    let n = exact_num::css_f64(number)?;
    let raw = (n * scale) as i32;
    (n == f64::from(n as f32) && n == f64::from(raw) / scale).then_some(raw)
}

fn calculation(sum: &str) -> Option<V> {
    let (first, sign, second) = match sum.split_once(" + ") {
        Some((a, b)) => (a, 1, b),
        None => {
            let (a, b) = sum.split_once(" - ")?;
            (a, -1, b)
        }
    };
    let (first, second) = (first.trim_ascii(), second.trim_ascii());
    let (base, length) = if let Some(px) = second.strip_suffix("px") {
        (first, units(px, 64.)?.checked_mul(sign)?)
    } else if sign == 1 {
        (second, units(first.strip_suffix("px")?, 64.)?)
    } else {
        return None;
    };
    if let Some(percent) = base.strip_suffix('%') {
        return Some(V::Calc(CalcExpr {
            length,
            basis_points: units(percent, 100.)?,
        }));
    }
    // A zero pixel term beside env() stays in the linker's math table.
    if length == 0 {
        return None;
    }
    inset(base, length)
}
