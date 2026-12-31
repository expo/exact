//! CommonJS in the inputs of a bundle.
use crate::{bundle_error, check, BuildError};
use oxc_allocator::Allocator;
use oxc_ast::ast::{AssignmentTarget, Expression, Program, SimpleAssignmentTarget, Statement};
use oxc_ast::AstKind;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{GetSpan, SourceType};
use std::path::Path;

/// Refuses a file whose `import.meta` makes it an ES module and that sets `module.exports`. Both
/// bundlers accept it, and the page then stops because `module` is not defined.
pub fn refuse_mixed(path: &str, file: &Path) -> Result<(), BuildError> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    if !text.contains("import.meta") || !text.contains("exports") {
        return Ok(());
    }
    let arena = Allocator::default();
    let ty = SourceType::from_path(file).unwrap_or_default();
    let parsed = Parser::new(&arena, &text, ty).parse();
    if parsed.module_record.import_metas.is_empty() {
        return Ok(());
    }
    let semantic = SemanticBuilder::new()
        .with_build_nodes(true)
        .build(&parsed.program)
        .semantic;
    let scoping = semantic.scoping();
    let mut first = None;
    for name in ["module", "exports"] {
        let free = scoping.root_unresolved_references().iter();
        let free = free.filter(|(free, _)| free.as_str() == name);
        for &id in free.flat_map(|(_, uses)| uses) {
            let reference = scoping.get_reference(id);
            let node = reference.node_id();
            // A library that looks for CommonJS runs without it.
            if matches!(semantic.nodes().parent_kind(node), AstKind::UnaryExpression(e) if e.operator.is_typeof())
            {
                return Ok(());
            }
            if reference.is_value() {
                let at = semantic.nodes().kind(node).span().start as usize;
                first = Some(first.map_or(at, |first: usize| first.min(at)));
            }
        }
    }
    let Some(at) = first else {
        return Ok(());
    };
    let (line, column) = check::position(&text, at);
    Err(bundle_error(format!(
        "{path}:{line}:{column}: A file that uses `import.meta` is an ES module, which has no `module.exports` or `exports`. Write `export` instead."
    )))
}

/// Whether a CommonJS file sets a property of `exports` below its top level. Bun turns each into an
/// `export`, which is invalid there, unless the file sets `module.exports`.
pub(crate) fn exports_inside(program: &Program<'_>) -> bool {
    #[derive(Default)]
    struct Finder(bool);
    impl<'a> Visit<'a> for Finder {
        fn visit_assignment_target(&mut self, target: &AssignmentTarget<'a>) {
            if let Some(SimpleAssignmentTarget::StaticMemberExpression(member)) =
                target.as_simple_assignment_target()
            {
                self.0 |=
                    matches!(&member.object, Expression::Identifier(id) if id.name == "exports");
            }
        }
    }
    let mut finder = Finder::default();
    let inner = program.body.iter();
    for statement in inner.filter(|s| !matches!(s, Statement::ExpressionStatement(_))) {
        finder.visit_statement(statement);
    }
    finder.0
}
