use super::*;
use exact_core_engine::FieldDecoration;
use exact_windows_editor::{Decoration, SourceStyle};

pub(super) fn field<C: Sources>(
    host: &Host<C>,
    node: u32,
    text: &str,
) -> Option<Box<[Decoration]>> {
    let meta = host.companion().node(node)?;
    let spans = meta.preferences.as_ref()?.decorations.as_deref()?;
    let palette = host.palette_at(node);
    let value = host.given_value(node)?;
    if value != text {
        return None;
    }
    Some(runs(text, spans, palette.dark, palette.contrast().is_some()).into_boxed_slice())
}

/// Sweep the endpoints in UTF-16 order. As on Linux, round a split surrogate
/// up to the next character and combine the active spans in declaration order.
fn runs(text: &str, spans: &[FieldDecoration], dark: bool, contrast: bool) -> Vec<Decoration> {
    // Tokenizers usually emit disjoint spans in source order. The engine
    // has already clipped them, and every ASCII offset is a boundary.
    if spans.is_empty() {
        return Vec::new();
    }
    if text.is_ascii()
        && spans
            .windows(2)
            .all(|pair| pair[0].range[1] <= pair[1].range[0])
    {
        return spans
            .iter()
            .map(|span| {
                let [start, end] = span.range.map(|n| n as usize);
                combine(start..end, [*span], dark, contrast)
            })
            .collect();
    }
    let mut edges: Vec<_> = spans
        .iter()
        .enumerate()
        .flat_map(|(i, span)| span.range.map(|at| (at as usize, i)))
        .collect();
    edges.sort_unstable();
    let mut active = std::collections::BTreeSet::<usize>::new();
    let mut output = Vec::new();
    let mut chars = text.chars();
    let mut at = 0;
    for (edge, index) in edges {
        let start = at;
        while at < edge {
            let Some(ch) = chars.next() else { break };
            at += ch.len_utf16();
        }
        if start < at && !active.is_empty() {
            output.push(combine(
                start..at,
                active.iter().map(|&i| spans[i]),
                dark,
                contrast,
            ));
        }
        if !active.remove(&index) {
            active.insert(index);
        }
    }
    output
}

fn combine(
    range: std::ops::Range<usize>,
    spans: impl IntoIterator<Item = FieldDecoration>,
    dark: bool,
    contrast: bool,
) -> Decoration {
    let mut run = Decoration {
        range,
        ..Default::default()
    };
    let mut style = SourceStyle::default();
    for span in spans {
        let flags = span.flags;
        if !contrast && flags & 1 != 0 {
            run.rgba = span.colour[dark as usize];
        }
        if !contrast && flags & 2 != 0 {
            style.background = span.background[dark as usize];
        }
        style.underline |= flags & 8 != 0;
        run.strike |= flags & 16 != 0;
        let slant = flags >> 8 & 3;
        if slant != 0 {
            run.italic = slant == 2;
            style.normal = !run.italic;
        }
        if flags >> 10 != 0 {
            style.weight = Some((flags >> 10) as u16);
        }
    }
    run.source = Some(style);
    run
}

/// DirectWrite counts from the first paragraph retained for this frame.
#[cfg(any(windows, test))]
pub(crate) fn visible(runs: &[Decoration], start: usize, text: &str) -> Option<Box<[Decoration]>> {
    let first = runs.partition_point(|r| r.range.end <= start);
    if first == runs.len() {
        return None;
    }
    let end = start + text.encode_utf16().count();
    let runs: Box<[_]> = runs[first..]
        .iter()
        .take_while(|r| r.range.start < end)
        .map(|r| Decoration {
            range: r.range.start.max(start) - start..r.range.end.min(end) - start,
            ..r.clone()
        })
        .collect();
    (!runs.is_empty()).then_some(runs)
}

#[test]
fn same_overlaps_as_the_linux_field() {
    let span = |range, flags, light| FieldDecoration {
        range,
        flags,
        colour: [light, 9],
        background: [7, 9],
    };
    let spans = [
        span([2, 6], 1 | 2 << 8, 1),
        span([4, 9], 1 | 2 | 700 << 10, 2),
        span([5, 6], 1 << 3, 3),
    ];
    let ordered = [spans[0], span([6, 7], 1 | 700 << 10, 3)];
    assert_eq!(
        runs("1234567", &ordered, false, false),
        runs("123456é", &ordered, false, false)
    );
    let show = |dark, contrast| runs("😀abcéf", &spans, dark, contrast);
    let light = show(false, false);
    let clipped = visible(&light, 3, "bcé").unwrap();
    assert_eq!(
        clipped.iter().map(|r| r.range.clone()).collect::<Vec<_>>(),
        [0..1, 1..2, 2..3]
    );
    assert!(visible(&light, 7, "next").is_none());
    let ink = |r: &Decoration| {
        let style = r.source.as_ref().unwrap();
        (
            r.range.clone(),
            r.rgba,
            r.italic,
            style.background,
            style.weight,
            style.underline,
        )
    };
    assert_eq!(
        light.iter().map(ink).collect::<Vec<_>>(),
        [
            (2..4, 1, true, 0, None, false),
            (4..5, 2, true, 7, Some(700), false),
            (5..6, 2, true, 7, Some(700), true),
            (6..7, 2, false, 7, Some(700), false),
        ]
    );
    assert_eq!(
        ink(&show(true, false)[2]),
        (5..6, 9, true, 9, Some(700), true)
    );
    assert_eq!(
        ink(&show(false, true)[2]),
        (5..6, 0, true, 0, Some(700), true)
    );
}
