//! What a map and its children need of a host, and what they refuse.
use super::*;

#[test]
fn maps_selects_a_typed_view_and_refuses_hosts_without_a_provider() {
    let app = App::new("maps");
    app.write(
        "app.json",
        r#"{"app":{"id":"example.places","name":"Places"},"packages":["@exact/maps"]}"#,
    );
    let source = r#"use Map, MapCenter, MapRegion from "@exact/maps"

component App:
  state north = 0
  action moved(region: MapRegion):
    north = region.bounds.north
  view:
    column:
      map center=MapCenter(latitude=37.78, longitude=-122.42) zoom=12 width="100%" height=320 onregionchange=moved
      text `North: ${north}`
"#;
    app.write("app.contract", source);
    let build = |target| {
        app.run(&[
            "app.contract",
            "--target",
            target,
            "--json",
            "-o",
            "out.plan",
        ])
    };
    for target in ["ios", "macos"] {
        diagnostics(&build(target), 0);
    }
    let file = app.0.join("out.plan");
    let mut plan = exact_plan::Plan::decode(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        contract::reached_module_slices(&plan),
        [("@exact/maps".into(), "core".into())]
    );
    // An app without points carries none of their records.
    assert!(plan
        .strings
        .iter()
        .all(|s| !s.contains("MapPoints") && !s.contains("MapFilter")));
    contract::check_plan_target(&plan, "ios", None, &file).unwrap();
    for target in ["linux", "windows", "tvos"] {
        let saved = contract::check_plan_target(&plan, target, None, &file).unwrap_err();
        assert_eq!(saved[0].id, "contract-module-target-unsupported");
        let errors = diagnostics(&build(target), 1);
        assert!(
            errors
                .iter()
                .any(|e| e["id"] == "contract-module-target-unsupported"
                    && e["message"]
                        .as_str()
                        .is_some_and(|m| m.contains("@exact/maps") && m.contains(target))),
            "{errors:?}"
        );
    }
    let layers = source.replace(
        "onregionchange=moved",
        r#"onregionchange=moved:
        map-marker id="a" coordinate=MapCenter(latitude=10, longitude=20) label="$249"
        if north > 0:
          map-marker id="b" coordinate=MapCenter(latitude=10, longitude=21) label="$250""#,
    );
    app.write("app.contract", &layers);
    for target in ["android", "web"] {
        let said = String::from_utf8(build(target).stdout).unwrap();
        assert!(said.contains("styleUrl"), "{target}: {said}");
    }
    app.write("app.json", r#"{"app":{"id":"example.places","name":"Places"},"packages":["@exact/maps"],"config":{"@exact/maps":{"styleUrl":"/style.json"}}}"#);
    for target in ["ios", "macos", "android", "web"] {
        diagnostics(&build(target), 0);
    }
    let placed = exact_plan::Plan::decode(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(placed.views.len(), 1);
    use exact_module_schema::{local, Target};
    let inspect = |plan, target| local::inspect(&app.0, plan, target).unwrap();
    let web = inspect(&placed, Target::Web);
    assert_eq!(web.surface.entries.first().unwrap().provider, "maplibre");
    let camera = inspect(&plan, Target::Ios);
    let full = inspect(&placed, Target::Ios);
    assert_eq!(full.surface.entries.first().unwrap().provider, "mapkit");
    assert!(camera.check(&full).is_err());
    full.check(&camera).unwrap();
    let bare_web = inspect(&plan, Target::Web);
    let preview = layers.replace("component App:", "component Preview:");
    let with_preview = |body| {
        app.write("app.contract", &format!("{source}{body}\n{preview}"));
        diagnostics(&build("web"), 0);
        exact_plan::Plan::decode(&fs::read(&file).unwrap()).unwrap()
    };
    let unused = with_preview("      if false:\n        Preview()\n");
    assert_eq!(inspect(&unused, Target::Ios), camera);
    assert_eq!(inspect(&unused, Target::Web), bare_web);
    assert_ne!(bare_web.surface, web.surface);
    assert_ne!(bare_web.implementations, web.implementations);
    let used = with_preview("      Preview()\n");
    assert_eq!(inspect(&used, Target::Web), web);
    plan.views[0].extension = plan.views[0].tag;
    let stale = contract::check_plan_target(&plan, "ios", None, &file).unwrap_err();
    assert_eq!(stale[0].id, "contract-use-standard-unavailable");
    for invalid in [
        layers.replace("map-marker", "map-circle"),
        layers.replace("zoom=12", "zoom=12 markers=[]"),
        layers.replace("coordinate=", "typo="),
        layers.replace("label=\"$249\"", "label=249"),
        source.replace("zoom=12", ""),
        source.replace("zoom=12", "zoom=\"near\""),
        source
            .replace("MapRegion):", "number):")
            .replace("region.bounds.north", "region"),
    ] {
        app.write("app.contract", &invalid);
        diagnostics(&build("ios"), 1);
    }
}

#[test]
fn a_loop_and_its_conditions_give_a_map_their_children() {
    let app = App::new("map-loop");
    let manifest = r#"{"app":{"id":"example.shops","name":"Shops"},"packages":["@exact/maps"],"config":{"@exact/maps":{"styleUrl":"/style.json"}}}"#;
    app.write("app.json", manifest);
    fs::create_dir_all(app.0.join("assets")).unwrap();
    for name in ["pin.png", "pin-on.png"] {
        app.write(&format!("assets/{name}"), "picture");
    }
    let source = r##"use Map, MapCenter, MapMarker from "@exact/maps"
type Shop = { id: string, name: string, at: MapCenter, near: MapCenter[], open: bool, picture: string? }
fn map(n: number) -> number = n
component App:
  state shops: Shop[] = []
  state chosen = ""
  state old: MapMarker[] = []
  action choose(id: string):
    chosen = id
    old = [MapMarker(id="old", coordinate=MapCenter(latitude=1, longitude=2), label="Old")]
  view:
    column:
      map center=MapCenter(latitude=1, longitude=2) zoom=12 width=300 height=320 markerpress=choose:
        map-marker id="home" coordinate=MapCenter(latitude=1, longitude=2) label="Home"
        for shop, index in shops key=shop.id:
          if shop.open:
            map-marker coordinate=shop.at label=`${index + map(1)}` title=shop.name image=(shop.id == chosen ? "assets/pin-on.png" : "assets/pin.png") anchor="bottom"
          else:
            map-marker coordinate=shop.at label=shop.name image=shop.picture
          for near in shop.near key=`${shop.id}-${near.latitude}`:
            map-polyline coordinates=[shop.at, near] color="#d42e12" width=4 zIndex=1
      map center=MapCenter(latitude=1, longitude=2) zoom=12 width=300 height=320 markers=old
"##;
    let path = app.0.join("app.contract");
    let refusal = |source: &str, target: &str| {
        app.write("app.contract", source);
        let mut session = contract::CompileSession::default();
        let checked = session.check_target(&path, Some(target), &mut Default::default());
        let checked = checked.and_then(|app| {
            let contract::PortCompiled::Ordinary(plan, map) = app else {
                unreachable!("the app has no port");
            };
            contract::check_plan_target(&plan, target, Some(&map), &path)
        });
        checked.map_or_else(|errors| errors[0].to_string(), |()| String::new())
    };
    for target in ["ios", "macos", "android", "web"] {
        assert_eq!(refusal(source, target), "", "{target}");
    }
    for (from, to, says) in [
        ("assets/pin.png", "assets/pun.png", "not a file of the app"),
        (
            "assets/pin.png",
            "https://example.com/pin.png",
            "not a file of the app",
        ),
        ("assets/pin.png", "symbol:heart", "symbol:sf/"),
        (r#"anchor="bottom""#, r#"anchor="top""#, "anchor"),
        ("image=shop.picture", "image=index", "image"),
        ("key=shop.id", "key=shop.at", "id"),
        (
            "        for shop, index",
            "        text \"No\"\n        for shop, index",
            "under map",
        ),
        (
            "zoom=12 width=300 height=320 markers=old",
            "zoom=12 mapType=\"mute\" markers=old",
            "mapType",
        ),
    ] {
        let wrong = source.replacen(from, to, 1);
        assert_ne!(wrong, source, "{from}");
        let message = refusal(&wrong, "ios");
        assert!(message.contains(says), "{to}: {message}");
    }
    let muted = source.replace("markers=old", "markers=old mapType=\"muted\"");
    assert_eq!(refusal(&muted, "ios"), "");
    for target in ["android", "web"] {
        assert!(refusal(&muted, target).contains("styleUrl"), "{target}");
    }
}

#[test]
fn a_map_takes_points_from_a_file() {
    use exact_module_schema::local::maps::Level;
    let app = App::new("map-points");
    app.write("app.json", r#"{"app":{"id":"example.shops","name":"Shops"},"packages":["@exact/maps"],"config":{"@exact/maps":{"styleUrl":"/style.json"}}}"#);
    let point = |more: &str| {
        format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature"{more},"geometry":{{"type":"Point","coordinates":[2,1]}},"properties":{{}}}}]}}"#
        )
    };
    app.write("assets/shops.geojson", &point(r#","id":"a""#));
    app.write("assets/unnamed.geojson", &point(""));
    let source = r##"use Map, MapCenter, MapFilter from "@exact/maps"
component App:
  state chosen = ""
  state kinds: string[] = []
  action choose(id: string):
    chosen = id
  view:
    map center=MapCenter(latitude=1, longitude=2) zoom=12 width=300 height=320 pointpress=choose:
      map-points src="assets/shops.geojson" cluster color="AccentColor" filter=(kinds.length == 0 ? none : some(MapFilter(property="kind", values=kinds)))
      if chosen == "":
        map-points src="https://example.com/more.geojson" color="light-dark(#a92d21, #ff9b90)"
      map-marker id="home" coordinate=MapCenter(latitude=1, longitude=2) label="Home"
"##;
    let path = app.0.join("app.contract");
    let check = |source: &str, target: &str| {
        app.write("app.contract", source);
        let mut session = contract::CompileSession::default();
        let checked = session.check_target(&path, Some(target), &mut Default::default());
        let contract::PortCompiled::Ordinary(plan, map) = checked.map_err(|e| e[0].to_string())?
        else {
            unreachable!("the app has no port");
        };
        contract::check_plan_target(&plan, target, Some(&map), &path)
            .map_err(|e| e[0].to_string())?;
        Ok::<_, String>(Level::of(&plan))
    };
    for target in ["android", "web"] {
        assert_eq!(check(source, target), Ok(Level::Points), "{target}");
    }
    for target in ["ios", "macos"] {
        assert_eq!(check(source, target), Ok(Level::Points), "{target}");
        let without: Vec<_> = source
            .lines()
            .filter(|l| !l.contains("map-points"))
            .collect();
        let without = without.join("\n").replace("if chosen == \"\":", "if chosen == \"\":\n        map-marker id=\"b\" coordinate=MapCenter(latitude=1, longitude=3) label=\"B\"");
        assert_eq!(check(&without, target), Ok(Level::Layers), "{target}");
    }
    for (from, to, says) in [
        ("shops.geojson", "none.geojson", "not a file of the app"),
        (
            "assets/shops.geojson",
            "/assets/shops.geojson",
            "not a file of the app",
        ),
        ("shops.geojson", "unnamed.geojson", "Feature 1 needs an id"),
        ("https://example.com", "http://example.com", "https://"),
        (r#""AccentColor""#, r#""red""#, "light-dark()"),
        ("values=kinds", "values=chosen", "values"),
        ("src=\"assets/shops.geojson\"", "", "src"),
        (" cluster color", " cluster id=\"a\" color", "id"),
    ] {
        let wrong = source.replacen(from, to, 1);
        assert_ne!(wrong, source, "{from}");
        let message = check(&wrong, "web").unwrap_err();
        assert!(message.contains(says), "{to}: {message}");
    }
}

/// The level of the map of an app that shows no points, and whether its plan names their records.
fn map_without_points(
    name: &str,
    child: &str,
    target: &str,
) -> (exact_module_schema::local::maps::Level, bool) {
    let app = App::new(name);
    app.write("app.json", r#"{"app":{"id":"example.shops","name":"Shops"},"packages":["@exact/maps"],"config":{"@exact/maps":{"styleUrl":"/style.json"}}}"#);
    app.write(
        "assets/shops.geojson",
        r#"{"type":"FeatureCollection","features":[]}"#,
    );
    let source = r#"use Map, MapCenter from "@exact/maps"
component App:
  state points = 100
  view:
    column:
      map center=MapCenter(latitude=1, longitude=2) zoom=12 width=300 height=320CHILD
      text `Earn ${points} points`
"#;
    app.write("app.contract", &source.replace("CHILD", child));
    let path = app.0.join("app.contract");
    let mut session = contract::CompileSession::default();
    let checked = session.check_target(&path, Some(target), &mut Default::default());
    let contract::PortCompiled::Ordinary(plan, map) = checked.unwrap() else {
        unreachable!("the app has no port");
    };
    contract::check_plan_target(&plan, target, Some(&map), &path).unwrap();
    let named = plan
        .strings
        .iter()
        .any(|s| s.contains("MapFilter") || s.contains("MapUser"));
    (exact_module_schema::local::maps::Level::of(&plan), named)
}

#[test]
fn points_in_a_branch_that_never_shows_link_no_code() {
    let child = ":\n        if false:\n          map-points src=\"assets/shops.geojson\"";
    for target in ["ios", "macos", "android", "web"] {
        let (level, _) = map_without_points("map-points-hidden", child, target);
        assert_eq!(
            level,
            exact_module_schema::local::maps::Level::Camera,
            "{target}"
        );
    }
}

#[test]
fn the_word_points_brings_no_records_of_points() {
    let (_, named) = map_without_points("map-points-word", "", "web");
    assert!(!named);
}

#[test]
fn maps_draw_a_supplied_position_on_every_provider() {
    use exact_module_schema::local::maps::Level;
    let app = App::new("map-user");
    app.write("app.json", r#"{"app":{"id":"example.position","name":"Position"},"packages":["@exact/maps"],"config":{"@exact/maps":{"styleUrl":"https://example.com/style.json"}}}"#);
    let path = app.write(
        "app.contract",
        "use Places from \"./places.contract\"\ncomponent App:\n  view:\n    Places()\n",
    );
    let source = r#"use Map, MapCenter from "@exact/maps"
type Page = { platform: string }
component Places:
  resource page = exactPage() as shape Page
  derive center = MapCenter(latitude=1, longitude=2)
  view:
    map center=center zoom=12 width=300 height=320:
      if page.platform == "web":
        map-user center=center accuracy=400 heading=90
      else:
        map-marker id="me" coordinate=center label="Me"
"#;
    let check = |program: &str, target: &str| {
        app.write("places.contract", program);
        let mut session = contract::CompileSession::new();
        let compiled = session.check_target(&path, Some(target), &mut Default::default())?;
        let contract::PortCompiled::Ordinary(plan, map) = compiled else {
            unreachable!()
        };
        contract::check_plan_target(&plan, target, Some(&map), &path)?;
        Ok::<_, Vec<contract::CompileError>>(plan)
    };
    let web = check(source, "web").unwrap();
    assert_eq!(Level::of(&web), Level::User);
    assert!(!web.strings.iter().any(|s| s.contains("MapFilter")));
    let unguarded = source
        .replace("  resource page = exactPage() as shape Page\n", "")
        .replace("page.platform == \"web\"", "true");
    let portable = check(&unguarded, "web").unwrap();
    for target in ["ios", "macos", "android"] {
        assert_eq!(Level::of(&check(source, target).unwrap()), Level::Layers);
        assert_eq!(Level::of(&check(&unguarded, target).unwrap()), Level::User);
        contract::check_plan_target(&portable, target, None, &path).unwrap();
    }
    let both = source.replace(
        "        map-user",
        "        map-points src=\"https://example.com/places.geojson\" cluster\n        map-user",
    );
    assert_eq!(
        Level::of(&check(&both, "web").unwrap()),
        Level::PointsAndUser
    );
    for (from, to, says) in [
        ("center=center accuracy", "accuracy", "center"),
        ("heading=90", "heading=\"north\"", "heading"),
        ("coordinate=center", "coordinate=123", "coordinate"),
    ] {
        let errors = check(&unguarded.replace(from, to), "web").unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(says)),
            "{to}: {errors:?}"
        );
    }
}

#[test]
fn a_fallback_to_the_whole_program_links_its_map_layers() {
    let app = App::new("map-fallback");
    app.write(
        "app.json",
        r#"{"app":{"id":"example.fog","name":"Fog"},"packages":["@exact/maps","@exact/shader"],"config":{"@exact/maps":{"styleUrl":"/style.json"}}}"#,
    );
    // Only the selected program sees a literal zero for renderScale and refuses it.
    app.write(
        "app.contract",
        r#"use shader from "@exact/shader"
use Map, MapCenter from "@exact/maps"
type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  view:
    column:
      map center=MapCenter(latitude=1, longitude=2) zoom=12 width=300 height=320:
        if page.platform != "web":
          map-user center=MapCenter(latitude=1, longitude=2)
      canvas id="fog" surface=shader(src="assets/fog.wgsl", renderScale=(page.platform == "web" ? 0 : 1)) height=80
"#,
    );
    diagnostics(
        &app.run(&["app.contract", "--target", "web", "--json", "-o", "o.plan"]),
        0,
    );
    let plan = exact_plan::Plan::decode(&fs::read(app.0.join("o.plan")).unwrap()).unwrap();
    assert_eq!(
        exact_module_schema::local::maps::Level::of(&plan),
        exact_module_schema::local::maps::Level::User
    );
}

fn conditional_markers(name: &str, declarations: &str, members: &str) {
    let app = App::new(name);
    app.write(
        "app.json",
        r#"{"app":{"id":"example.places","name":"Places"},"packages":["@exact/maps"]}"#,
    );
    app.write(
        "app.contract",
        &format!(
            r#"use Map, MapCenter from "@exact/maps"
{declarations}
component App:
  state show = true
  derive point = MapCenter(latitude=10, longitude=20)
  {members}
  view:
    map center=point zoom=12 width=300 height=320:
      map-marker id="a" coordinate=point label="$249"
      if show:
        map-marker id="b" coordinate=point label="$250"
"#
        ),
    );
    contract::compile_path(&app.0.join("app.contract")).unwrap();
}

#[test]
fn conditional_markers_with_fn_flat() {
    conditional_markers("markers-fn", "fn flat(n: number) -> number = n", "");
}

#[test]
fn conditional_markers_with_action_flat() {
    conditional_markers("markers-action", "", "action flat:\n    show = false");
}
