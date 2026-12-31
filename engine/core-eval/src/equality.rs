//! When two values are equal, and the one form in which the core retains a value.

use crate::{expressions, ONE_NAN};
use alloc::vec::Vec;
use exact_plan::Value;

/// Canonical `Opcode::Eq` value equality (`LLP 1223.002` D1): IEEE-754 numbers
/// (`NaN === NaN` is `false`, `-0.0 === 0.0` is `true`), structural lists/records/options,
/// and exact UTF-16/UTF-8 strings. Returns `None` on mismatched value kinds.
pub fn equal(a: &Value, b: &Value) -> Option<bool> {
    expressions::compare::<false>(a, b)
}

/// Whether `a` and `b` are the same object: equal scalars (numbers by bits),
/// or one shared allocation (O(1)).
#[inline]
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.to_bits() == b.to_bits(),
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Unit, Value::Unit) | (Value::Option(None), Value::Option(None)) => true,
        (exact_plan::str_value!(), _) => Value::same_str(a, b),
        (Value::List(a), Value::List(b)) | (Value::Record(a), Value::Record(b)) => {
            exact_plan::Items::ptr_eq(a, b)
        }
        (Value::Option(Some(a)), Value::Option(Some(b))) => alloc::rc::Rc::ptr_eq(a, b),
        _ => false,
    }
}

/// Substitution preserves the sign of zero, including within records and lists.
pub fn equivalent(a: &Value, b: &Value) -> bool {
    expressions::compare::<true>(a, b) == Some(true)
}

pub(crate) fn any_number(value: &Value, test: impl Fn(f64) -> bool + Copy) -> bool {
    match value {
        Value::Number(n) => test(*n),
        Value::List(items) | Value::Record(items) => items.iter().any(|v| any_number(v, test)),
        Value::Option(Some(inner)) => any_number(inner, test),
        _ => false,
    }
}

/// A value as the core retains it: every NaN in it is the one NaN (LLP 1190 C10). A
/// value that holds no other NaN is returned as it is, without a copy, after one scan.
/// One that does is made again along the way to each such NaN alone: the number, and
/// each list, record and option that holds it. Every value beside that way is the
/// allocation it was, so an item of a list is the kept item still when another item of
/// the list holds a NaN.
pub fn one_nan(value: Value) -> Value {
    normalize(value, None)
}

pub(crate) fn normalize(value: Value, clean: Option<&exact_plan::Items>) -> Value {
    // Keep the scalar cases in the collection loop. Only containers recurse.
    #[inline(always)]
    fn changed(value: &Value, clean: Option<&exact_plan::Items>) -> Option<Value> {
        match value {
            Value::Number(n) if n.is_nan() && n.to_bits() != ONE_NAN => {
                Some(Value::Number(f64::from_bits(ONE_NAN)))
            }
            Value::List(items) => update(items, clean).map(Value::list),
            Value::Record(items) => update(items, clean).map(Value::record),
            Value::Option(Some(inner)) => in_option(inner, clean),
            _ => None,
        }
    }
    fn in_option(v: &Value, clean: Option<&exact_plan::Items>) -> Option<Value> {
        changed(v, clean).map(Value::some)
    }
    fn update(items: &exact_plan::Items, clean: Option<&exact_plan::Items>) -> Option<Vec<Value>> {
        if clean.is_some_and(|known| exact_plan::Items::ptr_eq(known, items)) {
            return None;
        }
        let mut rest = items.iter();
        let first = rest.find_map(|item| changed(item, clean))?;
        // No allocation until the first replacement. Keep the clean prefix intact.
        let mut out = Vec::with_capacity(items.len());
        out.extend_from_slice(&items[..items.len() - rest.len() - 1]);
        out.push(first);
        out.extend(rest.map(|item| changed(item, clean).unwrap_or_else(|| item.clone())));
        Some(out)
    }
    changed(&value, clean).unwrap_or(value)
}
