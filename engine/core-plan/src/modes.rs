//! The modes of a design: the values its axes take, and the colours that follow them. A
//! colour is found by its token's name, so a literal that spells the default of a token, or
//! another token with that default, keeps its own.
use crate::{Declaration, StyleLink};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::iter::repeat_n;
use exact_core::{layout_seam::Modes, style_ir::StyleValue, CoreFault, Turn};
use exact_plan::{BindingKind, BindingsRow, Code, Plan, ThemeRow, Value};

/// A declaration for each mode, each distinct one held once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moded {
    /// The declaration of each mode, as [`Modes`] packs one.
    pub by: Box<[u8]>,
    pub values: Box<[Declaration]>,
}

impl Moded {
    pub fn declare(by: &[u8], values: Vec<Declaration>) -> Declaration {
        Declaration::Moded(Box::new(Self {
            by: by.into(),
            values: values.into(),
        }))
    }
}

struct Axis<'p> {
    name: &'p str,
    values: &'p str,
    count: usize,
    shift: u32,
    mask: u8,
}

/// The axes in declared order. The design holds at most 64 modes, so the bits of all its
/// axes fit in a byte.
fn axes(p: &Plan) -> impl Iterator<Item = Axis<'_>> {
    let mut end = 0;
    p.axes.iter().map(move |row| {
        let values = p.str(row.values);
        let count = values.split('|').count();
        let width = usize::BITS - (count - 1).leading_zeros();
        let shift = end;
        end += width;
        Axis {
            name: p.str(row.name),
            values,
            count,
            shift,
            mask: (((1u32 << width) - 1) << shift) as u8,
        }
    })
}

fn bits(p: &Plan) -> u32 {
    axes(p).map(|axis| axis.mask.count_ones()).sum()
}

/// The tuple of each packed mode, in the order of a token's slices. A pattern no value of an
/// axis has stands for the default.
pub fn tuples(p: &Plan) -> impl Iterator<Item = usize> + '_ {
    (0..1u32 << bits(p)).map(move |mode| {
        axes(p)
            .try_fold(0, |tuple, axis| {
                let value = (mode as usize & usize::from(axis.mask)) >> axis.shift;
                (value < axis.count).then_some(tuple * axis.count + value)
            })
            .unwrap_or(0)
    })
}

/// The tuple of the packed `mode`.
pub(crate) fn tuple(p: &Plan, mode: u8) -> u32 {
    tuples(p).nth(usize::from(mode)).unwrap_or_default() as u32
}

/// `mode` with `value` on the axis `name`.
fn set(p: &Plan, mode: u8, name: &str, value: &str) -> Option<u8> {
    let axis = axes(p).find(|axis| axis.name == name)?;
    let at = axis.values.split('|').position(|v| v == value)?;
    Some(mode & !axis.mask | (at << axis.shift) as u8)
}

/// The modes that `-exact-mode` pins, `axis=value` for each axis it names. A pin the design
/// does not declare pins nothing, as on the web.
pub fn pin(p: &Plan, text: &str) -> StyleValue {
    let mut words = text.split([' ', ',']).filter(|word| !word.is_empty());
    let pinned = words.try_fold((0, 0), |(mask, mode), word| {
        let (name, value) = word.split_once('=')?;
        let axis = axes(p).find(|axis| axis.name == name && mask & axis.mask == 0)?;
        Some((mask | axis.mask, set(p, mode, name, value)?))
    });
    let (mask, mode) = pinned.unwrap_or_default();
    Modes::pin(mask, mode)
}

/// Whether a mode changes this token, and the engine can follow it.
pub fn follows(row: &ThemeRow) -> bool {
    row.kind == 0 && row.slices.len != 0
}

/// The one-based row of the colour token `name` that a mode changes.
pub fn token(p: &Plan, name: &str) -> Option<u16> {
    let at = (p.theme.iter()).position(|row| follows(&row) && p.str(row.name) == name)?;
    u16::try_from(at + 1).ok()
}

pub fn slice<'p>(p: &'p Plan, row: &ThemeRow, tuple: usize) -> &'p str {
    p.str(p.theme_slices[row.slices.start as usize + tuple].value)
}

/// Whether the token still has the values that a product was built with.
pub fn has_values(p: &Plan, name: &str, values: &[&str]) -> bool {
    p.theme.iter().any(|row| {
        p.str(row.name) == name
            && row.slices.len as usize == values.len()
            && (values.iter().enumerate()).all(|(tuple, value)| slice(p, &row, tuple) == *value)
    })
}

/// The role that this token is in some mode, where a platform draws that role in the tint
/// around it. A fixed token that names one is refused too.
#[cfg(not(exact_core_no_std))]
pub fn tint<'p>(p: &'p Plan, row: &ThemeRow) -> Option<&'p str> {
    let tinted = |text: &str| {
        let name = text.strip_prefix("-exact-").unwrap_or(text);
        exact_schema::COLOR_ROLES.iter().any(|role| {
            role.name.eq_ignore_ascii_case(name) && [role.ios, role.macos].contains(&"@tint")
        })
    };
    (0..row.slices.len as usize)
        .map(|tuple| slice(p, row, tuple))
        .find(|text| tinted(text))
}

/// Why a native host refuses the design: a mode changes a token other than a colour, or makes
/// one the tint.
#[cfg(not(exact_core_no_std))]
pub fn refusal(p: &Plan) -> Option<String> {
    let mut why = Vec::new();
    let tokens = (p.theme.iter())
        .filter(|row| row.slices.len != 0 && !follows(row))
        .map(|row| format!("`{}`", p.str(row.name)))
        .collect::<Vec<_>>();
    if !tokens.is_empty() {
        why.push(format!(
            "In a native app, a mode changes only colours. Remove the `when` lines of {}, or target the web.",
            tokens.join(", ")
        ));
    }
    for row in p.theme.iter().filter(|row| follows(row)) {
        if let Some(role) = tint(p, &row) {
            why.push(format!(
                "In a native app, a token that a mode changes needs its own colour in every mode. Replace `{role}` in `{}` with a colour such as `light-dark(#007aff, #0a84ff)`, or target the web.",
                p.str(row.name)
            ));
        }
    }
    (!why.is_empty()).then(|| why.join(" "))
}

/// The declaration that a text reads a token's value through.
pub const INK: BindingsRow = BindingsRow {
    kind: BindingKind::Style,
    id: crate::vocab::StyleId::TextColor as u16,
    expr: Code { offset: 0, len: 0 },
    written: true,
};

/// The design's modes with `window` in force, and what a text takes from each token there.
/// A token no text reads has no value in a product.
pub(crate) fn open(p: &Plan, parse: Option<StyleLink>, window: u8) -> Modes {
    let mut inks = Vec::new();
    let bits = bits(p);
    if let Some(parse) = parse.filter(|_| p.theme.iter().any(|row| follows(&row))) {
        for row in p.theme.iter() {
            if !follows(&row) {
                inks.extend(repeat_n(StyleValue::Auto, 1 << bits));
                continue;
            }
            inks.extend(tuples(p).map(|tuple| {
                match parse(p, &INK, &Value::str(slice(p, &row, tuple))) {
                    Some(Declaration::Set(value)) => value,
                    _ => StyleValue::Auto,
                }
            }));
        }
    }
    Modes::new(window, bits, inks)
}

/// Take each `setMode` from a turn's commands. The last one on an axis stands, and one the
/// design does not declare changes nothing.
pub(crate) fn stage(
    p: &Plan,
    turn: &mut Turn<'_>,
    commands: &mut Vec<(String, Vec<Value>)>,
    journal: &mut Vec<String>,
) -> Result<(), CoreFault> {
    let before = turn.modes().window;
    let mut window = before;
    commands.retain(|(name, args)| {
        if name != "setMode" {
            return true;
        }
        let [axis, value] = args.as_slice() else {
            return false;
        };
        let (axis, value) = (axis.as_str(), value.as_str());
        match (axis.zip(value)).and_then(|(axis, value)| set(p, window, axis, value)) {
            Some(mode) => window = mode,
            None => journal.push(format!(
                "setMode requires a declared axis and value: {}, {}",
                axis.unwrap_or_default(),
                value.unwrap_or_default(),
            )),
        }
        false
    });
    if window == before {
        return Ok(());
    }
    let modes = Modes {
        window,
        ..turn.modes().clone()
    };
    turn.set_modes(modes)
}
