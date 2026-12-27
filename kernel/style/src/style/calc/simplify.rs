//! CSS Values 4 §10.10.1, "simplify a calculation tree", with the
//! information a specified value has: absolute lengths are px already, and
//! percentages, viewport units and `env()` wait for layout. Sums and products
//! hold their children in §10.13's order ([`sort`]), so equal values are
//! equal trees.

use super::{pick, EnvTerm, Node, Unit};

/// The tree `root` simplified, every NaN the one NaN: CSS writes a NaN as
/// `NaN`, whatever its sign or payload (§10.13), so the tree holds no other.
pub(super) fn simplify(root: Node) -> Node {
    let mut node = fold(root);
    canonical_in_place(&mut node);
    node
}

fn canonical_in_place(n: &mut Node) {
    match n {
        Node::Value(v, _) => {
            if v.is_nan() {
                *v = f64::NAN;
            }
        }
        Node::Env(..) => {}
        Node::Sum(c) | Node::Product(c) | Node::Min(c) | Node::Max(c) => {
            for child in c {
                canonical_in_place(child);
            }
        }
        Node::Negate(c) | Node::Invert(c) => canonical_in_place(c),
        Node::Clamp(c) => {
            for arg in c.iter_mut().flatten() {
                canonical_in_place(arg);
            }
        }
    }
}

fn fold_children(children: &mut [Node]) {
    for child in children {
        let taken = std::mem::replace(child, Node::Value(0.0, Unit::Number));
        *child = fold(taken);
    }
}

fn fold(root: Node) -> Node {
    match root {
        Node::Value(..) | Node::Env(..) => root,
        Node::Min(mut c) => {
            fold_children(&mut c);
            min_max(c, false)
        }
        Node::Max(mut c) => {
            fold_children(&mut c);
            min_max(c, true)
        }
        Node::Clamp(mut c) => {
            for arg in c.iter_mut().flatten() {
                let taken = std::mem::replace(arg, Node::Value(0.0, Unit::Number));
                *arg = fold(taken);
            }
            clamp(c)
        }
        Node::Negate(c) => negate(fold(*c)),
        Node::Invert(c) => match fold(*c) {
            // The reciprocal of a number; dividing by zero is an infinity
            Node::Value(v, Unit::Number) => Node::Value(1.0 / v, Unit::Number),
            Node::Invert(c) => *c,
            c => Node::Invert(Box::new(c)),
        },
        Node::Sum(mut c) => {
            fold_children(&mut c);
            sum(c)
        }
        Node::Product(mut c) => {
            fold_children(&mut c);
            product(c)
        }
    }
}

/// A numeric value that compares with another of its unit: a percentage
/// does not, since its basis might be negative.
fn comparable(n: &Node) -> Option<(f64, Unit)> {
    match n {
        Node::Value(v, unit) if *unit != Unit::Percent => Some((*v, *unit)),
        _ => None,
    }
}

/// A Min or Max node: its children of one comparable unit combined into the
/// first of them; one child left is the node.
fn min_max(mut children: Vec<Node>, max: bool) -> Node {
    let mut write = 0usize;
    for read in 0..children.len() {
        if let Some((v, unit)) = comparable(&children[read]) {
            if let Some(Node::Value(w, _)) = children[..write]
                .iter_mut()
                .find(|o| comparable(o).is_some_and(|(_, u)| u == unit))
            {
                *w = pick(*w, v, max);
                continue;
            }
        }
        if write != read {
            children.swap(write, read);
        }
        write += 1;
    }
    children.truncate(write);
    if children.len() == 1 {
        return children.pop().expect("one child");
    }
    if max {
        Node::Max(children)
    } else {
        Node::Min(children)
    }
}

/// A Clamp node: its result where its children are values of one
/// comparable unit (`none` taking no part), else the node.
fn clamp(c: Box<[Option<Node>; 3]>) -> Node {
    let [lo, mid, hi] = &*c;
    if let Some((mut x, unit)) = mid.as_ref().and_then(comparable) {
        if [lo, hi]
            .into_iter()
            .flatten()
            .any(|n| !matches!(n, Node::Value(_, u) if *u == unit))
        {
            return Node::Clamp(c);
        }
        if let Some((h, _)) = hi.as_ref().and_then(comparable) {
            x = pick(x, h, false);
        }
        if let Some((l, _)) = lo.as_ref().and_then(comparable) {
            x = pick(l, x, true);
        }
        return Node::Value(x, unit);
    }
    Node::Clamp(c)
}

/// A Negate node: a value negated, a negation cancelled, a sum's children
/// each negated; else the node.
pub(super) fn negate(child: Node) -> Node {
    match child {
        Node::Value(v, unit) => Node::Value(-v, unit),
        Node::Negate(c) => *c,
        Node::Sum(mut c) => {
            for item in &mut c {
                let taken = std::mem::replace(item, Node::Value(0.0, Unit::Number));
                *item = negate(taken);
            }
            sum(c)
        }
        c => Node::Negate(Box::new(c)),
    }
}

/// The unit of a calculation of a template's input and constants alone, a number or px. With the
/// input written out it folds to one value, so it takes that value's place in a sum.
fn settled(node: &Node) -> Option<Unit> {
    let foreign = |n: &Node| match n {
        Node::Value(_, unit) | Node::Env(EnvTerm::Input(unit)) => {
            !matches!(unit, Unit::Number | Unit::Px)
        }
        Node::Env(_) => true,
        _ => false,
    };
    if node.inputs() == 0 || node.any(&foreign) {
        return None;
    }
    let px = |n: &Node| {
        matches!(
            n,
            Node::Value(_, Unit::Px) | Node::Env(EnvTerm::Input(Unit::Px))
        )
    };
    Some(if node.any(&px) {
        Unit::Px
    } else {
        Unit::Number
    })
}

/// Gather the values that a sum adds to a settled child into one child, in the order written: the
/// sum of large terms depends on it.
fn settle(children: &mut Vec<Node>) {
    let Some((live, unit)) = children
        .iter()
        .enumerate()
        .find_map(|(i, n)| Some((i, settled(n)?)))
    else {
        return;
    };
    let first = children[..live]
        .iter()
        .position(|n| matches!(n, Node::Value(_, u) if *u == unit))
        .unwrap_or(live);
    let (mut group, rest): (Vec<_>, Vec<_>) = std::mem::take(children)
        .into_iter()
        .partition(|n| matches!(n, Node::Value(_, u) if *u == unit) || settled(n) == Some(unit));
    let node = if group.len() == 1 {
        group.pop().expect("one child")
    } else {
        Node::Sum(group)
    };
    *children = rest;
    children.insert(first, node);
}

/// The live terms that a sum adds, in order: their units, and whether each is subtracted.
fn live_terms(node: &Node, terms: &mut Vec<(Unit, bool)>) {
    let input = |n: &Node| match n {
        Node::Env(EnvTerm::Input(unit)) => Some(*unit),
        _ => None,
    };
    match node {
        Node::Sum(c) => c.iter().for_each(|c| live_terms(c, terms)),
        Node::Negate(c) => terms.extend(input(c).map(|unit| (unit, true))),
        n => terms.extend(input(n).map(|unit| (unit, false))),
    }
}

/// Let the first of two live terms of one sum stand for both. Returns whether it is their
/// difference, or `None` if no sum adds the two in one unit.
pub(super) fn join_inputs(node: &mut Node) -> Option<bool> {
    let mut terms = Vec::new();
    live_terms(node, &mut terms);
    if let [(first, a), (second, b)] = terms[..] {
        if first != second {
            return None;
        }
        drop_last_input(node);
        return Some(a != b);
    }
    match node {
        Node::Value(..) | Node::Env(..) => None,
        Node::Sum(c) | Node::Product(c) | Node::Min(c) | Node::Max(c) => {
            c.iter_mut().find_map(join_inputs)
        }
        Node::Negate(c) | Node::Invert(c) => join_inputs(c),
        Node::Clamp(c) => c.iter_mut().flatten().find_map(join_inputs),
    }
}

fn drop_last_input(node: &mut Node) {
    let Node::Sum(children) = node else { return };
    let mut terms = Vec::new();
    let last = children.iter().rposition(|c| {
        live_terms(c, &mut terms);
        !terms.is_empty()
    });
    let Some(last) = last else { return };
    if matches!(children[last], Node::Sum(_)) {
        drop_last_input(&mut children[last]);
    } else {
        children.remove(last);
    }
    if children.len() == 1 {
        *node = children.pop().expect("one child");
    }
}

/// A Sum node: its sums' children taken in, its values of one unit added
/// into one (a zero kept: it is never simply removed), one child left the
/// child.
fn sum(mut children: Vec<Node>) -> Node {
    if children.iter().any(|c| matches!(c, Node::Sum(_))) {
        let mut flat = Vec::with_capacity(children.len());
        for child in children {
            let whole = settled(&child).is_some();
            match child {
                Node::Sum(c) if !whole => flat.extend(c),
                c => flat.push(c),
            }
        }
        children = flat;
    }
    settle(&mut children);
    let mut write = 0;
    for read in 0..children.len() {
        if let Node::Value(v, unit) = children[read] {
            if let Some(Node::Value(w, _)) = children[..write]
                .iter_mut()
                .find(|o| matches!(o, Node::Value(_, u) if *u == unit))
            {
                *w += v;
                continue;
            }
        }
        if write != read {
            children.swap(write, read);
        }
        write += 1;
    }
    children.truncate(write);
    if children.len() == 1 {
        return children.pop().expect("one child");
    }
    Node::Sum(sort(children))
}

/// A Product node: its products' children taken in and its numbers
/// multiplied into one; a number times a sum of values spread over it;
/// values alone multiplied out; one child left the child.
fn product(children: Vec<Node>) -> Node {
    let mut rest = if children.iter().any(|c| matches!(c, Node::Product(_))) {
        let mut flat = Vec::with_capacity(children.len());
        for child in children {
            match child {
                Node::Product(c) => flat.extend(c),
                c => flat.push(c),
            }
        }
        flat
    } else {
        children
    };
    let mut number: Option<f64> = None;
    rest.retain(|child| {
        if let Node::Value(v, Unit::Number) = child {
            number = Some(number.unwrap_or(1.0) * v);
            false
        } else {
            true
        }
    });
    match (number, &rest[..]) {
        (Some(k), []) => return Node::Value(k, Unit::Number),
        // A number times a sum whose children are all values
        (Some(k), [Node::Sum(c)]) if c.iter().all(|n| matches!(n, Node::Value(..))) => {
            let Some(Node::Sum(mut c)) = rest.pop() else {
                unreachable!("matched a sum");
            };
            for item in &mut c {
                if let Node::Value(v, _) = item {
                    *v *= k;
                }
            }
            return sum(c);
        }
        // Values alone: the type check leaves one unit at most among them
        (k, [Node::Value(v, unit)]) => return Node::Value(k.unwrap_or(1.0) * v, *unit),
        (None, [_]) => return rest.pop().expect("one child"),
        _ => {}
    }
    if let Some(k) = number {
        rest.push(Node::Value(k, Unit::Number));
    }
    Node::Product(sort(rest))
}

#[inline]
fn cmp_ascii_ci(a: &str, b: &str) -> std::cmp::Ordering {
    if a == b {
        return std::cmp::Ordering::Equal;
    }
    a.bytes()
        .map(|x| x.to_ascii_lowercase())
        .cmp(b.bytes().map(|x| x.to_ascii_lowercase()))
}

/// §10.13's order: the number, the percentage, the dimensions by unit
/// (ASCII, case-insensitively), then every other child as it was.
pub(super) fn sort(mut children: Vec<Node>) -> Vec<Node> {
    let value = |n: &Node| match n {
        Node::Value(_, u) => Some(*u),
        n => settled(n),
    };
    let rank = |n: &Node| match value(n) {
        Some(Unit::Number) => 0,
        Some(Unit::Percent) => 1,
        Some(_) => 2,
        None => 3,
    };
    let unit = |n: &Node| value(n).map_or("", |u| u.name());
    // A stable sort keeps the others in their order
    children.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| cmp_ascii_ci(unit(a), unit(b)))
    });
    children
}
