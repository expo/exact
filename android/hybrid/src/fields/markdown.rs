//! What a `textarea markup="markdown"` draws and what `format` writes into it (LLP 1045).
//! The field's text is the source, so every offset is a UTF-16 offset in both.

use exact_markdown::{
    wire, BlockMove, Edit, ParagraphKind, Range, Replacement, BOLD, CODE, ITALIC, LINK, MARKER,
    STRIKE,
};

/// The bits after those of an inline span: a quoted paragraph, then the level of a heading.
const QUOTE: u32 = 128;
const HEADING_SHIFT: u32 = 8;

/// A start, an end and a look for each styled range. Negative looks replace source text (MarkdownField.kt).
pub fn rows(source: &[u16], reveal: Option<Range>) -> Vec<i32> {
    rows_with(source, reveal, &exact_markdown::Atoms::default())
}

pub fn rows_with(source: &[u16], reveal: Option<Range>, atoms: &exact_markdown::Atoms) -> Vec<i32> {
    // Half a surrogate pair becomes another character of one unit, which keeps the offsets.
    let text = String::from_utf16_lossy(source);
    let styled = exact_markdown::style_with(&text, reveal, atoms);
    let mut rows = Vec::new();
    let mut row = |start: u32, end: u32, look: u32| {
        if look != 0 && start < end {
            rows.extend([start as i32, end as i32, look as i32]);
        }
    };
    for p in &styled.paragraphs {
        let look = match p.kind {
            ParagraphKind::Heading(level) => u32::from(level) << HEADING_SHIFT,
            ParagraphKind::Fence | ParagraphKind::Code(_) | ParagraphKind::Table => CODE.into(),
            _ => 0,
        };
        let quote = if p.quote > 0 { QUOTE } else { 0 };
        row(p.range.start, p.range.end, look | quote);
        if p.kind == ParagraphKind::Task(true) {
            row(p.content, p.range.end, STRIKE.into());
        }
    }
    // A quote is dim as a whole, so its markers need no look of their own.
    let quote_lookup = || {
        let mut quotes = styled.paragraphs.iter().filter(|p| p.quote > 0).peekable();
        move |start| {
            while quotes.next_if(|p| p.range.end <= start).is_some() {}
            quotes.peek().is_some_and(|p| p.range.start <= start)
        }
    };
    let mut quoted = quote_lookup();
    for span in &styled.spans {
        // A metric span ending inside a replacement makes Android draw the pill twice.
        // Keep the marks around the token and leave its internal link label to the pill.
        let Range { mut start, mut end } = span.range;
        let inside = |at| {
            let i = styled.atoms.partition_point(|a| a.range.end <= at);
            styled
                .atoms
                .get(i)
                .map(|a| a.range)
                .filter(|r| r.start < at)
        };
        if let Some(range) = inside(start) {
            start = range.end;
        }
        if let Some(range) = inside(end) {
            end = range.start;
        }
        let marker = if quoted(start) { 0 } else { MARKER };
        let drawn = BOLD | ITALIC | CODE | STRIKE | LINK | marker;
        row(start, end, (span.style & drawn).into());
    }
    let mut quoted = quote_lookup();
    for replacement in styled.replaced {
        let Range { start, end } = replacement.range;
        let look = match replacement.with {
            Replacement::Bullet => -2,
            Replacement::TaskBox(false) => -3,
            Replacement::TaskBox(true) => -4,
            Replacement::Rule => -6,
            Replacement::Footnote(_) if quoted(start) => continue,
            Replacement::Footnote(_) => i32::from(MARKER),
        };
        rows.extend([start as i32, end as i32, look]);
    }
    for range in styled.hidden {
        // A closing angle bracket in an inline link is not a quote prefix.
        let start = range.start as usize;
        let quote = source[start] == u16::from(b'>')
            && source[..start]
                .iter()
                .rev()
                .take_while(|&&c| c != u16::from(b'\n'))
                .all(|&c| c == u16::from(b' ') || c == u16::from(b'>'));
        let end = range.end as usize;
        let mut at = start;
        // The styler joins adjacent hidden ranges, including inline marks after a quote.
        if quote {
            while at < end && source[at] == u16::from(b'>') {
                let bar = at;
                at += 1;
                if at < end && source[at] == u16::from(b' ') {
                    at += 1;
                }
                rows.extend([bar as i32, at as i32, -5]);
            }
        }
        if at < end {
            rows.extend([at as i32, end as i32, -1]);
        }
    }
    rows
}

/// The edit of a command as one replacement, which is one step of Undo.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    /// The start and end of the replaced text, then of the selection after it.
    pub ranges: Option<[u32; 4]>,
    pub text: String,
    /// What a screen reader says about a moved block.
    pub said: String,
}

/// `words` is the command and its argument with a line feed between them.
pub fn format(source: &[u16], selection: Range, words: &str) -> Formatted {
    let mut out = Formatted::default();
    let Ok(text) = String::from_utf16(source) else {
        return out;
    };
    let (name, argument) = words.split_once('\n').unwrap_or((words, ""));
    let edit = match BlockMove::command(name).filter(|_| argument.is_empty()) {
        Some(step) => {
            out.said = step.announcement(&text, selection);
            step.edit(&text, selection)
        }
        None => wire::replacements(&text, &[selection], name, argument)
            .ok()
            .map(|(replacements, after)| Edit {
                replacements,
                selection: after[0],
            }),
    };
    let Some(edit) = edit else { return out };
    let (Some((first, _)), Some((last, _))) = (edit.replacements.first(), edit.replacements.last())
    else {
        return out;
    };
    let [start, end] = [first.start as usize, last.end as usize];
    let after: Vec<u16> = edit.apply(&text).encode_utf16().collect();
    let value = &after[start..after.len() - (source.len() - end)];
    if value != &source[start..end] {
        out.text = String::from_utf16_lossy(value);
        let Range { start: a, end: b } = edit.selection;
        out.ranges = Some([start as u32, end as u32, a, b]);
    }
    out
}
