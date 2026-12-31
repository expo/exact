//! The shapes of a Convex app follow its backend. When a check fails, this compares each shape
//! that names an answer or an argument of `app.ts` with the function's own TypeScript type, and
//! writes the shape that is missing or old. The types come from `convex/_generated`, offline.

use super::*;
use contract_syntax::ast::{Param, UseName};
use contract_syntax::lex_raw::{scan_raw, RawKind, RawToken};
use contract_syntax::{Expr, File, IdCarrier, ShapeDecl, Stmt, TypeExpr};
use exact_js_ts_build::signatures::{convex_signatures, Field, Signature, Type};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Add to a refused check of the app at `entry` what its shapes should say.
pub(super) fn explain(request: &Request, entry: &Path, out: &mut Outcome) {
    let error = |d: &Diagnostic| d.severity == exact_diag::Severity::Error;
    let Some(root) = entry.parent().filter(|root| root.join("app.ts").is_file()) else {
        return;
    };
    if entry.file_name().is_none_or(|name| name != "app.contract")
        || !out.findings.iter().any(error)
    {
        return;
    }
    // The package needs a session actor.
    if contract::Manifest::read(root).map_or(true, |app| app.data_actor().is_empty()) {
        return;
    }
    let mut shapes = Shapes::read(request, entry);
    shapes.unknown = out.findings.iter().filter_map(unknown).collect();
    let calls = shapes.calls();
    let names = calls.iter().map(|call| call.source.clone()).collect();
    // The check itself reports missing tools and a folder that cannot be read.
    let Ok(Some(signatures)) = convex_signatures(root, &names) else {
        return;
    };
    for call in &calls {
        if let Some(signature) = signatures.get(&call.source) {
            shapes.compare(call, signature);
        }
    }
    shapes.report(request, entry, &signatures, out);
}

/// One place where Contract gives a type to what a function answers or takes.
struct Call {
    file: usize,
    source: String,
    /// The parameter, or none for the answer.
    param: Option<usize>,
    ty: TypeExpr,
}

struct Source {
    path: PathBuf,
    shown: String,
    text: String,
    file: File,
    /// Whether the app owns the file, so that a fix may edit it.
    own: bool,
    /// The declarations to add, and the edits of those that are there.
    added: Vec<String>,
    edits: Vec<Replacement>,
}

#[derive(Default)]
struct Shapes {
    files: Vec<Source>,
    /// The names that the contract compiler does not know. Others can be built in.
    unknown: BTreeSet<String>,
    /// The shapes already compared, by the file that declares them.
    seen: BTreeSet<(usize, String)>,
    problems: Vec<Problem>,
}

struct Problem {
    source: String,
    /// The file and local name of a missing shape.
    missing: Option<(usize, String)>,
    message: String,
    range: Option<Range>,
    fixed: bool,
}

/// Where a comparison is: the function, whether the value goes into it, the file and the path
/// of the value as a person would write it.
#[derive(Clone)]
struct At {
    source: String,
    argument: bool,
    file: usize,
    path: String,
    /// The name for a shape that has none yet.
    name: String,
}

impl At {
    fn inside(&self, field: &str, name: &str) -> At {
        At {
            path: format!("{}.{field}", self.path),
            name: format!("{name}{}", pascal(field)),
            ..self.clone()
        }
    }
}

fn pascal(field: &str) -> String {
    let words = field.split('_').filter(|word| !word.is_empty());
    words
        .map(|word| {
            let mut letters = word.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect::<String>()
        })
        .collect()
}

impl Shapes {
    fn read(request: &Request, entry: &Path) -> Shapes {
        let graph = contract::source_graph(entry);
        let files = graph.sources.into_iter().filter_map(|source| {
            let text = std::fs::read_to_string(&source.path).ok()?;
            Some(Source {
                shown: rel_display(&request.cwd, &source.path.to_string_lossy()),
                // A style can inherit from a base that only the merged program knows.
                file: contract_syntax::parse_source(&text, 0)
                    .or_else(|_| contract_syntax::parse_source_partial_raw(&text, 0))
                    .ok()?,
                own: source.origin == contract::Origin::App,
                path: source.path,
                text,
                added: Vec::new(),
                edits: Vec::new(),
            })
        });
        Shapes {
            files: files.collect(),
            ..Shapes::default()
        }
    }

    /// Answers come first: a shape that is also an argument follows what the backend answers.
    fn calls(&self) -> Vec<Call> {
        let (mut calls, mut arguments) = (Vec::new(), Vec::new());
        for (file, source) in self.files.iter().enumerate() {
            for component in &source.file.components {
                let mut take = |name: &str, args: &[Expr], known: &[&[Param]]| {
                    for (i, arg) in args.iter().enumerate() {
                        if let Some(ty) = argument(arg, known) {
                            arguments.push(Call {
                                file,
                                source: name.to_owned(),
                                param: Some(i),
                                ty,
                            });
                        }
                    }
                };
                for resource in &component.resources {
                    take(&resource.source, &resource.args, &[&component.props]);
                    calls.push(Call {
                        file,
                        source: resource.source.clone(),
                        param: None,
                        ty: resource.shape.clone(),
                    });
                }
                for action in &component.actions {
                    let mut blocks = vec![&action.body[..]];
                    while let Some(block) = blocks.pop() {
                        for statement in block {
                            blocks.extend(statement.blocks());
                            let Stmt::Send {
                                target,
                                source,
                                args,
                                ..
                            } = statement
                            else {
                                continue;
                            };
                            take(source, args, &[&action.params, &component.props]);
                            let replies = component.mutations.iter().filter(|m| m.name == *target);
                            calls.extend(replies.map(|mutation| Call {
                                file,
                                source: source.clone(),
                                param: None,
                                ty: mutation.shape.clone(),
                            }));
                        }
                    }
                }
            }
        }
        calls.extend(arguments);
        calls
    }

    fn compare(&mut self, call: &Call, signature: &Signature) {
        let ty = match call.param {
            None => Some(&signature.answer),
            Some(i) => signature.params.get(i),
        };
        let at = At {
            source: call.source.clone(),
            argument: call.param.is_some(),
            file: call.file,
            path: call.source.clone(),
            name: String::new(),
        };
        let Some(Ok(Some(new))) = ty.map(|ty| self.fit(&call.ty, ty, &at)) else {
            return;
        };
        let source = &self.files[call.file];
        let range =
            contract::edits::diagnostic_ranges(source.shown.clone(), &source.text)(call.ty.span());
        self.problems.push(Problem {
            source: call.source.clone(),
            missing: None,
            message: format!(
                "`{}` {} `{new}`, not the type here.",
                call.source,
                verb(&at)
            ),
            range,
            fixed: false,
        });
    }

    /// The type to write in place of `written` for a value of type `ty`, or none if it fits.
    /// It fails if Contract has no such type, which is then one of the problems.
    fn fit(&mut self, written: &TypeExpr, ty: &Type, at: &At) -> Result<Option<String>, ()> {
        let wrap = |inner: Option<String>, suffix: &str| inner.map(|inner| inner + suffix);
        Ok(match (written, ty) {
            (_, Type::Any) | (TypeExpr::Infer(_), _) => None,
            (TypeExpr::Option(written, _), Type::Option(ty)) => {
                wrap(self.fit(written, ty, at)?, "?")
            }
            (TypeExpr::Option(written, _), ty) if !at.argument => {
                wrap(self.fit(written, ty, at)?, "?")
            }
            (written, Type::Option(ty)) => {
                let new = self.fit(written, ty, at)?;
                match at.argument {
                    true => new,
                    false => Some(new.unwrap_or_else(|| written.to_string()) + "?"),
                }
            }
            (TypeExpr::List(written, _) | TypeExpr::BoundedList(written, ..), Type::List(ty)) => {
                self.fit(written, ty, at)?.map(list)
            }
            (TypeExpr::Id(_, IdCarrier::String, _), Type::String)
            | (TypeExpr::Id(_, IdCarrier::Number, _), Type::Number) => None,
            (TypeExpr::Enum(written, _), Type::Enum(words)) => {
                let (from, to) = if at.argument {
                    (written, words)
                } else {
                    (words, written)
                };
                match from.iter().all(|word| to.contains(word)) {
                    true => None,
                    false => Some(self.write(ty, at)?),
                }
            }
            (TypeExpr::Named(name, _), Type::Record(fields)) if !primitive(name) => {
                self.shape(name, fields, at)?;
                None
            }
            // A union of records can fit a declared shape. The type checker decides that.
            (TypeExpr::Named(name, _), Type::Other(_))
                if !primitive(name) && !self.unknown.contains(name) =>
            {
                None
            }
            (TypeExpr::Named(name, _), ty) => match (name.as_str(), ty) {
                ("number", Type::Number) | ("string", Type::String) | ("bool", Type::Bool) => None,
                ("string", Type::Enum(_)) if !at.argument => None,
                // A named enum of the app is no shape.
                (name, Type::String | Type::Enum(_)) if !primitive(name) => None,
                _ => Some(self.write(ty, at)?),
            },
            _ => Some(self.write(ty, at)?),
        })
    }

    /// `ty` in Contract's spelling. A record gets a shape named after its place.
    fn write(&mut self, ty: &Type, at: &At) -> Result<String, ()> {
        Ok(match ty {
            Type::Number => "number".into(),
            Type::String => "string".into(),
            Type::Bool => "bool".into(),
            Type::Enum(words) => {
                let words: Vec<_> = words.iter().map(|word| json!(word).to_string()).collect();
                format!("enum<{}>", words.join(", "))
            }
            Type::Option(ty) => self.write(ty, at)? + "?",
            Type::List(ty) => list(self.write(ty, at)?),
            Type::Record(fields) => {
                if at.name.is_empty() {
                    return Err(());
                }
                let name = self.name(fields, at);
                match self.find(at.file, &name) {
                    Some((_, Some(_))) => self.shape(&name, fields, at)?,
                    _ => drop(self.new_shape(&name, fields, at)?),
                }
                name
            }
            Type::Any => return self.refuse("any", at),
            Type::Other(text) => return self.refuse(text, at),
        })
    }

    fn refuse<T>(&mut self, ty: &str, at: &At) -> Result<T, ()> {
        let ty = ty.split_whitespace().collect::<Vec<_>>().join(" ");
        self.problems.push(Problem {
            source: at.source.clone(),
            missing: None,
            message: format!(
                "A Contract shape cannot hold `{}`, which is `{ty}`. In app.ts, convert it to a type that Contract has.",
                at.path
            ),
            range: None,
            fixed: false,
        });
        Err(())
    }

    /// The file and the index of the shape that `file` calls `name`. The index is none if the
    /// file has no such name, and the whole is none if the name is no shape of the app.
    fn find(&self, file: usize, name: &str) -> Option<(usize, Option<usize>)> {
        let source = &self.files[file];
        let position = |file: &File, name: &str| file.shapes.iter().position(|s| s.name == name);
        if let Some(at) = position(&source.file, name) {
            return Some((file, Some(at)));
        }
        if source.file.enums.iter().any(|e| e.name == name) {
            return None;
        }
        for used in &source.file.uses {
            let brought = |n: &&UseName| n.alias.as_deref().unwrap_or(&n.name) == name;
            if let Some(brought) = used.names.iter().find(brought) {
                let path = source.path.parent()?.join(&used.path).canonicalize().ok()?;
                let file = self.files.iter().position(|source| source.path == path)?;
                return Some((file, Some(position(&self.files[file].file, &brought.name)?)));
            }
        }
        Some((file, None))
    }

    /// Compare the shape that the file calls `name`, or write it.
    fn shape(&mut self, name: &str, fields: &[Field], at: &At) -> Result<(), ()> {
        let Some((file, found)) = self.find(at.file, name) else {
            return Ok(());
        };
        if !self.files[file].own || !self.seen.insert((file, name.to_owned())) {
            return Ok(());
        }
        let at = &At { file, ..at.clone() };
        let Some(found) = found else {
            if !self.unknown.contains(name) {
                return Ok(());
            }
            let rows = self.new_shape(name, fields, at)?;
            self.problems.push(Problem {
                source: at.source.clone(),
                missing: Some((file, name.to_owned())),
                message: format!(
                    "Declare `{name}`, which `{}` {}, with {}.",
                    at.source,
                    verb(at),
                    rows.join(", ")
                ),
                range: None,
                fixed: true,
            });
            return Ok(());
        };
        let added = self.files[file].added.len();
        let shape = self.files[file].file.shapes[found].clone();
        let compared = self.compare_shape(&shape, fields, at);
        // Nothing uses the new shapes if this one stays as it is.
        if compared != Ok(true) {
            self.files[file].added.truncate(added);
        }
        compared.map(drop)
    }

    /// Add a declaration and return its fields. Those of its own fields follow it.
    fn new_shape(&mut self, name: &str, fields: &[Field], at: &At) -> Result<Vec<String>, ()> {
        let place = self.files[at.file].added.len();
        self.files[at.file].added.push(format!("type {name} = "));
        let rows: Result<Vec<_>, ()> = fields
            .iter()
            .filter(|field| !(at.argument && field.optional))
            .map(|field| self.field(field, name, at))
            .collect();
        let added = &mut self.files[at.file].added;
        match &rows {
            Ok(rows) => {
                let line = format!("type {name} = {{ {} }}\n", rows.join(", "));
                added[place] = if line.len() <= 80 {
                    line
                } else {
                    format!("type {name} = {{\n  {},\n}}\n", rows.join(",\n  "))
                };
            }
            Err(()) => added.truncate(place),
        }
        rows
    }

    /// A name for a record at `at` that no other declaration has, or the name of the shape there
    /// if it has the same fields.
    fn name(&self, fields: &[Field], at: &At) -> String {
        let source = &self.files[at.file];
        let same = |shape: &ShapeDecl| {
            let known = |field: &Field| shape.fields.iter().any(|old| old.name == field.name);
            shape.fields.len() == fields.len() && fields.iter().all(known)
        };
        let free = |name: &String| {
            let mut used = source.file.uses.iter().flat_map(|used| &used.names);
            let written = format!("type {name} = ");
            !used.any(|used| used.alias.as_ref().unwrap_or(&used.name) == name)
                && !source.file.enums.iter().any(|known| known.name == *name)
                && !source
                    .file
                    .vnext()
                    .is_some_and(|v| v.enum_vocabs.contains_key(name))
                && !source
                    .file
                    .components
                    .iter()
                    .any(|known| known.name == *name)
                && !source.added.iter().any(|added| added.starts_with(&written))
                && source
                    .file
                    .shapes
                    .iter()
                    .all(|shape| shape.name != *name || same(shape))
        };
        let numbered = (2..).map(|n| format!("{}{n}", at.name));
        let mut names = std::iter::once(at.name.clone()).chain(numbered);
        names.find(free).expect("numbers do not end")
    }

    /// The row for a field that the shape `owner` does not have yet.
    fn field(&mut self, field: &Field, owner: &str, at: &At) -> Result<String, ()> {
        let at = at.inside(&field.name, owner);
        let sample = format!("type A = {{ {}: string }}\n", field.name);
        if contract_syntax::parse(&sample).is_err() {
            return self.refuse(
                &format!("a field that Contract cannot name, {:?}", field.name),
                &at,
            );
        }
        let ty = self.write(&field.ty, &at)?;
        Ok(row(field, &ty, left_out(field, &at)))
    }

    /// Compare a declared shape. Returns whether the fix can write what it lacks.
    fn compare_shape(&mut self, shape: &ShapeDecl, fields: &[Field], at: &At) -> Result<bool, ()> {
        let name = &shape.name;
        let written = Written::of(&self.files[at.file], shape);
        let default = |field: &str| {
            let defaults = &self.files[at.file].file.vnext()?.field_defaults;
            let default = defaults.get(&(name.clone(), field.to_owned()))?;
            Some(default.literal == contract_syntax::FieldLiteral::None)
        };
        let defaults: Vec<_> = shape
            .fields
            .iter()
            .map(|field| default(&field.name))
            .collect();
        let mut fresh = Vec::new();
        for field in fields {
            let known = shape.fields.iter().any(|old| old.name == field.name);
            if !known && !(at.argument && field.optional) {
                fresh.push((field, self.field(field, name, at)?));
            }
        }
        let (mut rows, mut changes, mut place) = (Vec::new(), Vec::new(), None);
        for (i, old) in shape.fields.iter().enumerate() {
            let row = written.as_ref().map_or("", |written| &written.rows[i]);
            let Some(field) = fields.iter().find(|field| field.name == old.name) else {
                // A new field of the same type is this one under another name.
                let ty = |row: &str| Some(row.split_once(':')?.1.trim().to_owned());
                let renamed = fresh
                    .iter()
                    .position(|(_, new)| ty(row).is_some() && ty(new) == ty(row));
                // The app fills a field with a default itself.
                if renamed.is_none() && defaults[i].is_some() {
                    rows.push(row.to_owned());
                    continue;
                }
                place.get_or_insert(old.span);
                changes.push(match renamed.map(|at| fresh.remove(at).1) {
                    Some(new) => {
                        rows.push(new.clone());
                        format!("`{}` is now `{new}`", old.name)
                    }
                    None => format!("`{}` is gone", old.name),
                });
                continue;
            };
            let new = self.fit(&old.ty, &field.ty, &at.inside(&field.name, name))?;
            let optional = left_out(field, at);
            let new = match new {
                Some(ty) => Some(self::row(field, &ty, optional || defaults[i] == Some(true))),
                None if optional && defaults[i].is_none() => Some(self.field(field, name, at)?),
                None => None,
            };
            if let Some(new) = &new {
                place.get_or_insert(old.span);
                changes.push(format!("`{}` is now `{new}`", old.name));
            }
            rows.push(new.unwrap_or_else(|| row.to_owned()));
        }
        for (field, new) in fresh {
            changes.push(format!("`{}` is new, as `{new}`", field.name));
            rows.push(new);
        }
        if changes.is_empty() {
            return Ok(true);
        }
        let source = &mut self.files[at.file];
        let range = contract::edits::diagnostic_ranges(source.shown.clone(), &source.text)(
            place.unwrap_or(shape.span),
        );
        let fixed = written.is_some();
        if let Some(written) = written {
            source.edits.push(written.replace(&rows));
        }
        self.problems.push(Problem {
            source: at.source.clone(),
            missing: None,
            message: format!(
                "`{name}` is old. In what `{}` {}, {}.",
                at.source,
                verb(at),
                changes.join(", ")
            ),
            range,
            fixed,
        });
        Ok(fixed)
    }

    fn report(
        mut self,
        request: &Request,
        entry: &Path,
        signatures: &BTreeMap<String, Signature>,
        out: &mut Outcome,
    ) {
        // One fix has every shape, because a shape can need another one.
        let fix = Fix::edit(
            "Write the shapes that app.ts has",
            Applicability::MachineApplicable,
            self.files.iter_mut().filter_map(Source::edit).collect(),
        );
        let mut repaired = BTreeSet::new();
        let mut found = Vec::new();
        for problem in self.problems {
            let function = signatures[&problem.source].at;
            for d in &mut out.findings {
                d.message = without(&d.message, &problem.source, function);
            }
            if let Some((file, name)) = problem.missing {
                let path = &self.files[file].shown;
                for d in &mut out.findings {
                    let Some(range) = d.range.as_ref().filter(|r| r.file == *path) else {
                        continue;
                    };
                    if d.fixes.is_empty() && unknown(d).as_ref() == Some(&name) {
                        repaired.insert((path.as_str(), range.line));
                        d.message = format!("{} {}", problem.message, d.message);
                        d.fixes.push(fix.clone());
                    }
                }
                continue;
            }
            let mut own = Diagnostic::new(ids::CHECK_FINDING, problem.message);
            own.range = problem.range.or_else(|| position(request, entry, function));
            if problem.fixed {
                own = own.fix(fix.clone());
            }
            found.push(own);
        }
        if found.is_empty() && repaired.is_empty() {
            return;
        }
        for d in &mut out.findings {
            // Only the resource with the missing shape gains an empty value.
            if d.message.starts_with("[type-placeholder-type]")
                && d.message
                    .ends_with("has no empty value: type is unknown or unresolved")
                && d.range
                    .as_ref()
                    .is_some_and(|r| repaired.contains(&(r.file.as_str(), r.line)))
            {
                d.fixes.push(fix.clone());
            }
        }
        // A type check is empty now if every error of it is explained here.
        out.findings
            .retain(|d| !d.message.ends_with("TypeScript type check failed:"));
        out.findings.splice(0..0, found);
        let error = |d: &&Diagnostic| d.severity == exact_diag::Severity::Error;
        out.result["errors"] = json!(out.findings.iter().filter(error).count());
        out.text.clear();
    }
}

impl Source {
    fn edit(&mut self) -> Option<FileEdit> {
        let mut replacements = std::mem::take(&mut self.edits);
        if !self.added.is_empty() {
            let start = declarations(&self.text, &self.file);
            let before = &self.text[..start];
            let separate = before
                .lines()
                .last()
                .is_none_or(|line| line.trim().is_empty());
            let gap = if separate { "" } else { "\n" };
            replacements.push(Replacement {
                start,
                end: start,
                text: format!("{gap}{}\n", self.added.join("\n")),
            });
        }
        (!replacements.is_empty()).then(|| FileEdit {
            file: self.shown.clone(),
            revision: exact_diag::revision(self.text.as_bytes()),
            replacements,
        })
    }
}

/// Where `app.ts` exports a function.
fn position(request: &Request, entry: &Path, (line, column): (u32, u32)) -> Option<Range> {
    let app = entry.with_file_name("app.ts");
    let text = std::fs::read_to_string(&app).ok()?;
    let before = text.split_inclusive('\n').take(line as usize - 1);
    let at = before.map(str::len).sum::<usize>() + column as usize - 1;
    let shown = rel_display(&request.cwd, &app.to_string_lossy());
    Some(Range::in_text(shown, &text, at, at))
}

/// The type or the record that the contract compiler does not know, if `d` says so.
fn unknown(d: &Diagnostic) -> Option<String> {
    let after = |id: &str| Some(d.message.split_once(id)?.1);
    let rest = after("[type-unknown] unknown type `").or_else(|| {
        let rest = after("[type-unknown-function] `")?;
        rest.contains("` is not in the stdlib roster")
            .then_some(rest)
    })?;
    Some(rest.split_once('`')?.0.to_owned())
}

fn verb(at: &At) -> &'static str {
    if at.argument {
        "takes"
    } else {
        "answers"
    }
}

/// A field in Contract. The default of an optional one stands for an answer that leaves it out.
fn row(field: &Field, ty: &str, optional: bool) -> String {
    let default = match (optional, ty.ends_with('?')) {
        (false, _) => "",
        (true, true) => " = none",
        (true, false) => "? = none",
    };
    format!("{}: {ty}{default}", field.name)
}

/// Whether an answer can leave the field out. JSON has no `undefined`.
fn left_out(field: &Field, at: &At) -> bool {
    !at.argument && (field.optional || field.undefined)
}

/// The list type of `item`. Contract has no `T?[]`: a `?` comes after the brackets.
fn list(item: String) -> String {
    match item.strip_suffix('?') {
        Some(item) => format!("option<{item}>[]"),
        None => item + "[]",
    }
}

fn primitive(name: &str) -> bool {
    matches!(name, "number" | "string" | "bool")
}

/// The type of an argument that is a record, as far as the call shows it.
fn argument(arg: &Expr, known: &[&[Param]]) -> Option<TypeExpr> {
    match arg {
        Expr::Call(name, args, span)
            if !args.is_empty() && args.iter().all(|arg| matches!(arg, Expr::NamedArg(..))) =>
        {
            Some(TypeExpr::Named(name.clone(), *span))
        }
        Expr::List(items, span) => {
            let item = argument(items.first()?, known)?;
            Some(TypeExpr::List(Box::new(item), *span))
        }
        Expr::Ident(name, _) => {
            let mut params = known.iter().flat_map(|params| params.iter());
            params.find(|param| param.name == *name)?.ty.clone()
        }
        _ => None,
    }
}

/// The type errors of `message` but those at `place` in `app.ts`, where it exports `source`.
fn without(message: &str, source: &str, place: (u32, u32)) -> String {
    let site = format!("app.ts({},{}) TS", place.0, place.1);
    let hint = format!("Check `{source}`. ");
    let mut dropped = false;
    let kept = message.lines().filter(|line| {
        // What explains an error is indented below it.
        dropped = line.contains(&site) || dropped && line.starts_with(' ');
        !dropped && !line.starts_with(&hint)
    });
    kept.collect::<Vec<_>>().join("\n")
}

/// Where a file's declarations begin: after its last `use`, or at its first line.
fn declarations(text: &str, file: &File) -> usize {
    let Some(last) = file.uses.iter().map(|used| used.span.line).max() else {
        return 0;
    };
    // The path is the only string token of a use, including a grouped one.
    let path = scan_raw(text)
        .into_iter()
        .find(|t| t.line >= last && t.kind == RawKind::Str);
    let Some(path) = path else {
        return text.len();
    };
    let start = path.end as usize;
    let mut rest = text[start..].split_inclusive('\n');
    let end = start + rest.next().map_or(0, str::len);
    end + rest
        .next()
        .filter(|line| line.trim().is_empty())
        .map_or(0, str::len)
}

/// A shape's fields as the file spells them.
struct Written {
    start: usize,
    end: usize,
    rows: Vec<String>,
    lines: bool,
}

impl Written {
    /// None for a declaration with a comment, which a rewrite would lose, or without braces.
    fn of(source: &Source, shape: &ShapeDecl) -> Option<Written> {
        let text = &source.text;
        let mut offsets = contract::edits::span_ranges(text);
        let start = offsets(shape.span)?.0;
        let tokens = scan_raw(&text[start..]);
        let brace = |brace| {
            move |token: &RawToken| {
                token.kind == RawKind::Punct && token.text(&text[start..]) == brace
            }
        };
        let open = tokens.iter().position(brace("{"))?;
        let close = open + tokens[open..].iter().position(brace("}"))?;
        if tokens[open..close]
            .iter()
            .any(|t| matches!(t.kind, RawKind::Comment | RawKind::Slashdash))
        {
            return None;
        }
        let end = start + tokens[close].start as usize;
        let start = start + tokens[open].end as usize;
        let body = &text[start..end];
        let starts: Option<Vec<_>> = shape
            .fields
            .iter()
            .map(|f| Some(offsets(f.span)?.0))
            .collect();
        let starts = starts?;
        if starts.iter().any(|at| !(start..end).contains(at)) {
            return None;
        }
        let ends = starts.iter().skip(1).chain([&end]);
        let rows = starts.iter().zip(ends).map(|(from, to)| {
            let row = text[*from..*to].trim_end();
            row.trim_end_matches([',', ';']).trim_end().to_owned()
        });
        Some(Written {
            start,
            end,
            rows: rows.collect(),
            lines: body.contains('\n'),
        })
    }

    fn replace(&self, rows: &[String]) -> Replacement {
        let text = if self.lines {
            format!("\n  {},\n", rows.join(",\n  "))
        } else {
            format!(" {} ", rows.join(", "))
        };
        Replacement {
            start: self.start,
            end: self.end,
            text,
        }
    }
}
