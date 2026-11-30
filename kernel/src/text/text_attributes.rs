//! App-supplied attributes for a textarea's plain value. Both measurement and
//! paint project these UTF-16 spans to the text that is currently in the field.
use super::{decorations::Edit, TextStyle};
use crate::FontStyle;

/// The styles that apply to a single non-overlapping run.
#[derive(Clone, Copy, Default)]
pub struct Attributes {
    /// Draw in bold.
    pub bold: bool,
    /// Draw in italic.
    pub italic: bool,
    /// Use the generic monospace family.
    pub monospace: bool,
    /// Draw an underline.
    pub underline: bool,
    /// Draw a strikethrough.
    pub strike: bool,
}

impl Attributes {
    const BOLD: u8 = 1 << 0;
    const ITALIC: u8 = 1 << 1;
    const MONOSPACE: u8 = 1 << 2;
    const UNDERLINE: u8 = 1 << 3;
    const STRIKE: u8 = 1 << 4;
    const KNOWN: u8 = Self::BOLD | Self::ITALIC | Self::MONOSPACE | Self::UNDERLINE | Self::STRIKE;

    fn bits(self) -> u8 {
        u8::from(self.bold) * Self::BOLD
            | u8::from(self.italic) * Self::ITALIC
            | u8::from(self.monospace) * Self::MONOSPACE
            | u8::from(self.underline) * Self::UNDERLINE
            | u8::from(self.strike) * Self::STRIKE
    }

    fn from_bits(bits: u8) -> Option<Self> {
        (bits & !Self::KNOWN == 0).then_some(Self {
            bold: bits & Self::BOLD != 0,
            italic: bits & Self::ITALIC != 0,
            monospace: bits & Self::MONOSPACE != 0,
            underline: bits & Self::UNDERLINE != 0,
            strike: bits & Self::STRIKE != 0,
        })
    }

    /// Apply the span's font runs to the field's base style.
    pub fn font(self, mut style: TextStyle) -> TextStyle {
        if self.bold {
            style.font_weight = style.font_weight.max(if style.bold_text {
                crate::bolder(700)
            } else {
                700
            });
        }
        if self.italic {
            style.font_style = FontStyle::Italic;
        }
        if self.monospace {
            style.font_family = 5; // The plan's fixed monospace stack.
        }
        style
    }
}

/// The attributes to apply to a UTF-16 range.
pub struct Span {
    /// First UTF-16 code unit.
    pub start: u32,
    /// UTF-16 code unit after the span.
    pub end: u32,
    /// The range's styles.
    pub attributes: Attributes,
}

/// A value and the attributed spans the app supplied for it.
pub struct TextAttributes {
    value: String,
    spans: Vec<Span>,
}

impl TextAttributes {
    /// Encode the string property shared by layout and the painted field.
    pub fn encode(value: &str, spans: impl IntoIterator<Item = Span>) -> String {
        use std::fmt::Write;
        // Length in UTF-8 bytes precedes the source, which can contain any
        // text. The rows after it contain only offsets and attribute flags.
        let mut property = format!("{}\n{value}", value.len());
        for span in spans {
            write!(
                property,
                "\n{} {} {}",
                span.start,
                span.end,
                span.attributes.bits()
            )
            .expect("writing a String cannot fail");
        }
        property
    }

    /// Decode the kernel property written by the runner.
    pub fn decode(wire: &str) -> Option<Self> {
        let (size, tail) = wire.split_once('\n')?;
        let (value, encoded) = tail.split_at_checked(size.parse().ok()?)?;
        let mut spans = Vec::new();
        let mut last = 0;
        for line in encoded.strip_prefix('\n').unwrap_or(encoded).lines() {
            let mut parts = line.split_ascii_whitespace();
            let start = parts.next()?.parse().ok()?;
            let end = parts.next()?.parse().ok()?;
            let attributes = Attributes::from_bits(parts.next()?.parse().ok()?)?;
            if start < last || end <= start || parts.next().is_some() {
                return None;
            }
            last = end;
            spans.push(Span {
                start,
                end,
                attributes,
            });
        }
        (!spans.is_empty()).then(|| Self {
            value: value.to_owned(),
            spans,
        })
    }

    /// Split the live text into runs, adjusting the prior offsets across a pending replacement.
    pub fn runs<'a>(&self, value: &'a str) -> Vec<(&'a str, Attributes)> {
        let edit = (self.value != value).then(|| Edit::between(&self.value, value));
        let mut chars = value.chars();
        let mut units = 0;
        let mut at = |index| {
            while units < index {
                let Some(c) = chars.next() else { break };
                units += c.len_utf16() as u32;
            }
            value.len() - chars.as_str().len()
        };
        let mut runs = Vec::new();
        let mut last = 0;
        for &Span {
            start,
            end,
            attributes,
        } in &self.spans
        {
            let adjust = |offset| edit.map_or(offset, |edit| edit.boundary(offset));
            let start = at(adjust(start));
            let end = at(adjust(end));
            if last < start {
                runs.push((&value[last..start], Attributes::default()));
            }
            if start < end {
                runs.push((&value[start..end], attributes));
            }
            last = end;
        }
        if last < value.len() {
            runs.push((&value[last..], Attributes::default()));
        }
        runs
    }
}
