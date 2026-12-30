//! What a tag that holds text may have as its children (LLP 1011.002 D1).

use super::*;

/// Refuses a child that is no run of `tag`, and an image in a text with columns.
pub(super) fn check(
    tag: &str,
    positional: &[Expr],
    expanded: &[Attr],
    vertical: Option<&Attr>,
    children: &[Node],
    shared: &crate::components::Compiled<'_>,
) -> Result<(), LowerError> {
    // Regions have no node of their own: a `for`, `if` or `match`
    // among a paragraph's runs produces only its runs (LLP 1011.002
    // D1), as a call of a shared component does. An image in the text is a
    // child of the paragraph or of a `text` in it.
    fn no_run<'n>(
        c: &'n Node,
        images: bool,
        shared: &crate::components::Compiled<'n>,
    ) -> Option<&'n Node> {
        let first = |view: &'n [Node]| view.iter().find_map(|c| no_run(c, images, shared));
        match c {
            Node::Element { tag, .. } => {
                let run = matches!(tag.as_str(), "text" | "strong" | "em" | "time")
                    || images && tag == "image";
                (!run).then_some(c)
            }
            Node::Use { name, .. } => shared.view(name).map_or(Some(c), first),
            Node::Children { .. } => Some(c),
            region => region.children().find_map(|c| no_run(c, images, shared)),
        }
    }
    // A `text` that holds runs, not a string or a `time` value.
    let paragraph =
        tags::paragraph(tag) && positional.is_empty() && !expanded.iter().any(|a| a.name == "text");
    // Columns lay a paragraph's lines out apart, which an image's
    // place is not read from (LLP 1011.002, "Not built").
    fn has_image(c: &Node, shared: &crate::components::Compiled<'_>) -> bool {
        match c {
            Node::Element { tag, .. } if tag == "image" => true,
            Node::Use { name, children, .. } => {
                let mut held = shared.view(name).into_iter().flatten().chain(children);
                held.any(|c| has_image(c, shared))
            }
            Node::Children { .. } => false,
            node => node.children().any(|c| has_image(c, shared)),
        }
    }
    let columns = vertical.or_else(|| {
        expanded
            .iter()
            .find(|a| matches!(a.name.as_str(), "columns" | "column-count" | "column-width"))
    });
    if let Some(a) = columns.filter(|_| children.iter().any(|c| has_image(c, shared))) {
        if a.name == "writing-mode" {
            return err(
                "lower-attr-tag",
                "Move the inline `image` outside the `text` or remove `writing-mode`.",
                a.span,
            );
        }
        return err(
            "lower-attr-tag",
            format!(
                "`{}`: a multi-column `text` holds no `image` in its text",
                a.name
            ),
            a.span,
        );
    }
    if let Some(bad) = children.iter().find_map(|c| no_run(c, paragraph, shared)) {
        return err(
            "lower-leaf-children",
            if paragraph {
                "a text paragraph holds `text`, `strong`, `em` or `time` runs and `image`s"
            } else {
                "this holds `text`, `strong`, `em` or `time` runs; an `image` is the child of a `text` that holds runs alone"
            },
            bad.span(),
        );
    }
    Ok(())
}
