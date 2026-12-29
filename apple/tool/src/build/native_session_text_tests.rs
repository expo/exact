//! Optional text sources in standalone and embedded hosts.

use super::{host_without, plan};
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
