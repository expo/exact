//! Type compatibility at a package view's prop and event boundaries.

use crate::Ty;
use std::num::NonZeroU32;

/// Whether a view prop declared as `decl` accepts a value of type `ty`.
pub fn fits(decl: &str, ty: &Ty) -> bool {
    agrees(decl, ty, Flow::Given)
}

/// Whether the action parameter can hold every value the event carries.
pub fn receives(ty: &Ty, decl: &str) -> bool {
    *ty != Ty::Unknown && agrees(decl, ty, Flow::Received)
}

/// Why a handler cannot receive a declared view event.
pub enum Mismatch<'a> {
    /// The unbound parameters do not match the number of event arguments.
    Arity,
    /// The parameter type and the incompatible event argument.
    Argument(&'a Ty, &'a str),
}

/// Local providers send the whole payload. Other packages allow a handler
/// to ignore trailing event arguments.
pub fn check_handler<'a>(
    params: &'a [Ty],
    args: &'a [String],
    local: bool,
) -> Result<(), Mismatch<'a>> {
    if params.len() > args.len() || local && params.len() < args.len() {
        return Err(Mismatch::Arity);
    }
    for (param, arg) in params.iter().zip(args) {
        if !receives(param, arg) {
            return Err(Mismatch::Argument(param, arg));
        }
    }
    Ok(())
}

/// Which way a value crosses between Contract and a package's declaration.
#[derive(Clone, Copy)]
enum Flow {
    /// A Contract value of the type, given where the declaration is.
    Given,
    /// A value of the declaration, received where the type is.
    Received,
}

/// The cases `enum<a|b>` names.
pub fn cases(decl: &str) -> Option<Vec<&str>> {
    let cases = decl.strip_prefix("enum<")?.strip_suffix('>')?;
    Some(cases.split('|').map(str::trim).collect())
}

/// The entity in a string-backed ID declaration.
pub fn id_entity(decl: &str) -> Option<&str> {
    decl.strip_prefix("Id<")?.strip_suffix('>')
}

/// Peel one list suffix from a module declaration, preserving inner maxima.
pub fn list_suffix(decl: &str) -> Option<(&str, Option<NonZeroU32>)> {
    let (item, digits) = decl.strip_suffix(']')?.rsplit_once('[')?;
    let maximum = match digits {
        "" => None,
        n if n.bytes().all(|b| b.is_ascii_digit()) => Some(n.parse().ok()?),
        _ => return None,
    };
    Some((item, maximum))
}

/// View interfaces also accept the legacy `list<T>` spelling.
pub fn list(decl: &str) -> Option<(&str, Option<NonZeroU32>)> {
    list_suffix(decl).or_else(|| Some((decl.strip_prefix("list<")?.strip_suffix('>')?, None)))
}

/// Whether a prop declares a list maximum, including inside options and other lists.
pub fn has_list_maximum(mut decl: &str) -> bool {
    loop {
        decl = decl.trim();
        if let Some((item, maximum)) = list(decl) {
            if maximum.is_some() {
                return true;
            }
            decl = item;
        } else if let Some(inner) = decl
            .strip_prefix("option<")
            .and_then(|s| s.strip_suffix('>'))
        {
            decl = inner;
        } else {
            return false;
        }
    }
}

fn agrees(decl: &str, ty: &Ty, flow: Flow) -> bool {
    let decl = decl.trim();
    if *ty == Ty::Unknown || decl.starts_with("handle<") && decl.ends_with('>') {
        return true;
    }
    if let Some(inner) = decl
        .strip_prefix("option<")
        .and_then(|d| d.strip_suffix('>'))
    {
        return match ty {
            Ty::Option(t) => agrees(inner, t, flow),
            t => agrees(inner, t, flow),
        };
    }
    if let Some((inner, maximum)) = list(decl) {
        let (Ty::List(t) | Ty::BoundedList(t, _)) = ty else {
            return false;
        };
        let limit = maximum.map(NonZeroU32::get);
        let (want, have) = match flow {
            Flow::Given => (limit, ty.list_maximum()),
            Flow::Received => (ty.list_maximum(), limit),
        };
        return want.is_none_or(|n| have.is_some_and(|m| m <= n)) && agrees(inner, t, flow);
    }
    match (ty, flow) {
        (Ty::Id(entity, contract_syntax::IdCarrier::String), _) => {
            id_entity(decl) == Some(entity.as_str())
        }
        (Ty::String, _) => decl == "string",
        // Every case the value can take is one the receiving side names.
        (Ty::Enum(values), Flow::Given) => {
            decl == "string"
                || cases(decl)
                    .is_some_and(|cases| values.iter().all(|v| cases.contains(&v.as_str())))
        }
        (Ty::Enum(values), Flow::Received) => {
            cases(decl).is_some_and(|cases| cases.iter().all(|c| values.iter().any(|v| v == c)))
        }
        (Ty::Number, _) => decl == "number",
        (Ty::Bool, _) => decl == "bool",
        (Ty::Record(name), _) => decl == name,
        _ => false,
    }
}
