//! `lower-byte-bound`: text that a person types goes to a server that bounds its UTF-8 bytes,
//! and nothing counts them. The server refuses a longer text each time, which the app sees as
//! a failed request.
//!
//! The bounds are those that a generated client writes after a field. One warning names every
//! such field of the app. A `maxlength` of a third of the bound is quiet, since a UTF-16 unit
//! takes at most 3 bytes, and so is an app that counts bytes or reads `InvalidArguments`.

use super::{clock::visit_statements, first_page::exprs, launch::authored};
use crate::LowerError;
use contract_syntax::{Component, Expr, Node, Span, Stmt, TemplatePart};
use contract_types::Checked;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn check(checked: &Checked<'_>, out: &mut Vec<LowerError>) {
    let root = &checked.expanded.root;
    let Some(syntax) = checked.file.vnext().filter(|v| !v.byte_bounds.is_empty()) else {
        return;
    };
    let typed = typed(root);
    let mut found: Vec<(Span, String, String, u32, &str)> = Vec::new();
    for action in &root.actions {
        let of = |s: &Stmt, locals: &[(String, Texts)]| match s {
            Stmt::Let { expr, .. } => texts(root, expr, locals),
            _ => Texts::new(),
        };
        visit_statements(&action.body, &mut Vec::new(), &of, &mut |s, locals| {
            let Stmt::Send {
                target,
                source,
                args,
                ..
            } = s
            else {
                return;
            };
            if !checked.file.sources.iter().any(|s| s.name == *source) {
                return;
            }
            for e in args.iter().flat_map(Expr::walk) {
                let Expr::Call(shape, fields, _) = e else {
                    continue;
                };
                for field in fields {
                    let Expr::NamedArg(name, value, span) = field else {
                        continue;
                    };
                    let bound = syntax.byte_bounds.get(&(shape.clone(), name.clone()));
                    let long = |most: u32| {
                        texts(root, value, locals).iter().any(|(text, cut)| {
                            let length = typed.get(text);
                            length.is_some_and(|n| n.min(*cut) * 3.0 > f64::from(most))
                        })
                    };
                    if let Some(most) = bound.copied().filter(|most| long(*most)) {
                        let shape = authored(shape).to_owned();
                        found.push((*span, shape, name.clone(), most, target));
                    }
                }
            }
        });
    }
    let mut said = BTreeSet::new();
    found.retain(|(_, shape, name, ..)| said.insert((shape.clone(), name.clone())));
    let Some((span, shape, name, most, target)) = found.first() else {
        return;
    };
    if counts(checked) {
        return;
    }
    let others = found[1..]
        .iter()
        .map(|(_, shape, name, most, _)| format!("`{shape}.{name}` ({most})"));
    let others = others.collect::<Vec<_>>().join(", ");
    let also = match others.is_empty() {
        true => String::new(),
        false => format!(". The same goes for {others}"),
    };
    let (third, target) = (most / 3, authored(target));
    out.push(LowerError {
        id: "lower-byte-bound",
        message: format!(
            "the server takes at most {most} bytes for `{shape}.{name}`, and nothing here counts the bytes of what a person types. `maxlength` counts letters, and one letter can take 3 bytes. The server refuses a longer text every time, and the app sees only `failed({target})`, so trying again never helps. Set `maxlength={third}`, which always fits, or refuse more than {most} bytes before the `send`: `fn byteLength(text: string) -> number = 2 * encodeURIComponent(text).replaceAll(\"%\", \"\").length - encodeURIComponent(text).length`{also}"
        ),
        span: *span,
    });
}

/// States that hold text, each with the most UTF-16 units that come of it.
type Texts = BTreeMap<String, f64>;

/// Each state that a text field shows, with the field's literal `maxlength`.
fn typed(root: &Component) -> Texts {
    let mut found = Texts::new();
    for node in Node::walk(&root.view) {
        let Node::Element { tag, attrs, .. } = node else {
            continue;
        };
        let attr = |name: &str| attrs.iter().find(|a| a.name == name).map(|a| &a.value);
        // What these types hold is ASCII of a fixed form.
        let fixed = matches!(attr("type"), Some(Expr::Str(kind, _)) if matches!(&**kind, "number" | "date" | "time" | "datetime-local" | "month" | "week" | "color"));
        if !matches!(&**tag, "input" | "textarea") || fixed {
            continue;
        }
        let Some(state) = attr("value").and_then(path) else {
            continue;
        };
        let most = match attr("maxlength") {
            Some(Expr::Number(n, _)) => *n,
            _ => f64::INFINITY,
        };
        let length = found.entry(state).or_insert(most);
        *length = length.max(most);
    }
    found
}

/// `draft.title` as written.
fn path(e: &Expr) -> Option<String> {
    match e {
        Expr::Ident(name, _) => Some(name.clone()),
        Expr::Member(of, field, _) => Some(format!("{}.{field}", path(of)?)),
        _ => None,
    }
}

/// The states whose text `e` carries, through derives and `let`s.
fn texts(root: &Component, e: &Expr, locals: &[(String, Texts)]) -> Texts {
    let mut found = Texts::new();
    let mut add = |text: &str, most: f64| {
        let length = found.entry(text.to_owned()).or_insert(most);
        *length = length.max(most);
    };
    let (mut next, mut read) = (vec![(e, f64::INFINITY)], BTreeSet::new());
    while let Some((e, most)) = next.pop() {
        match e {
            Expr::Ident(name, _) => {
                if let Some((_, texts)) = locals.iter().rev().find(|(local, _)| local == name) {
                    texts.iter().for_each(|(text, n)| add(text, n.min(most)));
                } else if let Some(derive) = root.derives.iter().find(|d| d.name == *name) {
                    next.extend(read.insert(name).then_some((&derive.expr, most)));
                } else {
                    add(name, most);
                }
            }
            Expr::Member(..) => path(e).iter().for_each(|text| add(text, most)),
            Expr::Template(parts, _) => next.extend(parts.iter().filter_map(|part| match part {
                TemplatePart::Expr(e) => Some((e, most)),
                _ => None,
            })),
            Expr::Ternary(_, then, otherwise, _) => {
                next.extend([(&**then, most), (&**otherwise, most)])
            }
            Expr::Some(of, _) | Expr::Typed(of, ..) => next.push((of, most)),
            Expr::Binary(contract_syntax::BinOp::Add, a, b, _) => {
                next.extend([(&**a, most), (&**b, most)])
            }
            Expr::Call(name, args, _)
                if matches!(
                    &**name,
                    "trim" | "toLowerCase" | "toUpperCase" | "normalize" | "replaceAll"
                ) =>
            {
                next.extend(args.first().map(|text| (text, most)));
            }
            Expr::Call(name, args, _) if name == "slice" => {
                if let [text, Expr::Number(from, _), Expr::Number(to, _)] = &args[..] {
                    next.push((text, most.min(to - from)));
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether an expression that the app uses escapes text to count its bytes, or names the
/// server's answer to an argument out of bounds.
fn counts(checked: &Checked<'_>) -> bool {
    let (mut found, mut called) = (false, Vec::new());
    let mut read = |e: &Expr, called: &mut Vec<String>| {
        for e in e.walk() {
            match e {
                Expr::Str(text, _) => found |= text == "InvalidArguments",
                Expr::Call(name, args, _) => {
                    let escaped = |e: &Expr| matches!(e, Expr::Call(name, ..) if name == "encodeURIComponent");
                    found |= name == "length" && args.iter().flat_map(Expr::walk).any(escaped);
                    called.push(name.clone());
                }
                _ => {}
            }
        }
    };
    exprs(&checked.expanded.root, &mut |e| read(e, &mut called));
    let mut seen = BTreeSet::new();
    while let Some(name) = called.pop() {
        if let Some(f) = checked.file.fns.iter().find(|f| f.name == name) {
            if seen.insert(name) {
                read(&f.body, &mut called);
            }
        }
    }
    found
}
