//! `lower-text-untranslated` (LLP 1060): words written in the view of an app that has strings tables
//! for two languages or more. They stay in the source's language in every one of them, and the
//! tables' own checks see only the keys that `t` reads.
//!
//! An element with `lang` says which language its words are in, so its words are quiet.

use crate::repeats::{Once, Repeats};
use crate::LowerError;
use contract_syntax::{Expr, Node, TemplatePart};
use contract_types::Checked;

/// Elements whose own argument is text that a reader sees.
const SHOWN: &[&str] = &[
    "text", "p", "strong", "em", "button", "link", "a", "label", "h1", "h2", "h3", "h4", "h5", "h6",
];
/// Attributes that a reader sees or hears.
const READ: &[&str] = &[
    "placeholder",
    "aria-label",
    "aria-description",
    "alt",
    "title",
];

pub(super) fn check(checked: &Checked<'_>, repeats: &Repeats, out: &mut Vec<LowerError>) {
    let tables = checked.types.shapes.strings.as_ref();
    if tables.is_none_or(|strings| strings.tables.len() < 2) {
        return;
    }
    let mut once = Once::new(repeats);
    let mut stack: Vec<&Node> = checked.expanded.root.view.iter().rev().collect();
    while let Some(node) = stack.pop() {
        if let Node::Element {
            tag,
            positional,
            attrs,
            ..
        } = node
        {
            if super::has(attrs, "lang") {
                continue;
            }
            let own = positional.iter().take(1);
            let own = own.filter(|_| SHOWN.contains(&tag.as_str()));
            let read = attrs.iter().filter(|a| READ.contains(&a.name.as_str()));
            for shown in own.chain(read.map(|a| &a.value)) {
                let mut leaves = Vec::new();
                crate::theme::leaves(shown, &mut Vec::new(), &mut leaves);
                out.extend(leaves.into_iter().filter(|e| words(e)).map(|e| LowerError {
                    id: "lower-text-untranslated",
                    message: "these words stay as written in every language of this app's `strings` tables. Put them in the tables and write `t(\"key\")`. If they are the same in every language, as a name is, give the element the `lang` they are in".into(),
                    span: e.span(),
                }));
            }
        }
        let lists: Vec<_> = node
            .child_lists()
            .filter(|list| once.first(list, || ()))
            .collect();
        stack.extend(lists.into_iter().rev().flatten().rev());
    }
}

/// Whether a literal holds a word: two letters or more in a row. A unit beside a number can be one
/// letter, and a symbol or an emoji reads the same in every language.
fn words(e: &Expr) -> bool {
    let word = |text: &str| {
        text.split(|c: char| !c.is_alphabetic())
            .any(|run| run.chars().nth(1).is_some())
    };
    match e {
        Expr::Str(text, _) => word(text),
        Expr::Template(parts, _) => parts
            .iter()
            .any(|part| matches!(part, TemplatePart::Text(text) if word(text))),
        _ => false,
    }
}
