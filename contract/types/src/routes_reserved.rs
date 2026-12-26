//! Which URLs a named route can construct under LLP 1212.002 D3.
use super::*;
use contract_syntax::{RouteDecl, RoutePathParamDecl, RouteRedirectDecl};
use exact_route::loc::{parts, plain_pattern};

pub(super) struct Pattern<'a> {
    path: &'a str,
    types: &'a [RoutePathParamDecl],
    pages: Option<&'a [String]>,
}

impl<'a> Pattern<'a> {
    pub(super) fn route(row: &'a RouteDecl, pages: Option<&'a [String]>) -> Self {
        Self {
            path: &row.pattern,
            types: &row.path_params,
            pages,
        }
    }

    pub(super) fn redirect(row: &'a RouteRedirectDecl) -> Self {
        Self {
            path: &row.from_pattern,
            types: &row.typed_params,
            pages: None,
        }
    }

    fn admits(&self, segment: &str, value: &str, file: &File) -> bool {
        let Some(name) = segment.strip_prefix(':') else {
            return segment == value;
        };
        self.pages
            .is_none_or(|pages| pages.iter().any(|p| p == value))
            && self
                .types
                .iter()
                .find(|p| p.name == name)
                .is_none_or(|p| validate_typed_param(value, &p.kind, file).is_ok())
    }

    pub(super) fn parts(&self) -> impl Iterator<Item = &str> {
        self.path.split('/').filter(|s| !s.is_empty())
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.parts().count() == other.parts().count()
            && self
                .parts()
                .zip(other.parts())
                .all(|(a, b)| a.starts_with(':') || b.starts_with(':') || a == b)
    }

    fn shared_url(&self, other: &Self, file: &File) -> Option<String> {
        use exact_route::loc::url::web_path_key;
        let a = Pattern {
            path: &web_path_key(self.path, true)?,
            ..*self
        };
        let b = Pattern {
            path: &web_path_key(other.path, true)?,
            ..*other
        };
        a.overlaps(&b).then(|| a.example(&b, file))?
    }

    // Redirects must be structurally disjoint even when their types exclude
    // all common values. Cite a URL only if both domains admit it.
    pub(super) fn redirect_overlap(&self, other: &Self, file: &File) -> Option<String> {
        self.overlaps(other).then(|| {
            self.example(other, file).map_or_else(
                || "have overlapping patterns".into(),
                |url| format!("both match {url}"),
            )
        })
    }

    fn example(&self, other: &Self, file: &File) -> Option<String> {
        let mut path = String::new();
        for (a, b) in self.parts().zip(other.parts()) {
            let literals = [a, b];
            let enums = file
                .enums
                .iter()
                .flat_map(|e| e.variants.iter().map(|v| v.name.as_str()));
            let pages = [self.pages, other.pages]
                .into_iter()
                .flatten()
                .flatten()
                .map(String::as_str);
            let literal = literals.into_iter().filter(|s| !s.starts_with(':'));
            let value = literal
                .chain(["x", "0", "true", "false"])
                .chain(enums)
                .chain(pages)
                .find(|v| self.admits(a, v, file) && other.admits(b, v, file))?;
            path.push('/');
            if literals.contains(&value) {
                path.push_str(value);
            } else {
                path.push_str(&exact_route::encode_uri_component(value));
            }
        }
        Some(exact_route::canonical(&path))
    }
}

/// Diagnose the first offending pair without changing the row name in the
/// lookup error, which locates the later declaration in the source file.
pub fn conflict(file: &File, table: &exact_route::Table, later: &str) -> Option<String> {
    use contract_syntax::RouteParamKindAst;
    use exact_route::loc::{check_path_patterns, PathPattern};
    let ordered = |pair: &[PathPattern<'_>]| check_path_patterns(pair).is_ok();
    let typed = |r: &RouteDecl| (r.path_params.iter()).any(|p| p.kind != RouteParamKindAst::Text);
    let typed = file.routes.as_ref()?.rows.iter().any(typed);
    let rows = &file.routes.as_ref()?.rows;
    let nonplain = rows
        .iter()
        .find(|r| !r.notfound && !plain_pattern(&r.pattern));
    let pages = |i: usize| {
        table
            .routes
            .get(i)
            .and_then(|r| r.allowed_values.as_deref())
    };
    for (i, row) in rows.iter().enumerate() {
        if row.notfound || row.name != later {
            continue;
        }
        for (j, first) in rows[..i].iter().enumerate().filter(|(_, r)| !r.notfound) {
            let a = Pattern::route(first, pages(j));
            let b = Pattern::route(row, pages(i));
            let Some(url) = a.shared_url(&b, file) else {
                continue;
            };
            let pair = [first, row].map(|r| PathPattern {
                name: &r.name,
                pattern: &r.pattern,
                params: &[],
            });
            let captures = first.pattern.contains("/:") && row.pattern.contains("/:");
            let needs_plain = nonplain.filter(|_| captures);
            let typed = captures && typed;
            let open = pages(i).is_none() && pages(j).is_none();
            if open && needs_plain.is_none() && !typed && ordered(&pair) {
                continue;
            }
            let fix = if let Some(offender) = needs_plain {
                format!("Overlapping capture routes need plain literal segments throughout the table. Use only ASCII letters, digits, -, ., _ or ~ in {} or choose disjoint patterns.", offender.name)
            } else if open && typed && ordered(&pair) {
                "Two routes with parameters can share a URL only in a table without typed path parameters. Choose disjoint patterns.".into()
            } else if open && ordered(&[pair[1], pair[0]]) {
                format!("Declare {} first. Of two routes that match one URL, the first in the table opens it.", row.name)
            } else {
                "Choose disjoint patterns.".into()
            };
            let origin = |r: &RouteDecl| {
                r.mount.map_or_else(
                    || r.name.clone(),
                    |at| format!("{} (declared at {} and mounted at {at})", r.name, r.span),
                )
            };
            return Some(format!(
                "{} and {} both match {url}. {fix}",
                origin(first),
                origin(row)
            ));
        }
    }
    None
}

/// Positional arguments that must all equal their decoded literals to take a path.
pub type Reservation = Vec<(usize, String)>;

enum Constant {
    Number(f64),
    Text(String),
}

impl Constant {
    fn text(self) -> String {
        match self {
            Self::Number(n) => exact_num::js(n),
            Self::Text(s) => s,
        }
    }
}

fn constant(value: &Expr) -> Option<Constant> {
    use Constant::*;
    match value {
        Expr::Number(n, _) => Some(Number(*n)),
        Expr::Str(s, _) => Some(Text(s.clone())),
        Expr::Bool(b, _) => Some(Text(b.to_string())),
        Expr::Unary(UnOp::Neg, n, _) => match constant(n)? {
            Number(n) => Some(Number(-n)),
            _ => None,
        },
        Expr::Binary(BinOp::Add, a, b, _) => match (constant(a)?, constant(b)?) {
            (Number(a), Number(b)) => Some(Number(a + b)),
            (Text(a), Text(b)) => Some(Text(a + &b)),
            _ => None,
        },
        Expr::Template(parts, _) => parts
            .iter()
            .map(|p| match p {
                TemplatePart::Text(t) => Some(t.clone()),
                TemplatePart::Expr(e) => Some(constant(e)?.text()),
            })
            .collect::<Option<_>>()
            .map(Text),
        Expr::Ternary(test, yes, no, _) => {
            let choose = contract_syntax::class::eval_const_bool(test)?;
            constant(if choose { yes } else { no })
        }
        Expr::Typed(e, ..) => constant(e),
        _ => None,
    }
}

/// Earlier rows that could own this path given the arguments known at build time.
pub fn reservations(
    table: &exact_route::Table,
    args: &[Expr],
    span: Span,
) -> Result<Vec<Reservation>, TypeError> {
    let [Expr::Str(name, _), values @ ..] = args else {
        return Ok(Vec::new());
    };
    let named = |r: &exact_route::Route| !r.notfound && &r.name == name;
    let Some(index) = table.routes.iter().position(named) else {
        return Ok(Vec::new());
    };
    let pattern = &table.routes[index].pattern;
    let literal = |part| exact_route::loc::decode_url(part, false);
    let mut result = Vec::new();
    'row: for earlier in &table.routes[..index] {
        if earlier.notfound || parts(&earlier.pattern).count() != parts(pattern).count() {
            continue;
        }
        let mut tests = Vec::new();
        let mut path = String::new();
        let mut input = values.iter().enumerate();
        for (part, other) in parts(pattern).zip(parts(&earlier.pattern)) {
            path.push('/');
            let capture = other.starts_with(':');
            if part.starts_with(':') {
                let Some((i, value)) = input.next() else {
                    continue 'row;
                };
                if let Some(value) = constant(value).map(Constant::text) {
                    if !capture && literal(other) != value {
                        continue 'row;
                    }
                    path.push_str(&exact_route::encode_uri_component(&value));
                } else if capture {
                    path.push('x');
                } else {
                    path.push_str(other);
                    tests.push((i, literal(other)));
                }
            } else if capture || literal(part) == literal(other) {
                path.push_str(part);
            } else {
                continue 'row;
            }
        }
        if tests.is_empty() {
            return err(
                "route-unknown",
                format!("path(\"{name}\", ...) opens another destination. {path} is reserved for {}. Choose a different path value.", earlier.name),
                span,
            );
        }
        result.push(tests);
    }
    Ok(result)
}

/// The first two open rows that match one URL, with that URL and where the later one is.
/// With `captures`, only two rows with parameters count.
pub fn shared_urls(file: &File, captures: bool) -> Option<(Span, String)> {
    let open = |r: &&RouteDecl| {
        !r.notfound
            && file.route_static_pages(&r.name).is_none()
            && (!captures || r.pattern.contains("/:"))
    };
    let rows: Vec<_> = file.routes.as_ref()?.rows.iter().filter(open).collect();
    // Types can only separate patterns that share a URL without them.
    let untyped: Vec<_> = (rows.iter())
        .map(|r| exact_route::loc::PathPattern {
            name: &r.name,
            pattern: &r.pattern,
            params: &[],
        })
        .collect();
    if exact_route::loc::check_path_patterns(&untyped) == Ok(false) {
        return None;
    }
    rows.iter().enumerate().find_map(|(i, row)| {
        let pattern = Pattern::route(row, None);
        rows[..i].iter().find_map(|first| {
            let url = Pattern::route(first, None).shared_url(&pattern, file)?;
            let pair = format!("{} and {} both match {url}", first.name, row.name);
            Some((row.span, pair))
        })
    })
}

/// A named path becomes a string during lowering. Reject a call that could
/// produce a different destination before that name is lost.
pub fn check_reserved_paths(file: &File, root: &Component) -> Result<(), TypeError> {
    let Some(routes) = &file.routes else {
        return Ok(());
    };
    if file.fns.iter().any(|f| f.name == "path") {
        return Ok(());
    }
    let table = table(routes);
    // Only the expanded outlet knows each relative call's name and captures.
    let bound = (!routes.fragments.is_empty())
        .then(|| component_expressions(std::iter::once(root)))
        .into_iter()
        .flatten()
        .filter(|e| matches!(e, Expr::Call(name, _, _) if name == "path"));
    for call in calls(file, "path").into_iter().chain(bound) {
        if let Expr::Call(_, args, span) = call {
            reservations(&table, args, *span)?;
        }
    }
    Ok(())
}
