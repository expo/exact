//! CommonJS in the inputs of a bundle.
use crate::{bundle_error, check, BuildError};
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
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
            let parent = semantic.nodes().parent_kind(node);
            // A library that looks for CommonJS runs without it.
            if matches!(parent, AstKind::UnaryExpression(e) if e.operator.is_typeof()) {
                return Ok(());
            }
            let sets = name == "exports"
                || matches!(parent, AstKind::StaticMemberExpression(m) if m.property.name == "exports");
            let mut around = semantic.nodes().ancestor_kinds(node);
            let caught = around.any(|kind| matches!(kind, AstKind::TryStatement(_)));
            if reference.is_value() && sets && !caught {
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
