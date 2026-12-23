//! Component-owned requests at their uses (LLP 1191 S4b): what a child may
//! own depends on where it is used, which only the expanded root shows.

use super::{File, Sink, TypeError, Types};

/// A route's screen in an outlet asks its host's source once for each
/// visit; a use of that component anywhere else would own a row of the
/// host's one answer per use (`check_children` refuses that for any other
/// child). Refused at each such use.
pub(crate) fn host_rows_by_placement(
    file: &File,
    types: &Types,
    expanded: &contract_syntax::Expanded,
    sink: &mut Sink,
) {
    for row in &expanded.owned {
        if !types.shapes.route_components.contains(&row.component) {
            continue;
        }
        let Some(r) = (expanded.root.resources.iter()).find(|r| r.name == row.name) else {
            continue;
        };
        // A device fact holds no app data and opens no request: a row of it
        // per use is allowed here as `check_children` allows it in any child.
        if !exact_plan::host_owned_source(&r.source) || contract_syntax::inline::device_fact(r) {
            continue;
        }
        let (root, name) = (&file.components[0].name, &row.component);
        let resource = r.name.split('#').next().unwrap_or_default();
        sink.push(TypeError::new("type-child-resource", format!(
                "`{}` is the host's, one answer for the app, and `{name}` is used here outside a route's `outlet`, where each use would own a row of it: render `{name}` only through `routes`, or declare `resource {resource} = {}(…)` in `{root}` and pass `{name}` its value as a prop",
                r.source, r.source
            ), row.span));
    }
}

#[test]
fn a_keyed_row_allows_independent_reads_and_reports_unsafe_uses_once() {
    let source = "component App:
  view:
    column:
      for id in [1, 2] key=id:
        Row(id=id)

component Row:
  props:
    id: number
  resource name = getName(id) as shape string
  view:
    text name
";
    let diagnostics = |source: &str| {
        let file = contract_syntax::parse(source).unwrap();
        crate::check_all(&file, false, |_| false, None)
            .err()
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.id, e.span.line, e.span.col))
            .collect::<Vec<_>>()
    };
    let placement = ("syntax-child-request-place", 5, 9);
    assert_eq!(diagnostics(source), []);
    let mutation = source.replace("  resource", "  mutation saved as shape string\n  resource");
    assert_eq!(diagnostics(&mutation), [placement]);
    assert_eq!(
        diagnostics(&mutation.replace("Row(id=id)", "Row(id=id)\n      text missing")),
        [placement, ("type-unknown-name", 6, 12)]
    );
    for app in [
        source.replace("column:", "list virtualized=true:"),
        source.replace("Row(id=id)", "if id == 1:\n          Row(id=id)"),
        source.replace("Row(id=id)", "for x in [1] key=x:\n          Row(id=id)"),
    ] {
        let errors = diagnostics(&app);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].0, placement.0);
    }
    let indexed = source.replace("for id in", "for id, i in");
    for app in [
        indexed.replace("key=id", "key=i"),
        indexed.replace("Row(id=id)", "Row(id=i)"),
        source.replace(
            "resource name = getName(id)",
            "state local = 1\n  resource name = getName(local)",
        ),
    ] {
        let errors = diagnostics(&app);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].0, "syntax-child-request-state");
    }
    for usage in [
        "view:\n    text (pending(name) ? \"Wait\" : name)",
        "derive busy = name is Pending\n  view:\n    text (busy ? \"Wait\" : name)",
        "action reload:\n    refresh name\n  view:\n    button name press=reload",
    ] {
        let app = source.replace("view:\n    text name", usage);
        assert_eq!(diagnostics(&app), [placement], "{usage}");
    }
}

#[test]
fn a_child_list_resource_points_to_the_root_and_a_prop() {
    let header = r#"source read(id: string) -> string:
  url "https://example.invalid/read/{id}"

component App:"#;
    let requests = r#"  state ids: string[2] = ["a", "b"]
  resource group = read(ids.join(",")) as shape string
  resource names = read(id) for id in ids as shape string"#;
    let check = |source: &str| {
        let file = contract_syntax::parse(source).unwrap();
        crate::check_all(&file, false, |_| false, None).map(|_| ())
    };
    let errors = check(&format!(
        r#"{header}
  view:
    Names()

component Names:
{requests}
  view:
    text names.join(", ")"#
    ))
    .unwrap_err();
    let [error] = errors.as_slice() else {
        panic!("{errors:?}");
    };
    assert_eq!(
        (error.id, error.span.line, error.span.col),
        ("syntax-child-request-place", 11, 3)
    );
    assert_eq!(
        error.message,
        "Declare the list resource `names` and its input list in the root component `App`. Pass the results to `Names` as a prop."
    );
    check(&format!(
        r#"{header}
{requests}
  view:
    Names(values=names)

component Names(values: string[]):
  view:
    text values.join(", ")"#
    ))
    .unwrap();
}
