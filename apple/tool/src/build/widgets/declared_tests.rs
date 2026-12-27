use super::*;

#[test]
fn each_entry_becomes_a_widget_of_the_bundle() {
    let row = |kind: String| {
        json!({"kind": kind, "component": "Card", "props": "Props", "refresh": "card",
            "families": ["systemSmall", "accessoryRectangular"], "preview": {}})
    };
    let mut rows: Vec<_> = (1..12).map(|i| row(format!("card-{i}"))).collect();
    rows[0]["title"] = r#"Say "hi" \(now)"#.into();
    let manifest = contract::Manifest {
        json: json!({"widgets": rows}),
        ..Default::default()
    };
    let widgets = manifest.widgets().unwrap();
    let swift = bundle(&widgets.iter().collect::<Vec<_>>(), &[], "");
    for part in [
        r#"StaticConfiguration(kind: "card-1", provider: WidgetProvider(kind: "card-1"))"#,
        r#".declared("Say \"hi\" \\(now)", "Card 1", [.systemSmall, .accessoryRectangular])"#,
        r#".declared("Card 11", "Card 11", "#,
        "private struct Group1: WidgetBundle {\n  var body: some Widget {\n    Widget10()\n  }\n}\n",
        "@main struct ExactWidgets: WidgetBundle {\n  var body: some Widget {\n    Group0().body\n    Group1().body\n  }\n}\n",
    ] {
        assert!(swift.contains(part), "{part}\n{swift}");
    }
}

/// iOS keeps a person's choice under the generated names.
#[test]
fn the_names_of_the_choices_come_from_the_kind_and_the_parameter_alone() {
    let row = |kind: &str| {
        let values = json!([{"value": "a b", "title": "A"}, {"value": "a_b", "title": "\"B\""}]);
        json!({"kind": kind, "component": "Card", "props": "Props", "refresh": "card",
            "families": ["systemSmall"], "preview": {}, "configuration": {"title": "Card",
                "parameters": [{"name": "size", "type": "enum", "title": "Size",
                    "default": "a_b", "values": values}]}})
    };
    let read = |rows: [Value; 2]| {
        let manifest = contract::Manifest {
            json: json!({"widgets": rows}),
            ..Default::default()
        };
        let widgets = manifest.widgets().unwrap();
        widgets
            .iter()
            .map(|widget| choices::swift(widget, widget.configuration.as_ref().unwrap(), &[]))
            .collect::<Vec<_>>()
    };
    let swift = read([row("plan-card"), row("plan_card")]);
    let mut other = read([row("plan_card"), row("plan-card")]);
    other.reverse();
    assert_eq!(swift, other);
    let dash = "\
@available(iOS 17.0, *)
enum Choice_plan_2dcard_size: String, AppEnum {
  case va_20b = \"a b\"
  case va_5fb = \"a_b\"
  static let typeDisplayRepresentation: TypeDisplayRepresentation = \"Size\"
  static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [
    .va_20b: \"A\",
    .va_5fb: \"\\\"B\\\"\",
  ]
}
@available(iOS 17.0, *)
struct Choices_plan_2dcard: WidgetConfigurationIntent, WidgetChoices {
  static let title: LocalizedStringResource = \"Card\"
  static let description = IntentDescription(\"Card\")
  @Parameter(title: \"Size\", default: .va_5fb) var choice_size: Choice_plan_2dcard_size?
  var choices: [(String, String?)] { [
    (\"size\", (choice_size ?? .va_5fb).rawValue),
  ] }
}
";
    assert_eq!(swift[0], dash);
    assert!(
        swift[1].contains("struct Choices_plan_5fcard:"),
        "{}",
        swift[1]
    );
}

/// The rows of a kind with a parent follow the row that the person chose for that parent.
#[test]
fn a_kind_of_rows_is_listed_within_the_chosen_one_in_each_widget() {
    let row = |kind: &str, rows: &[(&str, &str)]| {
        let rows = rows.iter().map(|(name, entity)| {
            json!({"name": name, "type": "entity", "title": "Row", "entity": entity})
        });
        json!({"kind": kind, "component": "Card", "props": "Props", "refresh": "card",
            "families": ["systemSmall"], "preview": {},
            "configuration": {"title": "Card", "parameters": rows.collect::<Vec<_>>()}})
    };
    let manifest = contract::Manifest {
        json: json!({
            "intents": {"entities": {
                "country": {"title": "Country", "rows": "countries"},
                "city": {"title": "City", "rows": "cities", "within": "country"}}},
            "widgets": [
                row("now", &[("land", "country"), ("city", "city")]),
                row("later", &[("place", "city")]),
                row("week", &[("country", "country"), ("city", "city")])]
        }),
        ..Default::default()
    };
    let widgets = manifest.widgets().unwrap();
    let kinds = manifest.entity_kinds(&widgets).unwrap();
    let swift = bundle(&widgets.iter().collect::<Vec<_>>(), &kinds, "");
    for part in [
        "\
struct Rows_city: EntityStringQuery {
  @IntentParameterDependency<Choices_now>(\\.$choice_land) var parent0
  @IntentParameterDependency<Choices_week>(\\.$choice_country) var parent1
  private var parent: String? { parent0?.choice_land.id ?? parent1?.choice_country.id }
",
        "\
struct Rows_country: EntityStringQuery {
  private var parent: String? { nil }
",
        "  @Parameter(title: \"Row\") var choice_city: Row_city?\n",
        "    (\"city\", Row_city.kept(choice_city?.id, within: choice_land?.id)),\n",
        "    (\"place\", choice_place?.id),\n",
    ] {
        assert!(swift.contains(part), "{part}\n{swift}");
    }
}

/// Each view that the check admits, with what the extension draws of it.
const CARD: &str = r##"component Card
  inject
    snapshot_configuration: Choices
  props
    title: string
  view
    with style(color="light-dark(#112233, #445566)")
      column width="100%" height="100%" padding=8 gap=2 border="2px solid red" background-color="light-dark(white, black)" position="relative"
        view position="absolute" right=0 top=0 width=10 height=10 border-radius=5 background-color="#0000ff"
        text title role="heading" aria-level=2
        text "Seen" font-size=20 font-weight=700 title="A tooltip" color="-exact-secondary-label"
        text "Gone" display="none"
        text "Decoration" aria-hidden=true font-size=10 line-height=12px
        text "One two three four five six" width=60 font-size=10 line-height=12px
        row width=0
          text "One two" font-size=10 line-height=12px
        link "Open" href="/kettles/1?from=widget" font-size=10 line-height=12px
        row gap=4
          image "symbol:sf/train" width=20 height=10 color="#ff0000"
          image "assets/kettle.png" width=20 height=10 object-fit="cover" alt="A kettle"
          progress value=3 max=4 width=40
        if snapshot_configuration.note != "off"
          text snapshot_configuration.note font-size=10 line-height=12px
type Choices = { note: enum<"off", "°C"> }
type CardProps = { title: string }
type Fast = { left: number, note: string? }
component FastActivity
  props
    left: number
    note: string?
  view
    view slot="lockScreen" data-privacy="public" background-color="#102030"
      row gap=4
        text (note ?? "none") font-size=10 line-height=12px
        progress value=left max=4 width=40
    view slot="compactLeading"
      image "symbol:sf/flame" width=16 height=16
    view slot="compactTrailing"
      link `${left} h` href="/fast" font-size=10 line-height=12px
    view slot="minimal"
      text "m"
    view slot="expanded"
      view slot="leading"
        text "l"
      view slot="trailing"
        text "t"
      view slot="center"
        text "c"
      view slot="bottom" data-privacy="public" background-color="#405060"
        text "b" font-size=10 line-height=12px
component App
  view
    text "App"
"##;

fn card() -> (tempfile::TempDir, Entries) {
    let app = tempfile::tempdir().unwrap();
    let manifest = json!({
        "app": {"id": "example.card", "name": "Card"},
        "widgets": [{"kind": "card", "families": ["systemSmall"], "component": "Card",
            "props": "CardProps", "refresh": "card", "preview": {"title": "Kettle"},
            "configuration": {"title": "Card", "parameters": [{"name": "note", "type": "enum",
                "title": "Note", "values": [{"value": "off", "title": "None"},
                    {"value": "°C", "title": "Unit"}]}]}}],
        "live_activities": [{"kind": "fast", "component": "FastActivity", "state": "Fast",
            "preview": {"left": 3, "note": null}}]
    });
    fs::write(app.path().join("app.contract"), CARD).unwrap();
    fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
    let manifest = contract::Manifest::read(app.path()).unwrap();
    let entries = entries(app.path(), &manifest).unwrap_or_else(|e| panic!("{e}"));
    (app, entries)
}

/// An update brings nothing of a widget (LLP 1126.000 D13).
#[test]
fn a_widget_has_another_digest_when_an_update_would_leave_it_behind() {
    let digest = |edit: (&str, &str)| {
        let app = tempfile::tempdir().unwrap();
        let contract = r#"type Props = { title: string }
type Entry = { date: number, props: Props }
type Time = { epochAtZero: number }
type Pot = { id: string, title: string }
type Choice = { pot: string? }
component App
  resource clock = exactTime() as shape Time
  resource other = exactTime() as shape Time
  derive card = [Entry(date=clock.epochAtZero, props=Props(title="Tea"))]
  derive pots = clock.epochAtZero > 0 ? [Pot(id="1", title="Red pot")] : []
  view
    text `Kettle ${other.epochAtZero}`
component Card
  inject
    snapshot_configuration: Choice
  props
    title: string
  view
    column
      text title font-size=20
      text (snapshot_configuration.pot ?? "Any pot")
"#;
        let manifest = json!({
            "app": {"id": "example.card", "name": "Card"},
            "widgets": [{"kind": "card", "title": "Tea", "families": ["systemSmall"],
                "component": "Card", "props": "Props", "refresh": "card",
                "preview": {"title": "Tea"}, "configuration": {"title": "Card", "parameters": [
                    {"name": "pot", "type": "entity", "title": "Pot", "entity": "pot"}]}}],
            "intents": {"entities": {"pot": {"title": "Pot", "rows": "pots"},
                "cup": {"title": "Cup"}}}
        });
        for (name, text) in [
            ("app.contract", contract.to_owned()),
            ("app.json", manifest.to_string()),
        ] {
            fs::write(app.path().join(name), text.replace(edit.0, edit.1)).unwrap();
        }
        let manifest = contract::Manifest::read(app.path()).unwrap();
        let plan = contract::compile_path(&app.path().join("app.contract")).unwrap();
        let digests = digests(app.path(), &manifest, &plan).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(digests.len(), 1);
        digests[0].clone()
    };
    let installed = digest(("", ""));
    assert!(
        installed.starts_with("host.ios.v1.widget:card#"),
        "{installed}"
    );
    for edit in [
        // What only the app shows, and a value that the app computes.
        ("`Kettle ", "`The kettle is on "),
        ("props=Props(title=\"Tea\")", "props=Props(title=\"Milk\")"),
        ("Red pot", "Blue pot"),
        // A kind that the widget does not offer.
        (r#"{"title":"Cup"}"#, r#"{"title":"Mug"}"#),
    ] {
        assert_eq!(digest(edit), installed, "{edit:?}");
    }
    for edit in [
        ("font-size=20", "font-size=24"),
        ("text title", "text `${title}!`"),
        (r#""title":"Tea""#, r#""title":"Milk""#),
        ("date=clock.", "date=other."),
        ("pots = clock.", "pots = other."),
        (
            r#""rows":"pots","title":"Pot""#,
            r#""rows":"pots","title":"Kettle""#,
        ),
    ] {
        assert_ne!(digest(edit), installed, "{edit:?}");
    }
}

#[test]
fn a_session_opens_the_packaged_plan() {
    let (_app, entries) = card();
    for entry in ["card", "fast"].map(|kind| &entries[kind]) {
        assert!(exact_plan::Plan::decode(&entry.plan.encode()).is_err());
        exact_plan::Plan::decode(&plan(entry)).unwrap();
    }
}

/// A locked phone hides each placement that does not say `data-privacy="public"`.
#[test]
fn the_extension_knows_the_shape_and_the_public_placements_of_an_activity() {
    let (_app, entries) = card();
    let table = activities(&entries);
    let shape = contract::snapshot::shape_digest(&entries["fast"].plan);
    assert!(table.contains(&shape), "{table}");
    let shown = "shown: [true, false, false, false, false, false, false, true]";
    assert!(table.contains(shown), "{table}");
    assert!(bundle(&[], &[], &table).contains("some Widget {\n    ActivityWidget()\n  }"));
}

#[cfg(target_os = "macos")]
const PROBE: &str = r##"
import UIKit
@main struct Probe {
  static func main() {
    draw("card", nil, nil)
    draw("card", nil, nil, "note\0°C")
    for place in [0, 1, 2, 7] { draw("fast", #"{"note":"Eat","left":1}"#, place) }
    draw("fast", #"{"left":1}"#, 0)
  }
  static func draw(_ kind: String, _ props: String?, _ place: Int?, _ choices: String = "") {
    do {
      let plan = try Data(contentsOf: URL(fileURLWithPath: "\(plans)/\(kind).plan"))
      let size = CGSize(width: 140, height: 200)
      print("\(kind) \(place ?? 0)")
      for item in try widgetFrame(
        plan: plan, props: props, choices: choices, size: size, body: 17, date: Date(), place: place)
      {
        let frame = item.frame
        var line = "\(Int(frame.minX)),\(Int(frame.minY)) \(Int(frame.width))x\(Int(frame.height))"
        if let paint = item.paint {
          line += " ground \(String(paint.background_light, radix: 16)) border \(paint.top)"
        }
        if let text = item.paragraph {
          let font = text.font
          let light = String(text.colour?.light ?? 0, radix: 16)
          line += " \(text.text) \(Int(font.size))/\(font.weight) \(light)"
        }
        if let link = item.link { line += " opens \(link)" }
        if let picture = item.picture {
          let light = String(picture.style?.light ?? 0, radix: 16)
          line += " \(picture.symbol ? "symbol" : "picture") \(picture.source) \(light)"
          line += " fit \(picture.style?.fit ?? 0) '\(item.name)'"
        }
        if let progress = item.progress { line += " done \(progress)" }
        print(line + (item.heading ? " heading" : "") + (item.hidden ? " hidden" : ""))
      }
    } catch {
      print("error: \(error)")
    }
  }
}
"##;

#[cfg(target_os = "macos")]
#[test]
#[ignore = "daily: compiles the extension's Swift and lays a widget out on an iOS simulator"]
fn the_extension_lays_out_what_the_check_admits() {
    let (app, entries) = card();
    let work = app.path().join("out");
    let sdk = crate::run(
        "xcrun",
        &strings(&["--sdk", "iphonesimulator", "--show-sdk-path"]),
    )
    .unwrap();
    let triple = "arm64-apple-ios17.0-simulator";
    let mut args = module(&work, &entries, &[], "iphonesimulator", sdk.trim(), triple).unwrap();
    // The probe starts instead of the extension.
    let declared = work.join("Declared.swift");
    let swift = fs::read_to_string(&declared).unwrap();
    fs::write(&declared, swift.replace("@main ", "")).unwrap();
    for (kind, entry) in &entries {
        fs::write(work.join(format!("{kind}.plan")), plan(entry)).unwrap();
    }
    let main = work.join("Probe.swift");
    fs::write(&main, format!("{PROBE}let plans = {work:?}\n")).unwrap();
    let probe = work.join("Probe");
    args.push(main.display().to_string());
    args.push(session(true, true).unwrap().display().to_string());
    args.extend(strings(&["-emit-executable", "-o"]));
    args.push(probe.display().to_string());
    crate::run_swift(&args, &work).unwrap();
    let simulator = crate::simulator::Simulator::named_for_automation("widgets").unwrap();
    let output = simulator.run_probe(&probe).unwrap();
    let drawn = String::from_utf8_lossy(&output.stdout);
    let expected = "\
card 0
0,0 160x220 ground ffffffff border 2.0
10,10 140x28 Kettle 22/400 112233ff heading
10,40 140x23 Seen 20/700 3c3c4399
10,65 140x12 Decoration 10/0 112233ff hidden
10,79 60x36 One two three four five six 10/0 112233ff
10,117 0x24
10,117 20x24 One two 10/0 112233ff
10,143 140x12 opens exact3:///kettles/1?from=widget
10,143 140x12 Open 10/0 112233ff
148,2 10x10 ground ffff border 0.0
10,157 140x17
34,157 20x10 picture assets/kettle.png 0 fit 3 'A kettle'
58,157 40x17 done 0.75
10,157 20x10 symbol train ff0000ff fit 0 ''
card 0
0,0 160x220 ground ffffffff border 2.0
10,10 140x28 Kettle 22/400 112233ff heading
10,40 140x23 Seen 20/700 3c3c4399
10,65 140x12 Decoration 10/0 112233ff hidden
10,79 60x36 One two three four five six 10/0 112233ff
10,117 0x24
10,117 20x24 One two 10/0 112233ff
10,143 140x12 opens exact3:///kettles/1?from=widget
10,143 140x12 Open 10/0 112233ff
10,176 140x12 °C 10/0 112233ff
148,2 10x10 ground ffff border 0.0
10,157 140x17
34,157 20x10 picture assets/kettle.png 0 fit 3 'A kettle'
58,157 40x17 done 0.75
10,157 20x10 symbol train ff0000ff fit 0 ''
fast 0
0,0 140x17 ground 102030ff border 0.0
0,0 140x17
0,0 16x17 Eat 10/0 0
20,0 40x17 done 0.25
fast 1
0,0 16x16
0,0 16x16 symbol flame 0 fit 0 ''
fast 2
0,0 14x12
0,0 14x12 opens exact3:///fast
0,0 14x12 1 h 10/0 88ffff
fast 7
0,0 140x12 ground 405060ff border 0.0
0,0 140x12 b 10/0 0
fast 0
error: the state has another shape
";
    assert_eq!(drawn, expected, "{output:?}");
}
