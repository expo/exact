//! What a link in a text looks like: as a browser draws one that the page gives no look.
use crate::lower::UNDERLINE;
use exact_scene::exgl::{ExglDocument, ExglRun};
use std::{mem, ops::Range};

/// CSS's `LinkText` where the scheme is light, and where it is dark, as Chrome has them.
const INK: [u32; 2] = [0x0000_eeff, 0x9e9e_ffff];

/// Underlines the links of a text, and gives them their colour. `links` are byte ranges in its words.
pub fn mark_links(text: &mut ExglDocument, links: &[Range<usize>], dark: bool) {
    let inside = |at: u32| links.iter().any(|link| link.contains(&(at as usize)));
    for line in &mut text.lines {
        for run in mem::take(&mut line.runs) {
            let same = |a: &_, b: &_| inside(source(a)) == inside(source(b));
            line.runs.extend(run.glyphs.chunk_by(same).map(|glyphs| {
                let mut part = ExglRun {
                    glyphs: glyphs.to_vec(),
                    ..run
                };
                if inside(source(&glyphs[0])) {
                    part.color_rgba = INK[usize::from(dark)];
                    part.decorations |= UNDERLINE;
                }
                part
            }));
        }
    }
}

fn source(glyph: &exact_scene::exgl::ExglGlyph) -> u32 {
    glyph.source_start
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_scene::exgl::{ExglGlyph, ExglLine};

    #[test]
    fn only_the_words_of_a_link_have_its_look() {
        let glyph = |at| ExglGlyph {
            source_start: at,
            source_end: at + 1,
            ..Default::default()
        };
        let run = |bytes: Range<u32>| ExglRun {
            glyphs: bytes.map(glyph).collect(),
            ..Default::default()
        };
        let mut text = ExglDocument {
            lines: vec![ExglLine {
                runs: vec![run(0..6), run(6..9)],
                ..Default::default()
            }],
            ..Default::default()
        };
        mark_links(&mut text, &[2..4, 6..9], true);
        let runs = text.lines[0].runs.iter();
        let runs = runs.map(|run| (run.glyphs.len(), run.color_rgba, run.decorations));
        let (link, plain) = ((INK[1], UNDERLINE), (0, 0));
        let expected = [(2, plain), (2, link), (2, plain), (3, link)];
        let expected = expected.map(|(count, (ink, line))| (count, ink, line));
        assert_eq!(runs.collect::<Vec<_>>(), expected);
    }
}
