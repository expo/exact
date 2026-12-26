//! The grouped list's refusals that name an edit (LLP 1116.014 D1, LLP 1116.018).

use super::{is, Stray};
use contract_syntax::{Attr, Expr, Node, Span};
use std::collections::HashSet;

/// LLP 1116.014 D1: the edit that puts a `header` or `footer` where UIKit
/// draws one. Its words may change (`text (on ? "A" : "B")`); what comes and
/// goes is the whole section.
pub(super) fn stray_message(stray: &Stray) -> String {
    let (tag, place) = (
        &stray.tag,
        if stray.tag == "header" {
            "first"
        } else {
            "last"
        },
    );
    match stray.flow {
        None => format!(
            "move `{tag}` to the section's {place} line: a section's `header` comes first and its `footer` last"
        ),
        Some("for") => format!(
            "move `{tag}` to the section's {place} line, outside `for`: a section has one `{tag}`"
        ),
        Some(flow) => format!(
            "move `{tag}` to the section's {place} line, outside `{flow}`: a {tag} that changes is `text (cond ? \"A\" : \"B\")` in it, and one that comes and goes means two `section`s under `{flow}`"
        ),
    }
}

/// The edit for a chain of texts that `attr` keeps from being one.
fn differs(tag: &str, attr: &Attr, how: &How) -> String {
    let name = &attr.name;
    let what = match how {
        How::Alone => format!("`{name}` is on this `text`, but not on every `text` in the `{tag}`"),
        How::Value => format!(
            "`{name}` has another value on this `text` than on the one before it in the `{tag}`"
        ),
        How::Computed => {
            format!("`{name}` is computed on this `text`, one of several in the `{tag}`")
        }
        How::Order => format!(
            "`{name}` is in another place on this `text` than on the one before it in the `{tag}`"
        ),
    };
    format!(
        "{what}. A section's `{tag}` is one label, so the texts that a condition chooses take the same attributes, with the same literal values in the same order; only the words and `testId` can differ. Make `{name}` the same on each, or write one `text` with it: `text (cond ? \"A\" : \"B\") {name}=…`"
    )
}

/// How many texts an `if` / `else if` / `else` chain chooses between, when
/// every arm is one `text` and the chain has an `else`.
fn texts_chosen(node: &Node) -> Option<usize> {
    let Node::When {
        then, otherwise, ..
    } = node
    else {
        return None;
    };
    let arm = |nodes: &[Node]| match nodes {
        [only] if is(only, "text") => Some(1),
        [inner @ Node::When { .. }] => texts_chosen(inner),
        _ => None,
    };
    Some(arm(then)? + arm(otherwise)?)
}

/// LLP 1116.018: the edit for a `header` or `footer` that holds more than one
/// `text`. A repair told only the rule moved or dropped the status a chain of
/// texts showed; this names the edit that keeps every arm, and where it goes.
pub(super) fn label(tag: &str, children: &[Node], span: Span) -> (String, Span) {
    if let [chain] = children {
        if let Err(Unfolded::Differs(attr, how)) = fold(chain) {
            return (differs(tag, &attr, &how), attr.span);
        }
    }
    (shape(tag, children), span)
}

fn shape(tag: &str, children: &[Node]) -> String {
    if tag == "header" && !matches!(children, [Node::When { .. }]) {
        return "Put one `text` or a `column` of text labels in the section header. A label in the column can be a `row` of one `text` and its images.".into();
    }
    match children {
        [chain] => match texts_chosen(chain) {
            Some(n) => format!(
                "write this `{tag}`'s {n} texts as one `text` whose words the same conditions choose, in order: `text (first ? \"A\" : second ? \"B\" : \"C\")` for `if first` / `else if second` / `else`. UIKit draws a section's `{tag}` as one string"
            ),
            None if matches!(chain, Node::When { otherwise, .. } if otherwise.is_empty()) => format!(
                "a `{tag}` shown only while a condition holds is two `section`s under that `if`, the same rows in each and the `{tag}` in one: UIKit draws a section's `{tag}` as one string, and a section with one is spaced differently"
            ),
            None => format!("a section's `{tag}` holds one `text`, the words UIKit draws there"),
        },
        _ => format!(
            "a section's `{tag}` holds one `text`, the words UIKit draws there: join its texts into one, or move the others into the section's rows"
        ),
    }
}

/// Whether `line` is a `row` of one `text` with pictures beside it.
fn pictured(line: &Node) -> bool {
    let Node::Element { tag, children, .. } = line else {
        return false;
    };
    tag == "row"
        && children.iter().filter(|c| is(c, "text")).count() == 1
        && children.iter().all(|c| is(c, "text") || is(c, "image"))
}

/// A column keeps each header label independent. A conditional label
/// still chooses one text at a time.
pub(super) fn text_label(tag: &str, children: &[Node]) -> bool {
    if let [Node::Element {
        tag: column,
        children: labels,
        ..
    }] = children
    {
        if tag == "header" && column == "column" {
            return !labels.is_empty()
                && labels
                    .iter()
                    .all(|label| is(label, "text") || pictured(label));
        }
    }
    matches!(children, [only] if is(only, "text") || fold(only).is_ok())
}

/// Whether `c` is a `header` or `footer` lowering folds into one text
/// ([`fold_label`]) when it labels a grouped list's section: the design
/// server's write check leaves its rows to the build (`theme::scan`).
pub(crate) fn folds(c: &Node, declaration_arms: &HashSet<(u32, u8)>) -> bool {
    fold_label(c, declaration_arms).is_some()
}

/// LLP 1116.017 D3: a `header` or `footer` whose one child is an `if` /
/// `else if` / `else` chain, every arm one `text` with the same literal
/// attributes, is that one `text` with its words chosen by the same
/// conditions in order, and its `testId` too when the arms' differ. A
/// `match` among them is read as an `if` is, its words chosen by a `match`
/// expression. `None` leaves the label as written. A chain is not folded
/// away when one of its arms owns a declaration (`declaration_arms`): what
/// the arm owns would go with it.
pub(super) fn fold_label(label: &Node, declaration_arms: &HashSet<(u32, u8)>) -> Option<Node> {
    let Node::Element {
        tag,
        positional,
        attrs,
        children,
        span,
        instance,
    } = label
    else {
        return None;
    };
    if !matches!(tag.as_str(), "header" | "footer") {
        return None;
    }
    let [chain @ (Node::When { .. } | Node::Match { .. })] = children.as_slice() else {
        return None;
    };
    if !declaration_arms.is_empty()
        && Node::walk(children).any(|node| match node {
            Node::When { tag, .. } | Node::Match { tag, .. } => {
                declaration_arms.contains(&(*tag, 0)) || declaration_arms.contains(&(*tag, 1))
            }
            _ => false,
        })
    {
        return None;
    }
    let (words, text_attrs, text_span) = fold(chain).ok()?;
    Some(Node::Element {
        tag: tag.clone(),
        positional: positional.clone(),
        attrs: attrs.clone(),
        children: vec![Node::Element {
            tag: "text".into(),
            positional: vec![words],
            attrs: text_attrs,
            children: Vec::new(),
            span: text_span,
            instance: *instance,
        }],
        span: *span,
        instance: *instance,
    })
}

/// Why a chain is not one `text`.
enum Unfolded {
    /// An arm is something else than one `text` of words alone.
    Shape,
    Differs(Attr, How),
}

/// How an attribute keeps two arms from being one `text`.
enum How {
    Alone,
    Value,
    Computed,
    Order,
}

type Folded = (Expr, Vec<Attr>, Span);

/// The chain's words as one expression, with the attributes of its one `text`.
fn fold(node: &Node) -> Result<Folded, Unfolded> {
    let arm = |nodes: &[Node]| match nodes {
        [Node::Element {
            tag,
            positional,
            attrs,
            children,
            span,
            ..
        }] if tag == "text" && positional.len() == 1 && children.is_empty() => {
            Ok((positional[0].clone(), attrs.clone(), *span))
        }
        [inner @ (Node::When { .. } | Node::Match { .. })] => fold(inner),
        _ => Err(Unfolded::Shape),
    };
    // A constant `if` with one live arm around an owning arm is that arm.
    if let Node::When {
        cond: Expr::Bool(on, _),
        then,
        otherwise,
        ..
    } = node
    {
        let (live, dead) = if *on {
            (then, otherwise)
        } else {
            (otherwise, then)
        };
        if dead.is_empty() {
            return arm(live);
        }
    }
    let (first, second) = match node {
        Node::When {
            then, otherwise, ..
        } => (then, otherwise),
        Node::Match { some, none, .. } => (&some.1, none),
        _ => return Err(Unfolded::Shape),
    };
    let (yes, mut attrs, at) = arm(first)?;
    let (no, mut others, _) = arm(second)?;
    let test_ids = [&mut attrs, &mut others].map(|attrs| {
        let at = attrs.iter().position(|a| a.name == "testId")?;
        Some((at, attrs.remove(at)))
    });
    if let Some((attr, how)) = difference(&attrs, &others) {
        return Err(Unfolded::Differs(attr.clone(), how));
    }
    if let Some((at, id)) = test_id(node, test_ids) {
        attrs.insert(at, id);
    }
    Ok((choose(node, yes, no), attrs, at))
}

/// What `node` chooses between, as one expression. A `match`'s is a `match` expression, its
/// arm's name bound in the `some` value as in the `some` arm.
fn choose(node: &Node, yes: Expr, no: Expr) -> Expr {
    let (yes, no) = (Box::new(yes), Box::new(no));
    match node {
        Node::Match {
            subject,
            some: (var, _),
            span,
            ..
        } => Expr::Match {
            subject: Box::new(subject.clone()),
            var: var.clone(),
            some: yes,
            none: no,
            span: *span,
        },
        Node::When { cond, span, .. } => Expr::Ternary(Box::new(cond.clone()), yes, no, *span),
        _ => unreachable!("only an `if` or a `match` is folded"),
    }
}

/// The one text's `testId`, and its place among the attributes. It draws nothing, so each arm
/// keeps its own. An empty one names no node, as on an arm without one.
fn test_id(node: &Node, ids: [Option<(usize, Attr)>; 2]) -> Option<(usize, Attr)> {
    let (at, attr) = ids.iter().flatten().next()?.clone();
    let [yes, no] = ids.map(|id| match id {
        Some((_, id)) => id.value,
        None => Expr::Str(String::new(), attr.span),
    });
    let value = if same_literal(&yes, &no) {
        yes
    } else {
        choose(node, yes, no)
    };
    Some((at, Attr { value, ..attr }))
}

/// The first attribute that keeps `a` and `b` from being the same names with the same literal
/// values, so that one text cannot carry both. A later style can override an earlier one, so
/// their order counts.
fn difference<'a>(a: &'a [Attr], b: &'a [Attr]) -> Option<(&'a Attr, How)> {
    let lacks = |attrs: &[Attr], x: &Attr| attrs.iter().all(|y| x.name != y.name);
    let alone = (a.iter().find(|x| lacks(b, x))).or_else(|| b.iter().find(|y| lacks(a, y)));
    if let Some(attr) = alone {
        return Some((attr, How::Alone));
    }
    if a.len() != b.len() {
        let longer = if a.len() > b.len() { a } else { b };
        return longer.last().map(|attr| (attr, How::Order));
    }
    a.iter().zip(b).find_map(|(x, y)| {
        if x.name != y.name {
            return Some((y, How::Order));
        }
        if let Some(attr) = [x, y].into_iter().find(|a| literal(&a.value).is_none()) {
            return Some((attr, How::Computed));
        }
        (!same_literal(&x.value, &y.value)).then_some((y, How::Value))
    })
}

fn literal(e: &Expr) -> Option<String> {
    match e {
        Expr::Str(s, _) => Some(format!("s{s}")),
        Expr::Number(n, _) => Some(format!("n{n}")),
        Expr::Bool(v, _) => Some(format!("b{v}")),
        _ => None,
    }
}

fn same_literal(a: &Expr, b: &Expr) -> bool {
    literal(a).is_some_and(|a| literal(b) == Some(a))
}
