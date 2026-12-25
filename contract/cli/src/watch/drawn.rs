//! What the iPhone build's watch app draws (LLP 1126.002 D9). The general admission also serves
//! a deployed plan, whose driver draws more.
use super::*;

const TAGS: [&str; 12] = [
    "view", "box", "row", "column", "main", "section", "header", "footer", "article", "aside",
    "text", "button",
];

/// Lay out boxes. The driver refuses or drops every other row, except a text's `font-size`.
fn places(row: StyleId) -> bool {
    let name = row.name();
    [
        "padding_", "margin_", "flex_", "justify_", "align_", "grid_",
    ]
    .iter()
    .any(|group| name.starts_with(group))
        || [
            "width",
            "height",
            "min_width",
            "min_height",
            "max_width",
            "max_height",
            "row_gap",
            "column_gap",
            "aspect_ratio",
            "display",
            "box_sizing",
            "direction",
        ]
        .contains(&name)
}

/// The edit that replaces an element without a drawing.
pub(super) fn replacement(tag: &str) -> &'static str {
    match tag {
        "list" => "use a `column` and a `for`",
        "progress" => "show the value as `text`, such as \"3 of 5\"",
        "image" => "use `text`",
        "scroll" => "use a `column`; the watch app scrolls the whole view",
        "input" => "use a `button` for each choice",
        "link" => "use a `button` that sets a state, and `if` to show the page",
        "hr" => "use `gap` on the `column`",
        "time" => "format the time in a `text`",
        _ => "use `column`, `row`, `text` or `button`",
    }
}

/// Whether a button always has one text.
fn label(children: &[Node]) -> bool {
    match children {
        [Node::Element { tag, .. }] => tag == "text",
        [Node::When {
            then, otherwise, ..
        }] => label(then) && label(otherwise),
        _ => false,
    }
}

/// The edit that an attribute needs, if the driver does not draw it on `tag`.
fn edit(tag: &str, name: &str, value: &Expr) -> Option<&'static str> {
    let name = contract_syntax::state::state_of(name).map_or(name, |(_, row)| row);
    match attr_valued(name, value) {
        Some(AttrTarget::Handler("press")) if tag == "button" => None,
        Some(AttrTarget::Handler("press")) => Some("put `press` on a `button`"),
        Some(AttrTarget::Handler(_)) => Some("the watch app sends only `press`; remove it"),
        Some(AttrTarget::Prop(prop) | AttrTarget::InvertedBoolProp(prop)) => {
            let known = ["text", "id", "accessibilityLabel", "disabled"].contains(&prop.name());
            (!known).then_some("the watch app does not use it; remove it")
        }
        Some(AttrTarget::Styles(_) | AttrTarget::Shorthand | AttrTarget::Flex) => {
            let rows = contract_lower::style_values(name, value).ok()?;
            rows.iter().find_map(|(row, value)| match row.name() {
                "font_size" if tag == "button" => {
                    Some("the watch app sets the size of a button's label; remove it")
                }
                "font_size" => None,
                "display" if !matches!(value, Expr::Str(s, _) if s != "none") => {
                    Some("use `if` to leave an element out")
                }
                name if tag == "text" && name.starts_with("padding_") => {
                    Some("put the padding on a `column` around the text")
                }
                _ if places(*row) => None,
                _ => Some(
                    "the watch app draws boxes, text and buttons in the system style; remove it",
                ),
            })
        }
        _ => None,
    }
}

/// Refuse, at its place in the source, what the watch app does not draw.
pub fn check_drawn(app: &Path, entry: &WatchEntry) -> Result<(), Vec<CompileError>> {
    let (file, sources) = load(app, entry)?;
    let mut errors = Vec::new();
    let nodes = file.components.iter().flat_map(|c| Node::walk(&c.view));
    for node in nodes {
        let Node::Element {
            tag,
            attrs,
            positional,
            children,
            span,
            ..
        } = node
        else {
            continue;
        };
        if !TAGS.contains(&tag.as_str()) {
            let edit = replacement(tag);
            errors.push(refusal(
                "watch-undrawn",
                format!("the watch app does not draw `{tag}`; {edit}"),
                *span,
            ));
            continue;
        }
        if tag == "button" && !(positional.len() == 1 && children.is_empty() || label(children)) {
            errors.push(refusal(
                "watch-undrawn",
                "the watch app draws a button's label alone; give this `button` one `text`".into(),
                *span,
            ));
        }
        let classes = attrs.iter().filter(|a| a.name == "class");
        // The general admission reports a class that it cannot read.
        let names = classes.filter_map(|a| contract_syntax::class::alternatives(&a.value).ok());
        let styles = names.flat_map(|names| class_rows(&file, attrs, names));
        for a in attrs.iter().chain(styles.flat_map(|(_, rows)| rows)) {
            if let Some(edit) = edit(tag, &a.name, &a.value) {
                errors.push(refusal(
                    "watch-undrawn",
                    format!("`{}` on `{tag}`: {edit}", a.name),
                    a.span,
                ));
            }
        }
    }
    // A style that several elements use is refused once.
    let mut seen = HashSet::new();
    errors.retain(|e| seen.insert((e.span, e.message.clone())));
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into_iter().map(|e| sources.resolve(e)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::tests::App;

    /// Check `view`, whose first line is line 8 of the file.
    fn refusals(view: &str) -> Vec<(u32, String)> {
        let view = view.replace('\n', "\n    ");
        let source = format!("style Loud\n  color=\"red\"\ncomponent A\n  state on = false\n  action go\n    on = true\n  view\n    {view}\n");
        let app = App::new(&[("watch.contract", &source)]);
        let entry = WatchEntry {
            source: "watch.contract".into(),
            component: "A".into(),
            sync: Vec::new(),
        };
        let errors = check_drawn(&app.0, &entry).err().unwrap_or_default();
        errors
            .into_iter()
            .map(|e| (e.span.line, e.message))
            .collect()
    }

    #[test]
    fn what_the_driver_draws_is_admitted() {
        for view in [
            "column gap=8 padding=6 align-items=\"center\"\n  row justify-content=\"center\"\n    text \"a\" font-size=30 width=20",
            "column display=\"grid\" grid-template-columns=\"1fr 1fr\"\n  text \"a\"\n  text \"b\"",
            "button press=go disabled=on height=44 aria-label=\"Go\"\n  if on\n    text \"a\"\n  else\n    text \"b\"",
            "button \"Go\" press=go padding=4",
        ] {
            assert_eq!(refusals(view), [], "{view}");
        }
    }

    #[test]
    fn what_the_driver_does_not_draw_is_refused_at_its_line() {
        for (view, line, said) in [
            (
                "column\n  progress value=1 max=2",
                9,
                "show the value as `text`",
            ),
            (
                "column\n  text \"a\"\n  list\n    text \"b\"",
                10,
                "a `column` and a `for`",
            ),
            ("image \"symbol:heart\" width=9 height=9", 8, "use `text`"),
            ("scroll\n  text \"a\"", 8, "scrolls the whole view"),
            ("text \"a\" font-weight=700", 8, "in the system style"),
            ("column\n  text \"a\" class=Loud", 2, "`color` on `text`"),
            ("text \"a\" padding=4", 8, "on a `column` around the text"),
            (
                "text \"a\" display=(on ? \"none\" : \"block\")",
                8,
                "use `if`",
            ),
            (
                "column press=go\n  text \"a\"",
                8,
                "put `press` on a `button`",
            ),
            (
                "column role=\"group\"\n  text \"a\"",
                8,
                "`role` on `column`",
            ),
            (
                "button \"Go\" press=go font-size=20",
                8,
                "size of a button's label",
            ),
            (
                "button press=go\n  text \"a\"\n  text \"b\"",
                8,
                "one `text`",
            ),
            ("button press=go\n  if on\n    text \"a\"", 8, "one `text`"),
        ] {
            let found = refusals(view);
            let one =
                matches!(&found[..], [(at, message)] if *at == line && message.contains(said));
            assert!(one, "{view}: {found:?}");
        }
    }
}
