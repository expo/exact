//! A spinbutton that the app draws itself, and the arrow keys that bring it to a value.
use super::*;

#[cfg(test)]
mod tests;

/// The value of a spinbutton that the app draws itself. ARIA gives it no limits where the author
/// writes none (https://www.w3.org/TR/wai-aria-1.2/#spinbutton).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpinFacts {
    pub now: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub text: Option<String>,
}

impl SpinFacts {
    pub(crate) fn read(set: &dyn Set) -> Option<Self> {
        let number = |key| {
            let text = column_text(set, key)?;
            let number = text.with_str(|s| s.trim().parse::<f64>().ok());
            number.filter(|n| n.is_finite())
        };
        let facts = Self {
            now: number(PropId::AccessibilityValueNow),
            min: number(PropId::AccessibilityValueMin),
            max: number(PropId::AccessibilityValueMax),
            text: column_text(set, PropId::AccessibilityValueText)
                .and_then(|text| text.try_string().ok())
                .filter(|text| !text.is_empty()),
        };
        (facts != Self::default()).then_some(facts)
    }

    /// What a screen reader says as the value.
    pub fn words(&self) -> String {
        let number = || self.now.map(|n| n.to_string());
        self.text.clone().or_else(number).unwrap_or_default()
    }
}

/// Assistive technology asks for a value, and the app takes only the arrow keys. `turn` presses one,
/// if any, and answers the value after it. This presses until the value is at `to` or past it, or
/// the app does not move it closer at once.
pub fn spin_to(
    to: f64,
    mut turn: impl FnMut(Option<&'static str>) -> Result<Option<f64>, String>,
) -> Result<(), String> {
    /// A request far away must not hold the window.
    const MOST: usize = 100;
    let Some(mut now) = turn(None)?.filter(|&now| now != to) else {
        return Ok(());
    };
    let up = to > now;
    let before = |a: f64, b: f64| if up { a < b } else { a > b };
    for _ in 0..MOST {
        let next = turn(Some(if up { "ArrowUp" } else { "ArrowDown" }))?;
        match next.filter(|&next| before(now, next) && before(next, to)) {
            Some(next) => now = next,
            None => break,
        }
    }
    Ok(())
}

#[cfg(not(exact_core_product))]
impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The value that the app gives its own spinbutton now, before a display has shown it. None when
    /// the app has disabled, hidden or covered the element since.
    pub fn spin_value(&self, node: u32) -> Option<f64> {
        let (session, id) = self.mounted_node(node)?;
        let reader = session.reader();
        if !self.takes_event(&reader, id) || publication::visibility::hidden(&reader, id) {
            return None;
        }
        self.visible_mount(id)?;
        SpinFacts::read(&*self.properties(node)?.carried()?)?.now
    }
}
