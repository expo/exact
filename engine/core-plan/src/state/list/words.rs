//! The words of a list's rows, for a selection that goes past the rows of its window
//! (LLP 1252.000 D4).
use super::*;
use exact_core::scene_delta::Field;
use exact_core::style_ir::StylePropId as P;
use exact_schema::WhiteSpace;

/// The rows that a selection covers, as they were at the last check.
pub struct HeldRows {
    list: SlotId,
    rows: List,
}

/// A paragraph of a row, before its white space collapses.
#[derive(Debug, PartialEq)]
pub struct RowText {
    pub white_space: WhiteSpace,
    pub text: String,
}

struct Reader<'a> {
    paragraphs: &'a BTreeSet<u32>,
    found: Vec<RowText>,
}

fn white_space(word: &str) -> WhiteSpace {
    match word {
        "nowrap" => WhiteSpace::Nowrap,
        "pre" => WhiteSpace::Pre,
        "pre-wrap" => WhiteSpace::PreWrap,
        "pre-line" => WhiteSpace::PreLine,
        _ => WhiteSpace::Normal,
    }
}

fn transform(word: &str) -> u8 {
    let words = ["none", "uppercase", "lowercase", "capitalize"];
    words.iter().position(|w| *w == word).unwrap_or(0) as u8
}

impl Reader<'_> {
    fn read(&mut self, node: &Node<Value>, (mut space, mut case): (WhiteSpace, u8), inside: bool) {
        for (field, value) in &node.fields {
            let Some(word) = value.as_ref().and_then(Value::as_str) else {
                continue;
            };
            match field {
                Field::Style(P::WHITE_SPACE, _) => space = white_space(word),
                Field::Style(P::TEXT_TRANSFORM, _) => case = transform(word),
                _ => {}
            }
        }
        let paragraph = self.paragraphs.contains(&node.declaration);
        if paragraph {
            self.found.push(RowText {
                white_space: space,
                text: String::new(),
            });
        }
        let inside = inside || paragraph;
        if let (true, Some(text)) = (inside, node.row.text.as_ref().and_then(Value::as_str)) {
            let shown = exact_core::style_ir::apply_text_transform(text, case);
            self.found.last_mut().expect("paragraph").text += &shown;
        }
        for child in &node.children {
            self.read(child, (space, case), inside);
        }
    }
}

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// The mounted rows of each list that selects them, by the element around their content.
    pub fn row_places(&self) -> Vec<(SlotId, usize)> {
        let slots = self.virtualized_list_slots();
        let lists = slots.iter().filter_map(|slot| self.list(*slot));
        lists
            .filter(|list| {
                self.plan.regions[list.site.region as usize]
                    .parent
                    .is_some_and(|at| {
                        crate::style_selection::selects_rows(&self.plan, &self.plan.node(at))
                    })
            })
            .flat_map(|list| list.mounted.iter())
            .filter_map(|mounted| match mounted.child {
                Child::Row(at) => Some((mounted.slot?, at)),
                Child::Space(..) => None,
            })
            .collect()
    }

    /// The paragraphs of some rows that belong to the selection of the list. A row that cannot be
    /// read ends the answer.
    pub fn row_words(
        &self,
        id: SlotId,
        rows: Range<usize>,
        found: &mut dyn FnMut(usize, Vec<RowText>),
    ) -> Option<()> {
        let list = self.list(id)?;
        let declaration = self.plan.regions[list.site.region as usize].parent?;
        let paragraphs =
            &crate::style_selection::list_paragraphs::<SELECT>(&self.plan, declaration);
        let style = self.core.computed_style(id)?;
        let outer = match style.white_space() {
            1 => WhiteSpace::Nowrap,
            2 => WhiteSpace::Pre,
            3 => WhiteSpace::PreWrap,
            4 => WhiteSpace::PreLine,
            _ => WhiteSpace::Normal,
        };
        for row in rows {
            list.get_row(row)?;
            let node = self.evaluate_row(list, row)?.node;
            let mut reader = Reader {
                paragraphs,
                found: Vec::new(),
            };
            reader.read(&node, (outer, style.text_transform()), false);
            found(row, reader.found);
        }
        Some(())
    }

    pub fn hold_rows(&self, list: SlotId) -> Option<HeldRows> {
        let rows = self.list(list)?.clone();
        Some(HeldRows { list, rows })
    }

    /// Whether each held row is still there with the same item. Rows added after them join them.
    pub fn holds_rows(&self, held: &mut HeldRows) -> bool {
        let Some(now) = self.list(held.list) else {
            return false;
        };
        let old = &held.rows;
        let untouched = Rc::ptr_eq(&now.items, &old.items)
            && Rc::ptr_eq(&now.prefix, &old.prefix)
            && Rc::ptr_eq(&now.suffix, &old.suffix)
            && now.fresh.is_empty()
            && old.fresh.is_empty()
            && now.len() == old.len();
        let same = |i| {
            let (now, old) = (now.row(i), old.row(i));
            now.identity == old.identity && exact_core_eval::equivalent(&now.item, &old.item)
        };
        let kept = untouched || old.len() <= now.len() && (0..old.len()).all(same);
        if kept && !untouched {
            held.rows = now.clone();
        }
        kept
    }
}
