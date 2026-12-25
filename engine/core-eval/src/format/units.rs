//! A count with its unit: `formatNumber`'s `"file"` (LLP 1054.000.003 D3).
//!
//! The words of a language are a field of its record, whose form `contract/lower/src/formats.rs`
//! documents. Those of `en-US` are a constant of the same form.

use super::{grouped_number, locale, Decimal};
use alloc::string::String;

/// How a language writes a unit, the sign of a negative number and the digits.
pub(super) struct Words<'a> {
    pub forms: &'a str,
    pub negative: &'a str,
    pub digits: &'a dyn Fn(&[u8], &[u8], &mut String),
}

impl Words<'_> {
    pub(super) const FILE_SIZES: Words<'static> = Words::english(
        "xo\u{1f}{#} bytes\u{1d}o{#} byte\u{1f}{#} KB\u{1f}{#} MB\u{1f}{#} GB\u{1f}{#} TB\u{1f}{#} PB",
    );

    const fn english(forms: &'static str) -> Words<'static> {
        Words {
            forms,
            negative: "-{#}",
            digits: &|int, frac, out| grouped_number(out, int, frac, 4),
        }
    }

    /// The form of the unit at `at` for this number. A fraction takes the first form.
    fn form(&self, at: usize, int: &[u8], frac: &[u8]) -> &str {
        let (letters, forms) = self.forms.split_once('\u{1f}').unwrap_or_default();
        let mut forms = forms.split('\u{1f}').nth(at).unwrap_or("").split('\u{1d}');
        let other = forms.next().unwrap_or("");
        let category = locale::whole_category(letters, int);
        let own = forms.find_map(|form| form.strip_prefix(category));
        own.filter(|_| frac.is_empty()).unwrap_or(other)
    }
}

/// The two sides of a template's number.
fn around(template: &str) -> (&str, &str) {
    template.split_once("{#}").unwrap_or((template, ""))
}

/// A count of bytes in decimal units, as file managers show it. The unit is that of the rounded
/// number, so 999,999 bytes are `1 MB`.
pub(super) fn file_size(bytes: f64, words: &Words<'_>) -> String {
    const UNITS: [(f64, usize); 6] = [(1., 0), (1e3, 0), (1e6, 1), (1e9, 2), (1e12, 2), (1e15, 2)];
    let mut out = String::new();
    if !bytes.is_finite() {
        return out;
    }
    for (at, (size, places)) in UNITS.into_iter().enumerate() {
        let mut decimal = Decimal::EMPTY;
        let (int, frac) = decimal.rounded(bytes.abs() / size, 0, 0, places);
        if int.len() > 3 && at + 1 < UNITS.len() {
            continue;
        }
        let (before, after) = around(words.form(at, int, frac));
        let signed = bytes < 0.0 && int != b"0";
        let (minus, end) = around(if signed { words.negative } else { "{#}" });
        out.push_str(before);
        out.push_str(minus);
        (words.digits)(int, frac, &mut out);
        out.push_str(end);
        out.push_str(after);
        break;
    }
    out
}
