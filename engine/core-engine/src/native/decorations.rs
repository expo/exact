use super::{insert, PropId, Properties, Sides};
use crate::carried::owned_text;
use exact_core_plan::ColumnLink;
use exact_scene::{FieldDecorations, FieldSpan};
use exact_schema::decorations::{Decorations, Range, Span};
use std::collections::BTreeMap;

pub(crate) fn publish(
    plan: &exact_plan::Plan,
    sides: &mut Sides,
    node: u32,
    props: &Properties,
    columns: Option<&ColumnLink>,
    displayed: &str,
    before_transform: Option<(String, u8)>,
) -> Result<(), String> {
    let Some(columns) = columns else {
        return Ok(());
    };
    let Some(record) = owned_text(props, PropId::Decorations) else {
        return Ok(());
    };
    let table = owned_text(props, PropId::DecorationStyles).ok_or("missing decoration styles")?;
    let (value, spans): (String, Vec<(String, u32, u32)>) =
        serde_json::from_str(&record).map_err(|e| format!("invalid decorations: {e}"))?;
    let spans = spans
        .into_iter()
        .map(|(name, start, end)| Span {
            name,
            range: Range { start, end },
        })
        .collect();
    let record = Decorations { value, spans };
    let resolved = if let Some((source, transform)) = before_transform {
        let mut resolved = record.resolve(&source);
        map_case(&source, displayed, transform, &mut resolved.spans);
        resolved
    } else {
        record.resolve(displayed)
    };
    let mut wire = Vec::new();
    let mut paints = BTreeMap::new();
    for span in resolved.spans {
        let Some([flags, light, dark, background, night]) = *paints
            .entry(span.name)
            .or_insert_with_key(|name| (columns.decoration)(plan, &table, name))
        else {
            continue;
        };
        let mut bytes = [0; FieldSpan::LAYOUT_SIZE];
        for (offset, word) in [
            (FieldSpan::OFFSET_START, span.range.start),
            (FieldSpan::OFFSET_END, span.range.end),
            (FieldSpan::OFFSET_FLAGS, flags),
            (FieldSpan::OFFSET_LIGHT, light),
            (FieldSpan::OFFSET_DARK, dark),
            (FieldSpan::OFFSET_BACKGROUND_LIGHT, background),
            (FieldSpan::OFFSET_BACKGROUND_DARK, night),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        wire.extend(bytes);
    }
    insert(
        sides,
        FieldDecorations::new(node),
        exact_scene::exgl::encode_base64(&wire),
    );
    Ok(())
}

/// Like a DOM range, the record counts the text before CSS changes its case.
/// Map UTF-16 boundaries only when a letter expands, as in ß → SS.
fn map_case(source: &str, shown: &str, transform: u8, spans: &mut [Span]) {
    if spans.is_empty() || source.encode_utf16().count() == shown.encode_utf16().count() {
        return;
    }
    let mut boundaries = vec![0];
    let mut output = shown.chars().peekable();
    let mut at = 0;
    for ch in source.chars() {
        // For capitalize, the displayed letter tells us whether it started a word.
        let count = if output.peek() == Some(&ch) {
            1
        } else if transform == 2 {
            ch.to_lowercase().count()
        } else {
            ch.to_uppercase().count()
        };
        if ch.len_utf16() == 2 {
            boundaries.push(at + 1);
        }
        for next in output.by_ref().take(count) {
            at += next.len_utf16() as u32;
        }
        boundaries.push(at);
    }
    for span in spans {
        span.range.start = boundaries[span.range.start as usize];
        span.range.end = boundaries[span.range.end as usize];
    }
}
