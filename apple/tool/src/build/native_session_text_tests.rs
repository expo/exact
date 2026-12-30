//! Optional text sources in standalone and embedded hosts.

use super::{host_without, plan, refusals};
use crate::build::swift_link::text_sources;

#[test]
fn only_grouped_sections_link_the_table_fonts() {
    for (view, linked) in [
        (r#"text "Heading" font-weight=600"#, false),
        (
            r#"list listStyle="inset-grouped" height=300:
      section:
        header:
          text "Heading"
        row:
          text "Row""#,
            true,
        ),
    ] {
        let plan = plan(view);
        let mut sources = Vec::new();
        text_sources(&mut sources, true, true, &plan, None);
        let embedded = host_without("").emit(&plan).unwrap();
        if linked {
            assert!(host_without("typography").emit(&plan).is_err());
            assert!(embedded
                .required_sources
                .iter()
                .any(|p| p.ends_with("TextSizeCategory.swift")));
        }
        assert_eq!(
            embedded.required_cfgs.contains(&"exact_grouped_labels"),
            linked
        );
        for files in [sources, embedded.required_sources] {
            assert_eq!(
                files.iter().any(|p| p.ends_with("GroupedLabel.swift")),
                linked,
                "{view}"
            );
        }
    }
}

#[test]
fn only_a_plan_with_room_between_lines_links_it() {
    for (height, linked) in [("1.5", false), ("\"-exact-gap(4px)\"", true)] {
        let plan = plan(&format!("text \"One\" line-height={height}"));
        let mut sources = Vec::new();
        text_sources(&mut sources, true, true, &plan, None);
        for files in [
            sources,
            host_without("").emit(&plan).unwrap().required_sources,
        ] {
            let room = files.iter().any(|path| path.ends_with("LineRoom.swift"));
            assert_eq!(room, linked, "{height}: {files:?}");
        }
    }
}

#[test]
fn only_a_plan_with_type_options_links_them() {
    for (style, options, variants) in [
        ("font-variant-numeric=\"tabular-nums\"", false, false),
        ("font-variant-caps=\"small-caps\"", true, false),
        ("-exact-allows-tightening=\"true\"", true, false),
        ("-exact-symbol-variant=\"fill\"", false, true),
    ] {
        let swift = host_without("")
            .emit(&plan(&format!("text \"One\" {style}")))
            .unwrap()
            .swift;
        assert_eq!(
            swift.contains("kLowerCaseSmallCapsSelector"),
            options,
            "{style}"
        );
        assert_eq!(
            swift.contains("name.hasSuffix(\"+fill\")"),
            variants,
            "{style}"
        );
    }
}

#[test]
fn embedded_writing_mode_links_the_column_presenter() {
    let paragraph = plan(r#"text "今日" writing-mode="vertical-rl" height=130"#);
    assert!(refusals(host_without("typography"), &paragraph)
        .iter()
        .any(|(method, _)| method == "typography"));
    for host in [host_without(""), host_without("").title_sizing()] {
        let files = host.emit(&paragraph).unwrap().required_sources;
        for name in ["VerticalText", "UIKitColumns", "FittingWidth"] {
            let file = format!("{name}.swift");
            let count = files.iter().filter(|p| p.ends_with(&file)).count();
            assert_eq!(count, 1, "{file}");
        }
    }
}

#[test]
fn embedded_vertical_selection_links_the_reader_but_decoration_is_refused() {
    let reader = plan(r#"text "今日" writing-mode="vertical-rl" user-select="text""#);
    let files = host_without("").emit(&reader).unwrap().required_sources;
    for name in [
        "ColumnReader.swift",
        "ColumnSelection.swift",
        "SelectableParagraph.swift",
    ] {
        assert!(files.iter().any(|p| p.ends_with(name)), "{name}");
    }
    let decorated = plan(r#"text "今日" writing-mode="vertical-rl" text-decoration="underline""#);
    let message = host_without("").emit(&decorated).err().unwrap().to_string();
    assert!(
        message.contains("text-decoration") && message.contains("Remove"),
        "{message}"
    );
}

#[test]
fn embedded_vertical_menu() {
    let source = include_str!("../../tests/fields/paragraph.contract")
        .replace("text passage", r#"text passage writing-mode="vertical-rl""#);
    let files = host_without("")
        .emit(&contract::compile(&source).unwrap())
        .unwrap()
        .required_sources;
    for name in ["ParagraphMenu.swift", "ActionButtons.swift"] {
        assert_eq!(
            files.iter().filter(|p| p.ends_with(name)).count(),
            1,
            "{name}"
        );
    }
}
