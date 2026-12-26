//! An image without a text alternative and a dialog without a name (LLP 1172.024 V11).
//!
//! An `image` needs a nonempty `alt`, `aria-label` or `aria-labelledby`, or `alt=""` for
//! decoration. A hidden image needs none, nor does an image in a named control, whose name
//! replaces it. A `dialog`, and an element with a literal `dialog` or `alertdialog` role, needs
//! `aria-label`, `aria-labelledby` or `title`. An alert can take its name from its first text.
//! The compiler accepts a name that it cannot read.

use super::names::{classify, Call, Names, WIDGETS};
use super::{has, literal};
use crate::LowerError;
use contract_syntax::{Attr, Expr, Instance, Node, Span};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub(crate) const IMAGE: &str = "lower-image-unnamed";
pub(crate) const DIALOG: &str = "lower-dialog-unnamed";

/// What a finding with this id is about: an `image` or a `dialog` that nothing describes.
/// The last sentence of its message says what to write.
pub fn undescribed(id: &str) -> Option<&'static str> {
    match id {
        IMAGE => Some("image"),
        DIALOG => Some("dialog"),
        _ => None,
    }
}

/// Whether these findings refuse a program for `target`, or only warn. This is the one place that
/// decides. A program compiled for no target is not refused.
pub(crate) fn refuses(target: Option<&str>) -> bool {
    target == Some("web")
}

/// The body of a component that a call left unexpanded, as that call reads it.
pub(super) type Body<'a> = Rc<(&'a str, Call<'a>)>;

/// Where an element stands: the instance of the expanded root, or the body that holds it.
pub(super) type Place<'a> = (u32, Option<Body<'a>>);

/// The findings of one walk, each with every place that has it.
#[derive(Default)]
pub(super) struct Described<'a> {
    found: BTreeMap<Span, (LowerError, BTreeSet<Place<'a>>)>,
    calls: BTreeMap<Body<'a>, BTreeSet<(Span, Place<'a>)>>,
}

/// A finding, and the calls that include its element.
pub(crate) type Finding = (LowerError, Vec<Span>);

impl<'a> Described<'a> {
    pub(super) fn call(&mut self, body: &Body<'a>, span: Span, place: &Place<'a>) {
        let calls = self.calls.entry(body.clone()).or_default();
        calls.insert((span, place.clone()));
    }

    pub(super) fn element(
        &mut self,
        (tag, attrs, span): (&str, &[Attr], Span),
        at: &Call<'a>,
        place: &Place<'a>,
    ) {
        let (id, message) = if let Some(message) = image(tag, attrs, at) {
            (IMAGE, message)
        } else if dialog(tag, attrs)
            && !["aria-label", "aria-labelledby", "title"]
                .iter()
                .any(|name| at.given(attrs, name))
        {
            (DIALOG, "This dialog has no accessible name. A heading alone does not name the dialog. Give the heading id=\"dialog-title\" and the dialog aria-labelledby=\"dialog-title\", or set aria-label on the dialog".into())
        } else {
            return;
        };
        let error = LowerError { id, message, span };
        let (_, places) = (self.found.entry(span)).or_insert((error, BTreeSet::new()));
        places.insert(place.clone());
    }

    pub(super) fn findings(self, instances: &[Instance]) -> Vec<Finding> {
        let Self { found, calls } = self;
        (found.into_values())
            .map(|(error, places)| {
                let mut spans = BTreeSet::new();
                let mut seen = places.clone();
                let mut pending: Vec<_> = places.into_iter().collect();
                while let Some((instance, body)) = pending.pop() {
                    let mut above = instances.get(instance as usize);
                    while let Some((call, parent)) = above.and_then(|i| Some((i.call, i.parent?))) {
                        spans.insert(call);
                        above = instances.get(parent as usize);
                    }
                    for (span, place) in body.iter().filter_map(|b| calls.get(b)).flatten() {
                        spans.insert(*span);
                        if seen.insert(place.clone()) {
                            pending.push(place.clone());
                        }
                    }
                }
                (error, spans.into_iter().collect())
            })
            .collect()
    }
}

/// The value of an attribute that lowering reads as a constant.
fn constant(attrs: &[Attr], names: &[&str]) -> Option<Expr> {
    let attr = attrs.iter().rev().find(|a| names.contains(&&*a.name))?;
    let mut value = &attr.value;
    while let Expr::Typed(inner, ..) = value {
        value = inner;
    }
    Some(value.clone())
}

fn hidden(attrs: &[Attr]) -> Option<bool> {
    match constant(attrs, &["aria-hidden"])? {
        Expr::Bool(hidden, _) => Some(hidden),
        Expr::Str(word, _) => Some(word == "true"),
        _ => None,
    }
}

fn image(tag: &str, attrs: &[Attr], at: &Call<'_>) -> Option<String> {
    if tag != "image" {
        return None;
    }
    if let Some(label) = constant(attrs, &["alt", "aria-label"]) {
        let Expr::Str(label, _) = label else {
            return None;
        };
        if !label.is_empty() {
            return label.trim().is_empty().then(|| {
                r#"This image alternative contains only whitespace. Describe the image or remove the whitespace to write `alt=""` for decoration"#.into()
            });
        }
        let conflict = if has(attrs, "tabindex") {
            "tabindex"
        } else if literal(attrs, "role") == Some("img") {
            "role"
        } else if hidden(attrs) == Some(false) {
            "aria-hidden"
        } else {
            return None;
        };
        return Some(format!(
            "An empty image alternative conflicts with `{conflict}`. Remove `{conflict}` for decoration or describe the image with a nonempty `alt`"
        ));
    }
    // The web publisher hides an image from the control around it only when it has none of these.
    let own = [
        "role",
        "tabindex",
        "aria-hidden",
        "aria-labelledby",
        "title",
    ];
    let covered = at.hidden || at.control && !own.iter().any(|name| has(attrs, name));
    if covered || hidden(attrs) == Some(true) || at.given(attrs, "aria-labelledby") {
        return None;
    }
    Some(r#"This image has no text alternative. Describe the image with `alt="…"` or mark it as decorative with `alt=""`"#.into())
}

fn dialog(tag: &str, attrs: &[Attr]) -> bool {
    let role = literal(attrs, "role").and_then(crate::roles::applied);
    tag == "dialog" || matches!(role, Some("dialog" | "alertdialog"))
}

impl<'a> Names<'a> {
    /// What the contents of an element inherit from it, with `at` the call inside it.
    pub(super) fn cover(&mut self, node: &'a Node, at: &mut Call<'a>) {
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = node
        else {
            return;
        };
        at.hidden |= hidden(attrs) == Some(true);
        at.control |= match classify(tag, attrs) {
            Ok(_) => true,
            // A computed role covers the contents only when each of its values is a widget.
            Err(None) if has(attrs, "role") => {
                let role = &attrs.iter().rev().find(|a| a.name == "role").unwrap().value;
                let widget = |text: Option<&str>| {
                    let role = text.and_then(crate::roles::applied);
                    role.filter(|role| WIDGETS.contains(role)).ok_or(())
                };
                crate::roles::literals(role, &mut |text, _| widget(text).map(drop)).is_ok()
                    && (at.own(attrs) || self.content(children, false, at).is_none())
            }
            Err(_) => false,
        };
    }
}
