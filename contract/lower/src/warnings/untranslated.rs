//! `lower-text-untranslated` (LLP 1060): words written in the view of an app whose strings tables
//! hold texts in two languages or more. They stay in the source's language in every one of them, and
//! the tables' own checks see only the keys that `t` reads.
//!
//! An element with `lang` says which language its words are in, so its words are quiet.

use crate::repeats::{Once, Repeats};
use crate::LowerError;
use contract_syntax::{BinOp, Expr, Node, TemplatePart};
use contract_types::{strings::Strings, Checked};
use exact_kernel_style::PropId;
use std::collections::BTreeSet;

/// Attributes that a reader sees or hears.
const READ: &[&str] = &[
    "placeholder",
    "aria-label",
    "aria-description",
    "aria-valuetext",
    "alt",
    // `head` alone has these two.
    "title",
    "description",
];

pub(super) fn check(checked: &Checked<'_>, repeats: &Repeats, out: &mut Vec<LowerError>) {
    let tables = checked.types.shapes.strings.as_ref();
    if !tables.is_some_and(|strings| translated(strings)) {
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
            let text = crate::tags::tag(tag).is_some_and(|t| t.positional == Some(PropId::Text));
            let own = positional.first().filter(|_| text);
            let read = attrs.iter().filter(|a| READ.contains(&a.name.as_str()));
            for shown in own.into_iter().chain(read.map(|a| &a.value)) {
                let written = leaves(shown).into_iter().filter(|e| words(e));
                out.extend(written.map(|e| LowerError {
                    id: "lower-text-untranslated",
                    message: "these words stay as written in every language of this app's `strings` tables. Put them in the tables and write `t(\"key\")`. If they are the same in every language, as a name is, give the element the `lang` they are in. `head` takes no `lang`: put them in the base table alone, which every other language falls back to".into(),
                    span: e.span(),
                }));
            }
        }
        let lists: Vec<_> = node
            .child_lists()
            .filter(|list| once.first(list, || ()))
            .collect();
        stack.extend(lists.into_iter().flatten().rev());
    }
}

/// Whether the tables hold texts in two languages. An empty table only chooses how dates and
/// numbers are written, and a region alone, as in `en` and `en-GB`, makes no second language. A
/// region that changes the script does, as in `zh-CN` and `zh-TW`.
fn translated(strings: &Strings) -> bool {
    let filled = strings.tables.iter().filter(|(_, texts)| !texts.is_empty());
    let names: Vec<_> = filled.map(|(name, _)| name).collect();
    if names.len() < 2 {
        return false;
    }
    let expander = icu_locale::LocaleExpander::new_extended();
    let languages = names.into_iter().filter_map(|name| {
        let mut id = name.parse::<icu_locale::Locale>().ok()?.id;
        expander.maximize(&mut id);
        Some((id.language, id.script))
    });
    languages.collect::<BTreeSet<_>>().len() > 1
}

/// Every expression whose value `e` may be.
fn leaves(e: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
    crate::theme::leaves(e, &mut Vec::new(), &mut out);
    out
}

/// Whether a text written here holds a word: two letters or more in a row. A unit beside a number
/// can be one letter, and a symbol or an emoji reads the same in every language.
fn words(e: &Expr) -> bool {
    let word = |text: &str| {
        text.split(|c: char| !c.is_alphabetic())
            .any(|run| run.chars().nth(1).is_some())
    };
    let inside = |e| leaves(e).into_iter().any(words);
    match e {
        Expr::Str(text, _) => word(text),
        Expr::Template(parts, _) => parts.iter().any(|part| match part {
            TemplatePart::Text(text) => word(text),
            TemplatePart::Expr(e) => inside(e),
        }),
        Expr::Binary(BinOp::Add, a, b, _) => inside(a) || inside(b),
        Expr::EnumMatch { arms, .. } => arms.iter().any(|arm| inside(&arm.body)),
        Expr::Typed(e, ..) | Expr::Some(e, _) => inside(e),
        _ => false,
    }
}
