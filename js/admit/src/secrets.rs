//! Admission for the stateless kept-secret import (LLP 1172.009.000 D2).
use crate::locals::binding;
use oxc_ast::{ast::*, AstKind};
use oxc_semantic::{Semantic, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan, Span};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const IMPORT: &str = "exact:secrets";

/// A value that reaches `exact:secrets`: one of its functions, or a module object
/// whose named members do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Function,
    Module(Forwarded),
}

/// What a module exports from `exact:secrets`, by exported name.
pub type Forwarded = BTreeMap<String, Value>;

/// What the module behind each local import specifier of one file forwards.
pub type Links = BTreeMap<String, Forwarded>;

/// A refused call, with the literal name when the refusal is about one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub id: &'static str,
    pub message: String,
    pub span: Span,
    pub name: Option<String>,
}

impl Refusal {
    fn at(id: &'static str, message: String, span: Span) -> Self {
        Self {
            id,
            message,
            span,
            name: None,
        }
    }
}

fn functions() -> Forwarded {
    ["read", "write", "remove"]
        .map(|name| (name.to_owned(), Value::Function))
        .into()
}

fn module(source: &str, links: &Links) -> Option<Forwarded> {
    if source == IMPORT {
        Some(functions())
    } else {
        links
            .get(source)
            .filter(|fields| !fields.is_empty())
            .cloned()
    }
}

/// A member whose name is computed may be any function of the module.
fn field(fields: &Forwarded, name: Option<&str>) -> Option<Value> {
    match name {
        Some(name) => fields.get(name).cloned(),
        None => fields
            .values()
            .any(|value| *value == Value::Function)
            .then_some(Value::Function),
    }
}

/// A reserved name remains available to the account door under its own grant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reservations {
    pub auth: Option<String>,
    pub headers: BTreeSet<String>,
}

impl Reservations {
    fn refusal(&self, name: &str, lines: &[String]) -> Option<(&'static str, &'static str)> {
        if self.headers.contains(name) {
            return Some(("secret-name-header", "reserved by a request header"));
        }
        if self.auth.as_deref() == Some(name) {
            return Some(("secret-name-auth", "reserved by app.json auth.secret"));
        }
        for line in lines {
            let mut words = line.split_whitespace();
            let kind = words.next();
            if words.next() == Some(name) {
                return (kind != Some("secret.keep"))
                    .then_some(("secret-name-held", "held for one launch by secret.hold"));
            }
        }
        Some(("secret-name-missing", "missing a secret.keep grant"))
    }

    /// Only eligible lines may cross into the signed artifact.
    pub fn admit(
        &self,
        lines: &[String],
        program: &Program<'_>,
        site: Span,
        links: &Links,
    ) -> Result<Vec<String>, Refusal> {
        let kept = self
            .eligible(lines)
            .map_err(|why| Refusal::at("contract-ts-grants", why, site))?;
        for (name, at) in literal_calls(program, links) {
            if let Some((id, reason)) = self.refusal(&name, lines) {
                let message = format!(
                    "`{name}` is {reason}. Use a separate name with its own `secret.keep` grant."
                );
                return Err(Refusal {
                    id,
                    message,
                    span: at,
                    name: Some(name),
                });
            }
        }
        if kept.is_empty() {
            return Err(Refusal::at(
                "contract-ts-grants",
                "Declare a separate `secret.keep` name for `exact:secrets` in app.ts.".into(),
                site,
            ));
        }
        Ok(kept)
    }

    fn eligible(&self, lines: &[String]) -> Result<Vec<String>, String> {
        let mut names = BTreeSet::new();
        let mut kept = Vec::new();
        for line in lines {
            let mut words = line.split_whitespace();
            let kind = words.next();
            if kind == Some("secret.hold") {
                exact_grants::process::validate(line)?;
            } else {
                exact_grants::GrantSet::parse(line)?;
            }
            let name = words.next().ok_or("Give each secret grant a name.")?;
            if !names.insert(name) {
                return Err(format!("Declare only one secret grant for `{name}`."));
            }
            if kind == Some("secret.keep")
                && !self.headers.contains(name)
                && self.auth.as_deref() != Some(name)
            {
                kept.push(line.clone());
            }
        }
        Ok(kept)
    }
}

/// The symbols of one file that reach `exact:secrets`. Following symbols, not names,
/// keeps a shadowing parameter from triggering a refusal.
struct Values<'s, 'a> {
    sem: &'s Semantic<'a>,
    symbols: HashMap<SymbolId, Value>,
}

impl<'s, 'a> Values<'s, 'a> {
    fn new(program: &Program<'a>, sem: &'s Semantic<'a>, links: &Links) -> Self {
        let mut values = Self {
            sem,
            symbols: HashMap::new(),
        };
        for stmt in &program.body {
            let Statement::ImportDeclaration(import) = stmt else {
                continue;
            };
            if import.import_kind.is_type() {
                continue;
            }
            let Some(fields) = import
                .source
                .value
                .as_str()
                .and_then(|source| module(source, links))
            else {
                continue;
            };
            for spec in import.specifiers.iter().flatten() {
                let (symbol, value) = match spec {
                    ImportDeclarationSpecifier::ImportSpecifier(row) => {
                        if row.import_kind.is_type() {
                            continue;
                        }
                        let name = row.imported.name();
                        let value = field(&fields, Some(name.as_str()));
                        (row.local.symbol_id.get(), value)
                    }
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(row) => {
                        (row.local.symbol_id.get(), fields.get("default").cloned())
                    }
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(row) => {
                        let value = Some(Value::Module(fields.clone()));
                        (row.local.symbol_id.get(), value)
                    }
                };
                if let (Some(symbol), Some(value)) = (symbol, value) {
                    values.symbols.insert(symbol, value);
                }
            }
        }
        if !values.symbols.is_empty() {
            values.follow_declarations();
        }
        values
    }

    /// Aliases and destructured members, such as `const { read } = keys`, until no
    /// declaration reaches a new symbol.
    fn follow_declarations(&mut self) {
        let declarators: Vec<&'s VariableDeclarator<'a>> = self
            .sem
            .nodes()
            .iter()
            .filter_map(|node| match node.kind() {
                AstKind::VariableDeclarator(d) => Some(d),
                _ => None,
            })
            .collect();
        for _ in 0..=declarators.len() {
            let mut changed = false;
            for declarator in &declarators {
                let Some(value) = declarator.init.as_ref().and_then(|e| self.eval(e)) else {
                    continue;
                };
                changed |= self.bind(&declarator.id, value);
            }
            if !changed {
                break;
            }
        }
    }

    fn bind(&mut self, pattern: &BindingPattern<'a>, value: Value) -> bool {
        match pattern {
            BindingPattern::BindingIdentifier(id) => {
                let Some(symbol) = id.symbol_id.get() else {
                    return false;
                };
                self.symbols.insert(symbol, value.clone()) != Some(value)
            }
            BindingPattern::AssignmentPattern(pattern) => self.bind(&pattern.left, value),
            BindingPattern::ObjectPattern(pattern) => {
                let Value::Module(fields) = value else {
                    return false;
                };
                let mut changed = false;
                for property in &pattern.properties {
                    let name = property.key.static_name();
                    if let Some(value) = field(&fields, name.as_ref().and_then(|n| n.as_str())) {
                        changed |= self.bind(&property.value, value);
                    }
                }
                if let Some(rest) = &pattern.rest {
                    changed |= self.bind(&rest.argument, Value::Module(fields));
                }
                changed
            }
            BindingPattern::ArrayPattern(_) => false,
        }
    }

    fn eval(&self, expr: &Expression<'a>) -> Option<Value> {
        match expr.get_inner_expression() {
            Expression::ChainExpression(chain) => match &chain.expression {
                ChainElement::TSNonNullExpression(inner) => self.eval(&inner.expression),
                ChainElement::CallExpression(_) => None,
                element => self.member(element.as_member_expression()?),
            },
            inner => match inner.as_member_expression() {
                Some(member) => self.member(member),
                None => self.symbols.get(&binding(self.sem, inner)?).cloned(),
            },
        }
    }

    fn member(&self, member: &MemberExpression<'a>) -> Option<Value> {
        let Value::Module(fields) = self.eval(member.object())? else {
            return None;
        };
        let name = member.static_property_name();
        field(&fields, name.and_then(|n| n.as_str()))
    }

    fn reference(&self, name: &ModuleExportName<'a>) -> Option<Value> {
        let ModuleExportName::IdentifierReference(id) = name else {
            return None;
        };
        let symbol = self
            .sem
            .scoping()
            .get_reference(id.reference_id.get()?)
            .symbol_id()?;
        self.symbols.get(&symbol).cloned()
    }
}

fn literal_calls<'a>(program: &'a Program<'a>, links: &Links) -> Vec<(String, Span)> {
    let built = SemanticBuilder::new().with_build_nodes(true).build(program);
    let values = Values::new(program, &built.semantic, links);
    if values.symbols.is_empty() {
        return Vec::new();
    }
    built
        .semantic
        .nodes()
        .iter()
        .filter_map(|node| {
            let AstKind::CallExpression(call) = node.kind() else {
                return None;
            };
            if values.eval(&call.callee) != Some(Value::Function) {
                return None;
            }
            let arg = call
                .arguments
                .first()?
                .as_expression()?
                .get_inner_expression();
            let name = match arg {
                Expression::StringLiteral(s) => s.value.as_str()?,
                Expression::TemplateLiteral(t) if t.expressions.is_empty() => {
                    t.quasis.first()?.value.cooked.as_ref()?.as_str()?
                }
                _ => return None,
            };
            Some((name.to_owned(), arg.span()))
        })
        .collect()
}

/// Each literal name passed to a function that reaches `exact:secrets`, with its span.
pub fn calls<'a>(program: &'a Program<'a>, links: &Links) -> Vec<(String, Span)> {
    literal_calls(program, links)
}

/// The first import or re-export that reaches `exact:secrets`, directly or through a
/// linked module.
pub fn site(program: &Program<'_>, links: &Links) -> Option<Span> {
    program.body.iter().find_map(|stmt| {
        let source = match stmt {
            Statement::ImportDeclaration(d) if !d.import_kind.is_type() => &d.source,
            Statement::ExportFromDeclaration(d) if !d.export_kind.is_type() => &d.source,
            Statement::ExportAllDeclaration(d) if !d.export_kind.is_type() => &d.source,
            _ => return None,
        };
        module(source.value.as_str()?, links).map(|_| source.span)
    })
}

/// What this module exports from `exact:secrets`, given what its own imports forward.
pub fn forwarded<'a>(program: &'a Program<'a>, links: &Links) -> Forwarded {
    let built = SemanticBuilder::new().with_build_nodes(true).build(program);
    let values = Values::new(program, &built.semantic, links);
    let mut out = Forwarded::new();
    for stmt in &program.body {
        match stmt {
            Statement::ExportFromDeclaration(e) if !e.export_kind.is_type() => {
                let Some(fields) = e.source.value.as_str().and_then(|s| module(s, links)) else {
                    continue;
                };
                for spec in e.specifiers.iter().filter(|s| !s.export_kind.is_type()) {
                    if let Some(value) = fields.get(spec.local.name().as_str()) {
                        out.insert(spec.exported.name().as_str().to_owned(), value.clone());
                    }
                }
            }
            Statement::ExportNamedDeclaration(e) if !e.export_kind.is_type() => {
                for ExportSpecifier {
                    local: name,
                    exported,
                    export_kind,
                    ..
                } in e.specifiers.iter()
                {
                    if export_kind.is_type() {
                        continue;
                    }
                    if let Some(value) = values.reference(name) {
                        out.insert(exported.name().as_str().to_owned(), value);
                    }
                }
            }
            Statement::ExportDeclaration(e) => {
                let Declaration::VariableDeclaration(d) = &e.declaration else {
                    continue;
                };
                for id in d
                    .declarations
                    .iter()
                    .flat_map(|d| d.id.get_binding_identifiers())
                {
                    let value = id.symbol_id.get().and_then(|s| values.symbols.get(&s));
                    if let Some(value) = value {
                        out.insert(id.name.as_str().to_owned(), value.clone());
                    }
                }
            }
            Statement::ExportAllDeclaration(e) if !e.export_kind.is_type() => {
                let Some(fields) = e.source.value.as_str().and_then(|s| module(s, links)) else {
                    continue;
                };
                match &e.exported {
                    Some(name) => {
                        out.insert(name.name().as_str().to_owned(), Value::Module(fields));
                    }
                    None => out.extend(fields.into_iter().filter(|(name, _)| name != "default")),
                }
            }
            Statement::ExportDefaultDeclaration(e) => {
                if let Some(value) = e.declaration.as_expression().and_then(|x| values.eval(x)) {
                    out.insert("default".to_owned(), value);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxc_allocator::Allocator;

    fn with_program<T>(src: &str, f: impl for<'a> FnOnce(&'a Program<'a>) -> T) -> T {
        let arena = Allocator::default();
        let parsed = oxc_parser::Parser::new(&arena, src, oxc_span::SourceType::ts()).parse();
        assert!(
            parsed.diagnostics.is_empty(),
            "{src}: {:?}",
            parsed.diagnostics
        );
        let program = arena.alloc(parsed.program);
        f(program)
    }

    fn names(src: &str, links: &Links) -> Vec<String> {
        with_program(src, |program| {
            calls(program, links)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        })
    }

    #[test]
    fn optional_destructured_and_asserted_calls_are_checked() {
        let none = Links::new();
        for src in [
            r#"import * as keys from "exact:secrets"; keys?.read("a");"#,
            r#"import * as keys from "exact:secrets"; keys.read?.("a");"#,
            r#"import * as keys from "exact:secrets"; (keys?.read)("a");"#,
            r#"import * as keys from "exact:secrets"; keys?.["read"]("a");"#,
            r#"import * as keys from "exact:secrets"; keys!.read("a");"#,
            r#"import { read } from "exact:secrets"; read!("a");"#,
            r#"import { read } from "exact:secrets"; read?.("a");"#,
            r#"import * as keys from "exact:secrets"; const { read } = keys; read("a");"#,
            r#"import * as keys from "exact:secrets"; const { read: r = null } = keys; r("a");"#,
            r#"import * as keys from "exact:secrets"; const { ...rest } = keys; rest.read("a");"#,
            r#"import * as keys from "exact:secrets"; const k = keys; const { write } = k; write("a", "");"#,
            r#"import * as keys from "exact:secrets"; const r = keys.remove; r(`a`);"#,
            r#"import { read as get } from "exact:secrets"; const g = get; g("a");"#,
        ] {
            assert_eq!(names(src, &none), ["a"], "{src}");
        }
    }

    #[test]
    fn shadowed_and_unrelated_calls_are_not_checked() {
        let none = Links::new();
        for src in [
            r#"import { read } from "exact:secrets"; function f(read: Function) { read("a"); }"#,
            r#"import * as keys from "exact:secrets"; function f(keys: any) { keys.read("a"); }"#,
            r#"import * as keys from "exact:secrets"; function f({ read }: any) { read("a"); }"#,
            r#"import type { read } from "exact:secrets"; read("a");"#,
            r#"import * as keys from "./other"; keys.read("a");"#,
            r#"import * as keys from "exact:secrets"; keys.read(name);"#,
        ] {
            assert!(names(src, &none).is_empty(), "{src}");
        }
    }

    #[test]
    fn re_exported_functions_and_namespaces_are_followed() {
        let none = Links::new();
        let all = functions();
        for (src, expected) in [
            (
                r#"export { read, write as put } from "exact:secrets";"#,
                vec!["put", "read"],
            ),
            (
                r#"export * from "exact:secrets";"#,
                vec!["read", "remove", "write"],
            ),
            (r#"export * as keys from "exact:secrets";"#, vec!["keys"]),
            (
                r#"import { read } from "exact:secrets"; export { read as get };"#,
                vec!["get"],
            ),
            (
                r#"import * as k from "exact:secrets"; export const { read } = k;"#,
                vec!["read"],
            ),
            (
                r#"import * as k from "exact:secrets"; export default k;"#,
                vec!["default"],
            ),
            (r#"export type { read } from "exact:secrets";"#, vec![]),
            (r#"export function read(name: string) {}"#, vec![]),
        ] {
            let out = with_program(src, |program| forwarded(program, &none));
            assert_eq!(out.keys().collect::<Vec<_>>(), expected, "{src}");
        }
        let out = with_program(r#"export * as keys from "exact:secrets";"#, |program| {
            forwarded(program, &none)
        });
        assert_eq!(out["keys"], Value::Module(all.clone()));

        let links = Links::from([
            (
                "./keys".to_owned(),
                Forwarded::from([("get".to_owned(), Value::Function)]),
            ),
            (
                "./ns".to_owned(),
                Forwarded::from([("store".to_owned(), Value::Module(all))]),
            ),
        ]);
        for src in [
            r#"import { get } from "./keys"; get("a");"#,
            r#"import * as k from "./keys"; k.get("a");"#,
            r#"import { store } from "./ns"; store.read("a");"#,
            r#"import * as ns from "./ns"; const { store: { write } } = ns; write("a", "");"#,
        ] {
            assert_eq!(names(src, &links), ["a"], "{src}");
        }
        assert!(names(r#"import * as k from "./keys"; k.format("a");"#, &links).is_empty());
        let site = with_program(
            r#"import x from "y";
import { get } from "./keys";"#,
            |program| site(program, &links),
        );
        assert_eq!(site.map(|s| s.start), Some(39));
    }
}
