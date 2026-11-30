//! One projection of a field's attributed ranges for measure, paint and caret.
use exact_kernel::text::decorations::{Range, RangeProjection};
use exact_kernel::{FontStyle, TextRun, TextStyle};
use serde::Deserialize;

#[derive(Clone, Copy, Default, Deserialize)]
pub(crate) struct Attributes {
    bold: bool,
    italic: bool,
    monospace: bool,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
}

#[derive(Deserialize)]
struct Span {
    start: u32,
    end: u32,
    #[serde(flatten)]
    attributes: Attributes,
}

#[derive(Deserialize)]
pub(crate) struct TextAttributes {
    value: String,
    spans: Vec<Span>,
}

pub(crate) fn read(encoded: &str) -> Option<TextAttributes> {
    if crate::fields::hosting().is_some() {
        return None;
    }
    #[cfg(windows)]
    if exact_ink::device::d3d11::fields::enabled() {
        return None;
    }
    let mut record: TextAttributes = serde_json::from_str(encoded).ok()?;
    record.spans.retain(|span| span.start != span.end);
    let mut last = 0;
    for span in &record.spans {
        if span.start < last || span.end < span.start {
            return None;
        }
        last = span.end;
    }
    record.normalize_line_breaks();
    (!record.spans.is_empty()).then_some(record)
}

impl TextAttributes {
    fn normalize_line_breaks(&mut self) {
        let std::borrow::Cow::Owned(value) = exact_kernel::control::textarea_value(&self.value)
        else {
            return;
        };
        // A textarea drops the CR in each CRLF. The offsets still index the
        // app's original value, so move both ends past every dropped unit.
        let mut removed = Vec::new();
        let mut offset = 0u32;
        let mut chars = self.value.chars().peekable();
        while let Some(scalar) = chars.next() {
            if scalar == '\r' && chars.peek() == Some(&'\n') {
                removed.push(offset);
            }
            offset = offset.saturating_add(scalar.len_utf16() as u32);
        }
        for span in &mut self.spans {
            let map = |offset| offset - removed.partition_point(|index| *index < offset) as u32;
            span.start = map(span.start);
            span.end = map(span.end);
        }
        self.spans.retain(|span| span.start != span.end);
        self.value = value;
    }
}

fn font(attributes: Attributes, mut base: TextStyle) -> TextStyle {
    if attributes.bold {
        let weight = if base.bold_text {
            exact_kernel::bolder(700)
        } else {
            700
        };
        base.font_weight = base.font_weight.max(weight);
    }
    if attributes.italic {
        base.font_style = FontStyle::Italic;
    }
    if attributes.monospace {
        base.font_family = 5; // The plan's fixed monospace stack.
    }
    base
}

pub(crate) fn runs<'a>(
    record: &TextAttributes,
    value: &'a str,
    base: TextStyle,
) -> Vec<(TextRun<'a>, Attributes)> {
    let projection = RangeProjection::new(&record.value, value);
    let mut cursor = super::decorations::Utf16Cursor::new(value);
    let mut runs = Vec::new();
    let mut last = 0;
    for span in &record.spans {
        let Some(range) = projection.range(Range {
            start: span.start,
            end: span.end,
        }) else {
            continue;
        };
        let start = cursor.byte_at(range.start);
        let end = cursor.byte_at(range.end);
        if last < start {
            runs.push((
                TextRun::new(&value[last..start], base),
                Attributes::default(),
            ));
        }
        if start < end {
            runs.push((
                TextRun::new(&value[start..end], font(span.attributes, base)),
                span.attributes,
            ));
        }
        last = end;
    }
    if last < value.len() {
        runs.push((TextRun::new(&value[last..], base), Attributes::default()));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_offsets_and_empty_spans_keep_the_other_styles() {
        let encoded = serde_json::json!({
            "value": "a\r\nb\r\n🦀",
            "spans": [
                {"start":1,"end":1,"bold":false,"italic":false,"monospace":false,"underline":false,"strike":false},
                {"start":3,"end":4,"bold":true,"italic":false,"monospace":false,"underline":false,"strike":false},
                {"start":6,"end":8,"bold":false,"italic":false,"monospace":false,"underline":true,"strike":false}
            ]
        });
        let record = read(&encoded.to_string()).unwrap();
        let base = TextStyle::from_style(&exact_kernel::StyleProps::default());
        let pieces = runs(&record, "a\nb\n🦀", base);
        let actual: Vec<_> = pieces
            .iter()
            .map(|(run, attrs)| (run.text.as_ref(), attrs.bold, attrs.underline))
            .collect();
        assert_eq!(
            actual,
            [
                ("a\n", false, false),
                ("b", true, false),
                ("\n", false, false),
                ("🦀", false, true)
            ]
        );
    }

    #[test]
    fn bounds_are_clipped_to_the_recorded_value_before_an_edit() {
        let attributes = TextAttributes {
            value: "ab".into(),
            spans: vec![Span {
                start: 1,
                end: 10,
                attributes: Attributes {
                    underline: true,
                    ..Default::default()
                },
            }],
        };
        let runs = runs(
            &attributes,
            "ab🦀c",
            TextStyle::from_style(&exact_kernel::StyleProps::default()),
        );
        let pieces: Vec<_> = runs
            .iter()
            .map(|(run, style)| (run.text.as_ref(), style.underline))
            .collect();
        assert_eq!(pieces, [("a", false), ("b", true), ("🦀c", false)]);
    }
}
