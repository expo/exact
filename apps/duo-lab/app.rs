//! Duo Lab compiled app code (`LLP 1279`).
//!
//! Deterministic fixture generator for items, document sections, feed rows, and
//! keyboard list rows.

#![deny(warnings)]

use exact_app::{Error, Table};
use exact_types::{Block, Document, FeedRow, ImageRow, Item, KeyboardRow};

exact_app::export!(DuoData: items, imageRows, document, feed, keyboardRows);

const MULTIPLIER: u32 = 1664525;
#[rustfmt::skip]
const WORDS: [&str; 67] = [
    "fold", "hinge", "panel", "segment", "posture", "viewport", "inset", "band", "margin", "layout", "continuous", "folded",
    "open", "book", "half", "closed", "cover", "inner", "display", "scale", "raster", "text", "cache", "reflow", "column", "pane",
    "list", "detail", "sheet", "keyboard", "route", "push", "back", "tab", "scroll", "offset", "frame", "commit", "settle", "clock",
    "web", "kernel", "runner", "host", "agent", "plan", "bake", "contract", "style", "length", "width", "height", "left", "right",
    "top", "bottom", "row", "gap", "padding", "border", "radius", "shadow", "image", "caption", "feed", "note", "draft",
];
#[rustfmt::skip]
const TITLES: [&str; 24] = [
    "The division region", "Two postures, no more", "Segments count from the left", "The band belongs to nobody",
    "A closed Duo is continuous", "Width is the only cover fact", "Occlusions are insets", "The hinge relayouts",
    "One ABI entry", "The web resolves env() itself", "Chromium is the oracle", "prefer segments 2x1",
    "Index past the grid", "No fallback argument", "The bake answers continuous", "A fold mid-reading",
    "Keyboard across a fold", "Sheet across a fold", "Push across a fold", "Scroll across a fold",
    "Both sessions follow", "Rotation is not here", "Split View is not here", "The margins are UIKit's",
];
const HANDLES: [&str; 10] = [
    "ada", "bram", "cleo", "dev", "esme", "finn", "greta", "hollis", "ines", "jude",
];

#[derive(Default)]
struct DuoData;

struct Lcg {
    state: u32,
}

impl Lcg {
    fn index(&mut self, upper: usize) -> usize {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(1013904223);
        ((u64::from(self.state) * upper as u64) >> 32) as usize
    }

    fn sentence(&mut self, words: usize) -> String {
        let mut text = String::with_capacity(words * 12);
        self.append_sentence(&mut text, words);
        text
    }

    fn append_sentence(&mut self, text: &mut String, words: usize) {
        let start = text.len();
        text.push_str(WORDS[self.index(WORDS.len())]);
        text[start..start + 1].make_ascii_uppercase();
        for _ in 1..words {
            text.push(' ');
            text.push_str(WORDS[self.index(WORDS.len())]);
        }
        text.push('.');
    }

    fn paragraph(&mut self, sentences: usize) -> String {
        let mut text = String::with_capacity(sentences * 128);
        for i in 0..sentences {
            if i > 0 {
                text.push(' ');
            }
            let words = 8 + self.index(10);
            self.append_sentence(&mut text, words);
        }
        text
    }
}

impl DuoData {
    async fn items(&self) -> Result<Vec<Item>, Error> {
        let mut next = Lcg { state: 1076 };
        let mut rows = Vec::with_capacity(TITLES.len());
        for (i, title) in TITLES.iter().enumerate() {
            let words = 6 + next.index(6);
            let summary = next.sentence(words);
            let body = [4, 5, 3]
                .into_iter()
                .map(|count| next.paragraph(count))
                .collect();
            rows.push(Item {
                id: (i + 1) as f64,
                title: (*title).into(),
                summary,
                body,
            });
        }
        Ok(rows)
    }

    async fn image_rows(&self) -> Result<Table<ImageRow>, Error> {
        Ok(Vec::new().into())
    }

    async fn document(&self) -> Result<Document, Error> {
        let mut next = Lcg { state: 951 };
        let mut blocks = vec![String::from(
            "A long document for the text caches: headings, paragraphs, lists and code, laid out at 951 points and again at 466.",
        )];
        for section in 1..=14 {
            let heading = next.sentence(3);
            blocks.push(format!("## {section}. {}", heading.trim_end_matches('.')));
            for _ in 0..4 {
                let sentences = 5 + next.index(4);
                blocks.push(next.paragraph(sentences));
            }
            let heading = next.sentence(2);
            blocks.push(format!("### {}", heading.trim_end_matches('.')));
            blocks.push(
                (0..5)
                    .map(|_| {
                        let words = 6 + next.index(8);
                        format!("- {}", next.sentence(words))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            blocks.push(format!(
                "```\nfn segment(x: u8, y: u8) -> Rect {{ grid[y * cols + x] }} // {section}\nlet posture = if any_division_active {{ \"folded\" }} else {{ \"continuous\" }};\n```"
            ));
            for _ in 0..2 {
                let sentences = 4 + next.index(4);
                blocks.push(next.paragraph(sentences));
            }
            blocks.push(format!("> {}", next.sentence(12)));
        }
        Ok(Document {
            blocks: blocks
                .into_iter()
                .enumerate()
                .map(|(id, text)| Block {
                    id: id as f64,
                    text,
                })
                .collect(),
        })
    }

    async fn feed(&self) -> Result<Table<FeedRow>, Error> {
        let mut next = Lcg { state: 669 };
        Ok((0..200)
            .map(|i| {
                let sentences = 1 + next.index(3);
                FeedRow {
                    id: (i + 1) as f64,
                    who: HANDLES[i % HANDLES.len()].into(),
                    body: next.paragraph(sentences),
                }
            })
            .collect())
    }

    async fn keyboard_rows(&self) -> Result<Table<KeyboardRow>, Error> {
        Ok((0..40).map(|id| KeyboardRow { id: id as f64 }).collect())
    }
}
