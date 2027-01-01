//! The app's generated declarations are a type dependency even when the editor
//! inserts an ordinary named import (LLP 1208 D1).
use oxc_ast::{
    ast::{Expression, ImportDeclarationSpecifier as Spec},
    AstKind,
};
use oxc_semantic::Semantic;
use oxc_span::Span;
use std::path::{Component, Path};

/// Resolve relative to the importing file, without opening the editor's copy.
pub fn is_declaration(file: &Path, name: &str) -> bool {
    let path = Path::new(name);
    if !(name.starts_with("./") || name.starts_with("../"))
        || !matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("app.contract" | "app.contract.d.ts")
        )
    {
        return false;
    }
    let mut depth = file.parent().map_or(0, |dir| dir.components().count());
    for part in path.parent().unwrap().components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    depth == 0
}

fn reads_value(semantic: &Semantic<'_>, spec: &Spec<'_>) -> bool {
    let (name, symbol) = match spec {
        Spec::ImportSpecifier(s) => (s.local.name.as_str(), s.local.symbol_id.get()),
        Spec::ImportDefaultSpecifier(s) => (s.local.name.as_str(), s.local.symbol_id.get()),
        Spec::ImportNamespaceSpecifier(s) => (s.local.name.as_str(), s.local.symbol_id.get()),
    };
    let scope = semantic.scoping();
    // A value read of an explicit type import is unresolved in the value
    // namespace. A shadowing local resolves normally.
    scope
        .root_unresolved_references()
        .get(name)
        .is_some_and(|refs| refs.iter().any(|&id| scope.get_reference(id).is_value()))
        || symbol.is_some_and(|id| scope.get_resolved_references(id).any(|r| r.is_value()))
}

#[derive(Default)]
pub struct Imports {
    statements: Vec<Span>,
    literals: Vec<(Span, String)>,
}

fn candidate(source: &str) -> bool {
    source.contains("import") && (source.contains("app.contract") || source.contains('\\'))
}

impl Imports {
    pub fn read(file: &Path, source: &str) -> Result<Self, String> {
        if !candidate(source) {
            return Ok(Self::default());
        }
        let arena = oxc_allocator::Allocator::default();
        let parsed = oxc_parser::Parser::new(&arena, source, oxc_span::SourceType::ts()).parse();
        if !parsed.diagnostics.is_empty() {
            return Ok(Self::default());
        }
        let built = oxc_semantic::SemanticBuilder::new()
            .with_build_nodes(true)
            .build(&parsed.program);
        Self::collect(file, &built.semantic)
    }

    pub fn collect(file: &Path, semantic: &Semantic<'_>) -> Result<Self, String> {
        let mut imports = Self::default();
        if !candidate(semantic.source_text()) {
            return Ok(imports);
        }
        let refusal = |name: &str| {
            format!("{}: `{name}` provides only types. Use `import type` and get runtime values from a TypeScript module.", file.display())
        };
        for node in semantic.nodes().iter() {
            let import = match node.kind() {
                AstKind::ImportDeclaration(import) => import,
                AstKind::ImportExpression(expr) => {
                    if let Expression::StringLiteral(literal) = expr.source.get_inner_expression() {
                        if let Some(name) =
                            literal.value.as_str().filter(|s| is_declaration(file, s))
                        {
                            return Err(refusal(name));
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            let Some(name) = import
                .source
                .value
                .as_str()
                .filter(|s| is_declaration(file, s))
            else {
                continue;
            };
            let runtime = import.specifiers.as_ref().is_none_or(|specs| {
                specs.is_empty() && !import.import_kind.is_type()
                    || specs.iter().any(|spec| reads_value(semantic, spec))
            });
            if runtime {
                return Err(refusal(name));
            }
            imports.statements.push(import.span);
            if let Some(short) = name.strip_suffix(".d.ts") {
                // TypeScript requires a declaration-wide `import type` for a literal
                // .d.ts path. Use its ordinary module name, keeping later columns intact.
                let span = import.source.span;
                let literal = format!("{short:?}");
                imports.literals.push((
                    span,
                    format!("{literal:<width$}", width = span.size() as usize),
                ));
            }
        }
        Ok(imports)
    }

    pub fn is_empty(&self) -> bool {
        self.statements.is_empty()
    }

    pub fn erases(&self, span: Span) -> bool {
        self.statements.contains(&span)
    }

    pub fn normalize(&self, source: &mut String) -> bool {
        for (span, literal) in self.literals.iter().rev() {
            source.replace_range(span.start as usize..span.end as usize, literal);
        }
        !self.literals.is_empty()
    }

    pub fn erase(&self, source: &mut String) {
        for span in self.statements.iter().rev() {
            let blank = span
                .source_text(source)
                .replace(|c| c != '\n' && c != '\r', " ");
            source.replace_range(span.start as usize..span.end as usize, &blank);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_imports_follow_bindings_and_resolve_only_the_app_root() {
        let file = Path::new("lib/read.ts");
        let source = "import { Result as R } from '../app.contract.d.ts';\nfunction read(R: string): R<'read'> { return R }";
        let imports = Imports::read(file, source).unwrap();
        let mut text = source.to_owned();
        imports.normalize(&mut text);
        assert_eq!(text.len(), source.len());
        assert!(text.contains("../app.contract"));
        assert!(!text.contains(".d.ts"));
        assert!(Imports::read(Path::new("app.ts"), source)
            .unwrap()
            .is_empty());
        assert!(Imports::read(file, &source.replace("../", "./"))
            .unwrap()
            .is_empty());
        for bad in [
            "import { Result as R } from '../app.contract'; const x = R",
            "import type { Result } from '../app.contract'; const x = Result",
            "import {type Result, Reply} from '../app.contract'; const x = Reply",
            "import '../app.contract'",
            "async function read() { return import('../app.contract') }",
        ] {
            assert!(
                Imports::read(file, bad).is_err_and(|e| e.contains("only types")),
                "{bad}"
            );
        }
    }
}
