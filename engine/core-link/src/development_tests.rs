use super::*;
use crate::style::{theme_batch, THEME_BUILDS};
use exact_core::layout_seam::Constraints;
use exact_kernel_style::style::theme;

fn plan(ink: &str) -> Plan {
    let source = r##"theme
  brand="#124578"
component App:
  state selected = false
  view:
    column background-color="brand" align-items="center":
      text "A" color=(selected ? "brand" : "#333333")
      text "B" color=(selected ? "#555555" : "brand")
"##;
    contract::compile(&source.replace("#124578", ink)).unwrap()
}

#[test]
fn admission_builds_the_theme_once_and_releases_it_between_plans() {
    for (ink, packed) in [("#124578", 0x124578ff), ("#924701", 0x924701ff)] {
        let p = plan(ink);
        for links in [
            dynamic(StyleColumn::Ios),
            development(&p, StyleColumn::Ios, false),
        ] {
            THEME_BUILDS.set(0);
            let admitted = exact_core_plan::Admitted::<true, { u32::MAX }>::new(&p, links).unwrap();
            assert_eq!(THEME_BUILDS.get(), 1);
            assert!(!theme::bound());
            THEME_BUILDS.set(0);
            let session = admitted
                .boot(1, Constraints::new(320 * 64, 640 * 64), "/", 0.)
                .unwrap();
            let scene = session.reader();
            assert_eq!(scene.node_at(2).unwrap().layout.unwrap().color, packed);
            assert_eq!(THEME_BUILDS.get(), 1);
            assert!(!theme::bound());
        }
    }
    let plain =
        contract::compile("component App\n  view\n    text \"A\" color=\"#111111\"\n").unwrap();
    THEME_BUILDS.set(0);
    dynamic(StyleColumn::Ios).admit(&plain).unwrap();
    assert_eq!(THEME_BUILDS.get(), 0);
    let themed = plan("#124578");
    for check in [
        (|p| crate::emit_appkit(p, false, false, true, false).map(drop))
            as fn(&Plan) -> Result<(), String>,
        |p| crate::emit_uikit(p, false, false, true, false).map(drop),
        |p| crate::admit_appkit(p, false, true, false),
    ] {
        THEME_BUILDS.set(0);
        check(&themed).unwrap();
        assert_eq!(THEME_BUILDS.get(), 1);
    }
}

#[test]
fn nested_parses_see_their_own_colours_and_restore_the_enclosing_table() {
    let (a, b) = (plan("#112233"), plan("#334455"));
    let read = |p: &Plan| {
        let _scope = theme_batch::bind(p);
        theme::declared("brand").unwrap()
    };
    let _outer = theme::declarations([("brand", "#778899", false)]);
    THEME_BUILDS.set(0);
    theme_batch::run(&a, &mut || {
        assert_eq!(&*read(&a), "#112233ff");
        assert_eq!(&*read(&b), "#334455ff");
        theme_batch::run(&b, &mut || assert_eq!(&*read(&b), "#334455ff"));
        assert_eq!(&*read(&a), "#112233ff");
        assert_eq!(&*theme::declared("brand").unwrap(), "#778899");
    });
    assert_eq!(THEME_BUILDS.get(), 3);
    assert_eq!(&*read(&a), "#112233ff");
    assert_eq!(THEME_BUILDS.get(), 4);
}

/// Compare every style metric and every scale name, including lengths inside calculations.
#[test]
fn development_reads_every_named_value_as_a_release_does() {
    use crate::{native::product_styles, AdmissionHost};
    use exact_kernel_style::generated::{MetricKind, METRICS};
    use exact_kernel_style::{style::scale, StyleId};
    use exact_plan::{builder::PlanBuilder, BindingKind, BindingsRow, Code, Value};

    let plan = PlanBuilder::new(0, 0).finish().unwrap();
    let names: Vec<_> = METRICS
        .iter()
        .filter(|metric| metric.kind == MetricKind::Style)
        .map(|metric| (format!("-exact-{}", metric.name), false))
        .chain(scale::names().map(|name| (name.to_owned(), true)))
        .chain(scale::names().map(|name| (format!("calc({name} + 1px)"), true)))
        .collect();
    for host in [AdmissionHost::UIKit, AdmissionHost::AppKit] {
        let mac = host == AdmissionHost::AppKit;
        let release = product_styles(false, true, host).styles.unwrap();
        let development = [
            ("archive", apple_development(mac, false)),
            ("archive with images", apple_development(mac, true)),
            ("shared host", apple_window(mac, false)),
            ("shared host with images", apple_window(mac, true)),
        ];
        let mut read = 0;
        for (name, written) in &names {
            for id in StyleId::ALL {
                let row = BindingsRow {
                    kind: BindingKind::Style,
                    id: id as u16,
                    expr: Code { offset: 0, len: 0 },
                    written: *written,
                };
                let value = Value::str(name);
                // `metric` reads a fixed value first, `parse` alone a chosen one.
                let of = |styles: &StyleUnit| {
                    let metric = styles.metric.unwrap();
                    let fixed = metric(&plan, &row, &value, StyleColumn::Web);
                    (fixed, (styles.parse)(&plan, &row, &value))
                };
                let (fixed, chosen) = of(release);
                read += usize::from(fixed.is_some());
                // A release refuses a chosen name of the scale. Development gives it the same
                // length as a fixed one.
                let chosen = chosen.or_else(|| fixed.clone().filter(|_| *written));
                for (kind, links) in &development {
                    let shown = of(links.styles.unwrap());
                    assert_eq!(shown.0, fixed, "mac={mac} {kind} fixed {name} {id:?}");
                    if chosen.is_some() {
                        assert_eq!(shown.1, chosen, "mac={mac} {kind} chosen {name} {id:?}");
                    }
                }
            }
        }
        assert!(read > names.len(), "mac={mac} read {read} values");
    }
}
