//! Where the letters of a text are, for a host that finds links and selections in it.
use exact_scene::exgl::{ExglDocument, ExglGlyph, ExglLine};
use std::ops::Range;

/// Where the lines of a text are, in CSS pixels from its box, as layout placed them.
#[derive(Default)]
pub struct Lines(pub ExglDocument);

/// The letters of a line in the order that they are drawn in.
fn glyphs(line: &ExglLine) -> impl Iterator<Item = &ExglGlyph> {
    line.runs.iter().flat_map(|run| &run.glyphs)
}

impl Lines {
    /// The line at this height, the nearest one if there is none.
    fn line(&self, y: f32) -> Option<&ExglLine> {
        let lines = &self.0.lines;
        let below = |line: &&ExglLine| y < line.origin_y + line.height;
        lines.iter().find(below).or(lines.last())
    }

    /// The byte in the text whose letter starts nearest to this point.
    pub fn nearest(&self, [x, y]: [f32; 2]) -> usize {
        let Some(line) = self.line(y) else { return 0 };
        let edges = glyphs(line).flat_map(|glyph| {
            let ends = [glyph.source_start, glyph.source_end];
            let [from, to] = if self.0.rtl { [ends[1], ends[0]] } else { ends };
            [(glyph.x, from), (glyph.x + glyph.advance, to)]
        });
        let nearest = edges.min_by(|(a, _), (b, _)| (a - x).abs().total_cmp(&(b - x).abs()));
        nearest.map_or(0, |(_, at)| at as usize)
    }

    /// The byte of the letter at this point.
    pub fn at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        let line = self.line(y).filter(|line| y >= line.origin_y)?;
        let line = (y < line.origin_y + line.height).then_some(line)?;
        let there = |glyph: &&ExglGlyph| (glyph.x..glyph.x + glyph.advance).contains(&x);
        Some(glyphs(line).find(there)?.source_start as usize)
    }

    /// The edges of a box around these bytes for each line that has some of them: left, top, right and
    /// bottom.
    pub fn boxes(&self, bytes: &Range<usize>) -> Vec<[f32; 4]> {
        let boxed = |line: &ExglLine| {
            let within = |glyph: &&ExglGlyph| bytes.contains(&(glyph.source_start as usize));
            let sides = glyphs(line).filter(within);
            let sides = sides.map(|glyph| (glyph.x, glyph.x + glyph.advance));
            let (from, to) = sides.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            Some([from, line.origin_y, to, line.origin_y + line.height])
        };
        self.0.lines.iter().filter_map(boxed).collect()
    }

    /// The word around a byte.
    pub fn word(&self, at: usize) -> Range<usize> {
        let text = &self.0.source_text;
        let letter = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
        let end = text[at..]
            .find(|c| !letter(c))
            .map_or(text.len(), |to| at + to);
        let before = text[..at].char_indices().rev();
        let start = before.take_while(|(_, c)| letter(*c)).last();
        start.map_or(at, |(from, _)| from)..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_scene::exgl::ExglRun;

    /// Two lines of letters that are 10 wide and 20 high.
    fn lines(rows: [&str; 2]) -> Lines {
        let mut at = 0;
        let line = |(row, text): (usize, &str)| {
            let glyphs = text.char_indices().map(|(nth, letter)| ExglGlyph {
                x: nth as f32 * 10.,
                advance: 10.,
                source_start: (at + nth) as u32,
                source_end: (at + nth + letter.len_utf8()) as u32,
                ..Default::default()
            });
            let run = ExglRun {
                glyphs: glyphs.collect(),
                ..Default::default()
            };
            at += text.len();
            ExglLine {
                origin_y: row as f32 * 20.,
                height: 20.,
                runs: vec![run],
                ..Default::default()
            }
        };
        Lines(ExglDocument {
            source_text: rows.concat(),
            lines: rows.into_iter().enumerate().map(line).collect(),
            ..Default::default()
        })
    }

    #[test]
    fn a_point_finds_the_letter_that_it_is_on() {
        let lines = lines(["one two ", "three"]);
        assert_eq!(lines.nearest([14., 5.]), 1);
        assert_eq!(lines.nearest([16., 5.]), 2);
        assert_eq!(lines.nearest([500., 500.]), 13);
        assert_eq!(lines.at([14., 25.]), Some(9));
        assert_eq!(lines.at([60., 25.]), None);
        assert_eq!(lines.word(5), 4..7);
        assert_eq!(lines.word(13), 8..13);
        let boxes = lines.boxes(&(4..10));
        assert_eq!(boxes, [[40., 0., 80., 20.], [0., 20., 20., 40.]]);
    }
}
