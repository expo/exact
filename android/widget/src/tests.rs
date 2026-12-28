use super::*;

/// Every letter is half as wide as its size, and a line breaks at any letter.
struct Fixed;

impl Lines for Fixed {
    fn measure(&self, text: &str, style: &ResolvedStyle, width: f32, lines: u32) -> Metrics {
        let natural = text.len() as f32 * style.font_size / 2.;
        let count = (natural / width.max(1.)).ceil().max(1.);
        let count = if lines == 0 {
            count
        } else {
            count.min(lines as f32)
        };
        Metrics::new(natural.min(width), count * 20., 15.)
    }
}

const NOW: Moment = Moment {
    unix_ms: 1_700_000_000_000.,
    offset: 60.,
};

/// The items of a widget whose view is `view`, each as its fields.
fn drawn(view: &str, props: Option<&str>) -> Vec<Vec<String>> {
    let view = view.replace('\n', "\n    ");
    let source = format!("type Props = {{ title: string, at: number }}\nroutes nav:\n  home \"/\":\n    train \"/trains/:id\"\ncomponent App:\n  state snapshot_props = Props(title=\"Preview\", at=1700000300000)\n  view:\n    {view}\n");
    let plan = contract::compile(&source).unwrap().encode();
    let size = Viewport {
        width: 200.,
        height: 100.,
        font: 16.,
    };
    let fields = frame(&plan, props, None, size, NOW, Fixed).unwrap();
    fields.chunks(FIELDS).map(<[String]>::to_vec).collect()
}

/// The items that have a text, a picture or a background.
fn shown(items: &[Vec<String>]) -> Vec<&Vec<String>> {
    let shows = |item: &&Vec<String>| {
        !item[14].is_empty() || !item[10].is_empty() || item[4..6] != ["0", "0"]
    };
    items.iter().filter(shows).collect()
}

#[test]
fn the_saved_props_replace_the_preview() {
    let saved = r#"["{title:s,at:n,}",["Tea  now",1]]"#;
    for (props, title) in [(None, "Preview"), (Some(saved), "Tea now")] {
        let items = drawn("column\n  text snapshot_props.title", props);
        assert_eq!(shown(&items)[0][13..15], ["text", title]);
    }
}

/// An enum's default can be any member. A `string` takes what the menu offers.
#[test]
fn a_widget_draws_the_choices_of_its_copy() {
    let source = "type Choices = { rows: enum<\"one\", \"two\">, unit: string, city: string? }\ncomponent App:\n  state snapshot_configuration = Choices(rows=\"two\", unit=\"C\", city=none)\n  view:\n    text `${snapshot_configuration.rows} ${snapshot_configuration.unit} ${snapshot_configuration.city ?? \"none\"}`\n";
    let plan = contract::compile(source).unwrap().encode();
    let size = Viewport {
        width: 200.,
        height: 100.,
        font: 16.,
    };
    for (choices, text) in [
        (None, "two C none"),
        (Some(""), "two C none"),
        (Some("city\0oslo\0unit\0F\0rows\0one"), "one F oslo"),
        (Some("rows\0three\0gone\0x\0city"), "two C none"),
    ] {
        let fields = frame(&plan, None, choices, size, NOW, Fixed).unwrap();
        assert!(fields.iter().any(|field| field == text), "{choices:?}");
    }
}

#[test]
fn a_box_and_its_text_have_their_place_and_both_colours() {
    let items = drawn("column width=\"100%\" height=\"100%\" padding=10 border-radius=8 background-color=\"light-dark(#ffffff, #000000)\"\n  text \"Oslo\" font-size=20 font-weight=600 color=\"light-dark(#112233, #445566)\" font-variant-numeric=\"tabular-nums\" text-align=\"right\" line-clamp=2 line-height=\"30px\"", None);
    let shown = shown(&items);
    assert_eq!(shown[0][..6], ["0", "0", "220", "120", "-1", "-16777216"]);
    assert_eq!(shown[0][12], "8");
    let text = shown[1];
    assert_eq!(text[..2], ["10", "10"]);
    let colours = format!("{} {}", 0xff11_2233_u32 as i32, 0xff44_5566_u32 as i32);
    let style = ["20", "600", "0", "2", &colours, "2", "30", "0", "2"];
    assert_eq!(text[16..], style);
}

#[test]
fn a_text_without_a_size_takes_its_parents_or_the_persons() {
    let view = |size: &str| {
        format!("column{size}\n  text \"Oslo\"\n  time datetime=snapshot_props.at format=\"countdown\"\n  text \"Rome\" font-size=\"2em\"")
    };
    for (size, expected) in [
        ("", ["16", "16", "32"]),
        (" font-size=20", ["20", "20", "40"]),
    ] {
        let items = drawn(&view(size), None);
        let sizes: Vec<_> = shown(&items).iter().map(|item| &*item[16]).collect();
        assert_eq!(sizes, expected);
    }
}

#[test]
fn a_ticking_time_keeps_its_instant_and_another_is_text() {
    let items = drawn("column\n  time datetime=snapshot_props.at format=\"countdown\"\n  time datetime=snapshot_props.at format=\"timer\"\n  time datetime=snapshot_props.at format=\"date-medium\"", None);
    let times: Vec<_> = shown(&items)
        .iter()
        .map(|item| (&*item[13], &*item[15]))
        .collect();
    let at = "1700000300000";
    assert_eq!(times[..2], [("countdown", at), ("timer", at)]);
    assert_eq!(times[2].0, "text");
}

#[test]
fn a_link_has_its_route_and_its_name() {
    let items = drawn("column\n  link \"Train\" href=path(\"train\", \"7\") aria-label=\"Next train\"\n  image \"assets/a.png\" width=20 height=10 object-fit=\"cover\" aria-hidden=true", None);
    let link = items.iter().find(|item| !item[9].is_empty()).unwrap();
    assert_eq!(link[8..10], ["Next train", "/trains/7"]);
    let picture = items.iter().find(|item| !item[10].is_empty()).unwrap();
    assert_eq!(picture[2..4], ["20", "10"]);
    assert_eq!(
        (&*picture[6], &*picture[10], &*picture[11]),
        ("1", "assets/a.png", "3")
    );
}

/// What the app saves for `next`, which `value` declares.
fn saved(value: &str) -> Option<String> {
    let source = format!("type Props = {{ title: string, at: number }}\ntype Entry = {{ date: number, props: Props }}\ncomponent App:\n  state title = \"Oslo\"\n  {value}\n  view:\n    text title\n");
    let plan = contract::compile(&source).unwrap().encode();
    let input =
        PlanInput::decode_product::<{ exact_plan::table_id::ALL_MASK }, false>(&plan).unwrap();
    let host = HostInputs {
        viewport: Viewport {
            width: 200.,
            height: 100.,
            font: 16.,
        },
        platform: Box::new(Platform(Fixed)),
        column: StyleColumn::Web,
    };
    let mut engine = Frame::product(input, 1, host, exact_core_link::ANDROID_STYLES).unwrap();
    engine.open("/").unwrap();
    assert!(engine.answered_value("other").is_none());
    let (ty, value) = engine.answered_value("next").unwrap();
    exact_plan_observe::save_entries(engine.plan(), ty, value)
}

#[test]
fn the_widget_draws_what_the_app_saved_in_the_order_of_the_dates() {
    let entry =
        |date: usize, title: &str| format!("Entry(date={date}, props=Props(title={title}, at=1))");
    let text = saved(&format!(
        "derive next = [{}, {}]",
        entry(20, "\"Late\""),
        entry(3, "title")
    ))
    .unwrap();
    let lines: Vec<_> = text
        .lines()
        .map(|line| line.split_once(' ').unwrap())
        .collect();
    assert_eq!([lines[0].0, lines[1].0], ["3", "20"]);
    let items = drawn("column\n  text snapshot_props.title", Some(lines[0].1));
    assert_eq!(shown(&items)[0][14], "Oslo");
    assert_eq!(saved("state next: Entry[] = []").as_deref(), Some(""));
    let many = |count| {
        (0..count)
            .map(|date| entry(date, "title"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(
        saved(&format!("derive next = [{}]", many(100)))
            .unwrap()
            .lines()
            .count(),
        100
    );
    assert_eq!(saved(&format!("derive next = [{}]", many(101))), None);
}
