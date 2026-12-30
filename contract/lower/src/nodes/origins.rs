use super::*;
use crate::selection::Choice;
use crate::states::Folded;
use std::collections::{BTreeMap, BTreeSet};

/// Where each attribute of an element was written, for the bindings it lowers to.
pub(super) struct WrittenRows<'a> {
    pub(super) states: Option<&'a Folded>,
    pub(super) sheet_len: usize,
    pub(super) class_len: usize,
    pub(super) class_label: Option<&'a str>,
    pub(super) class_spans: &'a BTreeSet<Span>,
    pub(super) class_choices: &'a BTreeMap<String, Choice>,
}

impl WrittenRows<'_> {
    /// Records the origin and the choice of the bindings from `first` on, which `a`, the
    /// attribute at `index`, lowered to.
    pub(super) fn record(
        &self,
        index: usize,
        a: &Attr,
        (first, bindings): (usize, &[BindingsRow]),
        row_choices: &mut BTreeMap<u16, Choice>,
        origins: &mut Vec<Origin>,
    ) {
        let Self {
            states,
            sheet_len,
            class_len,
            class_label,
            class_spans,
            class_choices,
        } = self;
        // A folded state part's (LLP 1121 D8): its class's where
        // the class wrote every state row in it.
        let (class_len, folded) = match states {
            Some(s) if s.early.contains(&index) => (s.class_len, Some(false)),
            Some(s) => (
                s.class_len,
                (index >= s.base_len).then(|| s.by_class[index - s.base_len]),
            ),
            None => (*class_len, None),
        };
        let class = class_label.is_some();
        let pressed = states.is_some_and(|s| index >= s.pressed || s.early.contains(&index));
        // Where an author wrote it (LLP 1122 D6; the source map
        // checks the name at the place against the source). A
        // conditional class and folded state keep their choices in
        // the separate development selection program.
        // A written row's origin is its place's: a class's row is
        // one of the class's attributes, whatever a rewrite (an
        // animation composed, a grouped list's rows inserted) did
        // to its position, a state part's row included. A row the
        // compiler wrote goes by position as before.
        let positioned = class
            && (folded == Some(true)
                || folded.is_none() && index >= *sheet_len && index < class_len);
        let (in_class, sheet_row) = match a.written {
            true => (class && class_spans.contains(&a.span), false),
            false => (positioned, folded.is_none() && index < *sheet_len),
        };
        let written = (a.written && folded.is_none()).then(|| crate::Written {
            span: a.span,
            name: a.name.clone(),
        });
        let origin = if in_class {
            let label = class_label.expect("class attribute").to_owned();
            let written = written.filter(|_| !label.contains('/'));
            Origin::Class(label, written)
        } else if sheet_row {
            Origin::Tag
        } else {
            Origin::Own(written)
        };
        // A folded state row (LLP 1122): its base's attribute
        // where an author wrote it, and each part folded over it, each the class's
        // by its span.
        let fold = states
            .filter(|s| index >= s.base_len && index < s.pressed)
            .map(|s| &s.folds[index - s.base_len]);
        let choice = match fold {
            Some(f) => f
                .selection
                .as_ref()
                .filter(|c| !c.inputs.is_empty() || c.candidates.len() > 1),
            None => class_choices.get(&a.name),
        };
        for b in &bindings[first..] {
            if b.kind == BindingKind::Style {
                row_choices.remove(&b.id);
                if let Some(c) = choice {
                    row_choices.insert(b.id, c.clone());
                }
            }
        }
        let origin = match fold {
            Some(fold) => {
                let class_of = |span: &Span| class_label.filter(|_| class_spans.contains(span));
                let base = fold.base.as_ref().map(|(span, name)| {
                    let w = crate::Written {
                        span: *span,
                        name: name.clone(),
                    };
                    Box::new(match class_of(span) {
                        Some(label) => {
                            Origin::Class(label.to_owned(), (!label.contains('/')).then_some(w))
                        }
                        None => Origin::Own(Some(w)),
                    })
                });
                let parts = (fold.parts.iter())
                    .map(|(state, span)| Origin::State {
                        of: Box::new(match class_of(span) {
                            Some(label) => Origin::Class(label.to_owned(), None),
                            None => Origin::Own(None),
                        }),
                        state,
                        span: *span,
                    })
                    .collect();
                Origin::Folded { base, parts }
            }
            None => origin,
        };
        // `:active`'s, lowered to the press paint: where it is written.
        let origin = match pressed {
            true => Origin::State {
                of: Box::new(origin),
                state: "active",
                span: a.span,
            },
            false => origin,
        };
        origins.resize(bindings.len(), origin);
    }
}
