use super::*;
use crate::{plan::ConstantDerives, prepare_recorded, Prepared};

/// The home page handles two events on one element. Each document reveals a
/// heading and a description list on a press, so only the script selects their CSS.
const GUIDE: &str = r##"type Doc = { slug: string, title: string, body: string }
fn allDocs() -> Doc[] = [ROWS].map(i => Doc(
  slug=`doc-${i}`,
  title=`Guide ${i}`,
  body=`Detailed technical reference guide ${i} covering multi-page static publication caching, CSS sheet replay, and transactional route splitting.`
))
routes nav
  home "/" render=build
  doc "/docs/:slug" render=build pages=allDocs().map(d => d.slug)
  notfound render=build
component App
  state q = ""
  state tab = "a"
  derive docs = allDocs()
  derive cur = top(nav)
  derive active = cur.name == "doc" ? first(docs.filter(d => d.slug == cur.params.slug)) : none
  action follow(u: string)
    nav = go(nav, u)
  action editQ(v: string)
    q = v
  action pick(t: string)
    tab = t
  view
    column navigationKey=`${cur.id}` navigate=follow padding=16 background-color="#ffffff"
      header padding=12 background-color="#f8fafc" backgroundMaterial=(tab == "a" ? "sidebar" : "regular")
        link href=path("home")
          text "Home"
        input type="text" value=q input=editQ aria-label="Search" padding=8
      if cur.name == "home"
        column gap=8 padding=12
          h1 "Portal Home"
          button press=pick("a") focus=pick("b")
            text "Both"
          for d in docs key=d.slug
            link href=path("doc", d.slug) padding=8
              text d.title
      elif cur.name == "doc":
        match active
          case some(d)
            column gap=8 padding=12
              head title=d.title description=d.body
              text d.title
              text d.body
              row role="tablist" gap=8
                button role="tab" press=pick("a") padding=8
                  text "A"
                button role="tab" press=pick("b") padding=8
                  :active
                    background-color=(tab == "a" ? "#112233" : "#445566")
                  text "B"
              text (tab == "a" ? d.title : d.body)
              if tab == "b"
                h2 "Details"
                dl
                  dt
                    text "Title"
                  dd
                    text d.title
          case none
            text "Missing"
      else
        text "404"
"##;

fn guide(pages: usize) -> String {
    let rows: Vec<_> = (1..=pages).map(|n| n.to_string()).collect();
    GUIDE.replace("ROWS", &rows.join(", "))
}

#[test]
fn seeded_activation_cache_tx_split_constant_derives_matches_uncached() {
    let source = guide(6);
    let (_dir, mut request) = crate::regressions_tests::fixture(&source);
    request.development = false;
    let mut c_on = Census::default();
    let on = prepare_recorded(&request, &mut c_on).unwrap();

    let mut c_off = Census::default();
    std::rc::Rc::get_mut(&mut c_off.publication_work)
        .unwrap()
        .disable_activation_cache = true;
    let off = prepare_recorded(&request, &mut c_off).unwrap();

    assert_eq!(c_on.publication_work.row_label_scans.get(), 1);
    assert_eq!(c_off.publication_work.row_label_scans.get(), 1);
    let cache = c_on.activation_cache.as_ref().unwrap().lock();
    assert!(
        cache.hits >= 5,
        "6 concrete /docs/:slug pages with folded tx_constant_derives must hit ActivationCache (hits={}, misses={})",
        cache.hits,
        cache.misses
    );
    assert_eq!(
        on.files, off.files,
        "ActivationCache output must be 100% byte-identical to uncached build"
    );

    // Seeded mutation (W1): differing tx_constant_derives must produce distinct cache keys.
    let compiled = contract::compile(&source).unwrap();
    let mut p1 = Plan::new(&compiled);
    let mut p2 = Plan::new(&compiled);
    p1.facts.tx_constant_derives = ConstantDerives::new(BTreeMap::from([(0u32, "[1]".into())]));
    p2.facts.tx_constant_derives = ConstantDerives::new(BTreeMap::from([(0u32, "[2]".into())]));
    let (mut page, mut census) = (Page::default(), Census::default());
    assert_ne!(
        ActivationCache::key(&p1, &mut page, &mut census),
        ActivationCache::key(&p2, &mut page, &mut census),
        "different folded constant derives must never share an ActivationCache entry"
    );
}

const DESIGN: &str = "forma pins

axes
  density = compact | roomy

theme
  ink = #112233 scheme=fixed
    when density=roomy: #aabbcc
";

fn publish(source: &str, development: bool, threads: usize, cached: bool) -> (Prepared, Census) {
    let (_dir, mut request) = crate::regressions_tests::fixture(source);
    std::fs::write(request.app.join("app.forma"), DESIGN).unwrap();
    request.development = development;
    let mut census = Census::default();
    let work = std::rc::Rc::get_mut(&mut census.publication_work).unwrap();
    work.available_threads = Some(threads);
    work.disable_activation_cache = !cached;
    let prepared = prepare_recorded(&request, &mut census).unwrap();
    let used = census.publication_work.projection_threads.borrow().len();
    assert_eq!(used, if threads == 1 { 0 } else { threads });
    (prepared, census)
}

#[test]
fn route_workers_compute_each_script_once() {
    let source = guide(30);
    let counts = [1, 4].map(|threads| {
        let (uncached, _) = publish(&source, false, threads, false);
        let (prepared, census) = publish(&source, false, threads, true);
        for n in 1..=30 {
            let page = &prepared.files[&format!("docs/doc-{n}/index.html")];
            let page = String::from_utf8_lossy(page);
            for rule in [
                "[data-exact-layout=h]{margin-block:0}",
                "[data-exact-layout=d]{margin-block:1em}",
                ":active[data-exact-control=",
            ] {
                assert!(page.contains(rule), "page {n} has no {rule}");
            }
        }
        assert_eq!(prepared.files, uncached.files, "{threads} threads");
        let cache = census.activation_cache.as_ref().unwrap().lock();
        (cache.hits, cache.misses)
    });
    assert_eq!(counts[0], counts[1]);
    assert!(counts[0].0 >= 29, "{counts:?}");
}

#[test]
fn split_templates_carry_description_list_spacing_and_the_font_of_a_textarea() {
    let area = "                textarea value=\"\" aria-label=\"Note\"\n                dl\n";
    let source = guide(6)
        .replace("Portal Home", &"Guide ".repeat(210))
        .replace("                dl\n", area);
    let requests: String = (0..8)
        .map(|n| format!("  extra{n} \"/extra{n}/:id\" render=request\n"))
        .collect();
    let shared = source.replace("  notfound", &format!("{requests}  notfound"));
    for (source, tx) in [(&source, true), (&shared, false)] {
        let (site, census) = publish(source, false, 1, true);
        assert_eq!((census.tx_split, census.shared_region_url), (tx, !tx));
        let entries = &census.regions.as_ref().unwrap()["entries"];
        let path = entries["docs/doc-1/index.html"]["template"]
            .as_str()
            .unwrap();
        let template = String::from_utf8_lossy(&site.files[&path[1..]]);
        for rule in [
            "[data-exact-layout=d]{margin-block:1em}",
            "@layer{textarea{font-family:inherit}}",
        ] {
            assert!(template.contains(rule), "{path} has no {rule}");
        }
    }
}

/// Two pages of one component. Each has a part of its own after the shared ones.
fn two_pages(shared: &str, home: &str, other: &str) -> String {
    let lines = |text: &str, indent: &str| {
        let lines = text.lines().map(|line| format!("{indent}{line}\n"));
        lines.collect::<String>()
    };
    let (shared, home, other) = (
        lines(shared, "      "),
        lines(home, "          "),
        lines(other, "          "),
    );
    format!(
        r##"routes nav
  home "/" render=build
    other "/other" render=build
  notfound render=build
component App
  state on = false
  state height = 320
  action flip
    on = !on
  action open
    nav = push(nav, "/other")
  action snap(next: number, velocity: number)
    height = next + velocity * 0
  view
    main navigationKey=`${{top(nav).id}}`
{shared}      for visit in stack(nav) key=visit.id
        if visit.name == "home"
          column navigationKey=`${{visit.id}}` position="absolute" inset=0
            button "Open" press=open
{home}        if visit.name == "other"
          column navigationKey=`${{visit.id}}` position="absolute" inset=0
            text "Other"
{other}"##
    )
}

#[test]
fn a_page_with_a_shared_script_keeps_its_own_rules() {
    let shadow = |pressed: &str| {
        format!(
            r##"  button "Lift" press=flip box-shadow=(on ? "0px 2px 4px {pressed}" : "0px 2px 4px #aaaaaa")"##
        )
    };
    let samples = [
        (
            "covering",
            include_str!("../tests/route-loading/stack-routes/app.contract").to_owned(),
            "about",
            "visibility:hidden",
        ),
        (
            "height drag",
            two_pages(
                r#"column id="sheet" height=height width=260 box-sizing="border-box"
  column heightDragFor="sheet" heightrelease=snap height=40"#,
                "",
                "",
            ),
            "other",
            "[data-exact-height-handle]",
        ),
        (
            "ink order",
            two_pages(
                r#"column color="ink"
  button "Pin" press=flip
  column -exact-mode=(on ? "density=roomy" : "density=compact")
    text "Pinned""#,
                "",
                "",
            ),
            "other",
            "data-exact-layers",
        ),
        (
            "slider",
            two_pages(
                r##"button "Show" press=flip
if on
  input type="range" value=height aria-label="Height"
    ::slider-track
      height=4"##,
                "",
                "",
            ),
            "other",
            "--exact-slider-track-height:4px",
        ),
        (
            "shadow",
            two_pages(
                "",
                &shadow("#555555"),
                &shadow("light-dark(#555555, #dddddd)"),
            ),
            "other",
            "color-scheme:light dark",
        ),
        (
            "scheme",
            two_pages(
                r##"button "Tint" press=flip color=(on ? "light-dark(#111111, #eeeeee)" : "#222222")"##,
                "",
                "",
            ),
            "other",
            "color-scheme:light dark",
        ),
    ];
    for (name, source, page, rule) in samples {
        for development in [true, false] {
            let (uncached, _) = publish(&source, development, 1, false);
            let (prepared, _) = publish(&source, development, 1, true);
            let html = &uncached.files[&format!("{page}/index.html")];
            let html = String::from_utf8_lossy(html);
            assert!(html.contains(rule), "{name}: {rule}");
            assert_eq!(prepared.files, uncached.files, "{name}, {development}");
        }
    }
}

#[test]
fn development_pages_share_a_script() {
    let source = guide(6);
    let (uncached, _) = publish(&source, true, 1, false);
    let (prepared, census) = publish(&source, true, 1, true);
    assert_eq!(prepared.files, uncached.files);
    let cache = census.activation_cache.as_ref().unwrap().lock();
    assert!(cache.hits >= 5, "{} hits", cache.hits);
}

/// A worker whose script fails, or that panics, lets a waiting worker compute it.
#[test]
fn a_failed_script_wakes_the_waiting_workers() {
    let compiled = contract::compile(&guide(1)).unwrap();
    let plan = Plan::new(&compiled);
    let key = ActivationCache::key(&plan, &mut Page::default(), &mut Census::default());
    for panics in [false, true] {
        let cache = Arc::new(SharedActivationCache::default());
        let claim = cache.output(key.clone()).err().unwrap();
        let (done, waited) = std::sync::mpsc::channel();
        let (shared, wanted) = (cache.clone(), key.clone());
        std::thread::spawn(move || {
            let claimed = shared.output(wanted).is_err();
            done.send(claimed).unwrap();
        });
        let limit = std::time::Duration::from_secs(20);
        let start = std::time::Instant::now();
        while cache.lock().waiting == 0 {
            assert!(start.elapsed() < limit, "the second worker never waited");
            std::thread::yield_now();
        }
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _claim = claim;
            assert!(!panics, "the script fails");
        }));
        assert_eq!(failed.is_err(), panics);
        assert_eq!(waited.recv_timeout(limit), Ok(true), "panics: {panics}");
    }
}

/// Two routes whose `request_head.html` differs (e.g. per-route URL) but whose script-visible
/// `request_head.sources` and `request_head.eager` match must share one `ActivationInput` key,
/// while differing `sources` or `eager` must keep distinct keys. Likewise, residual
/// `census.mode_children` from an earlier route on the same worker must not split the key.
#[test]
fn activation_key_ignores_per_route_request_head_html_and_residual_mode_children() {
    let compiled = contract::compile(&guide(2)).unwrap();
    let plan = Plan::new(&compiled);

    let mut p1 = Page::default();
    p1.request_head.html = "<script>fetch('/api/a')</script>".into();
    p1.request_head.sources.insert(0);
    p1.request_head.eager = true;
    let mut c1 = Census::default();
    c1.mode_children = false;

    let mut p2 = Page::default();
    p2.request_head.html = "<script>fetch('/api/b')</script>".into();
    p2.request_head.sources.insert(0);
    p2.request_head.eager = true;
    let mut c2 = Census::default();
    c2.mode_children = true;

    let k1 = ActivationCache::key(&plan, &mut p1, &mut c1);
    let k2 = ActivationCache::key(&plan, &mut p2, &mut c2);
    assert_eq!(
        k1, k2,
        "per-route request_head.html and residual mode_children must not split ActivationInput"
    );

    // Differing `sources` or `eager` must remain distinct keys.
    p2.request_head.sources.insert(1);
    assert_ne!(k1, ActivationCache::key(&plan, &mut p2, &mut c2));
    p2.request_head.sources.remove(&1);
    p2.request_head.eager = false;
    assert_ne!(k1, ActivationCache::key(&plan, &mut p2, &mut c2));
}

/// Multi-route production publish with per-route mode styles (`census.mode_children = true`)
/// must share the invariant activation script across sibling routes and produce byte-identical
/// HTML/JS/CSS files compared to an uncached publish.
#[test]
fn mode_children_routes_share_activation_and_match_uncached() {
    // Put a mode boundary directly on a child of the root column so `attached_children` sets
    // `census.mode_children = true` during `mutation::script`.
    let source = guide(16).replace(
        "column gap=8 padding=12\n              head title=d.title description=d.body",
        "column gap=8 padding=12 color=\"ink\"\n              head title=d.title description=d.body\n              column -exact-mode=(tab == \"a\" ? \"density=compact\" : \"density=roomy\")\n                text \"Pinned\" color=\"ink\"",
    );
    assert!(source.contains("-exact-mode="), "mode binding replacement must apply");
    // Active CSS sheet consumer (production, css_sheet.enabled=true) at 1t and 2t.
    let (uncached_1t, _) = publish(&source, false, 1, false);
    let (cached_1t, census_1t) = publish(&source, false, 1, true);
    let (uncached_2t, _) = publish(&source, false, 2, false);
    let (cached_2t, census_2t) = publish(&source, false, 2, true);
    assert!(census_1t.css_sheet.enabled, "production publish must exercise active CSS sheet");
    assert_eq!(cached_1t.files, uncached_1t.files, "1-thread prod cached files differ from uncached");
    assert_eq!(cached_2t.files, uncached_2t.files, "2-thread prod cached files differ from uncached");
    let hits_1t = census_1t.activation_cache.as_ref().unwrap().lock().hits;
    let misses_1t = census_1t.activation_cache.as_ref().unwrap().lock().misses;
    let hits_2t = census_2t.activation_cache.as_ref().unwrap().lock().hits;
    let misses_2t = census_2t.activation_cache.as_ref().unwrap().lock().misses;
    eprintln!("mode_children prod activation cache: 1t=(hits={hits_1t}, misses={misses_1t}), 2t=(hits={hits_2t}, misses={misses_2t})");
    assert_eq!((hits_1t, misses_1t), (hits_2t, misses_2t), "1t and 2t cache counts must match");
    assert!(hits_1t >= 15 && misses_1t <= 3, "expected >=15 hits and <=3 misses across 16 docs, got hits={hits_1t} misses={misses_1t}");

    // Inactive CSS sheet consumer (development, css_sheet.enabled=false) at 1t.
    let (dev_uncached, _) = publish(&source, true, 1, false);
    let (dev_cached, dev_census) = publish(&source, true, 1, true);
    assert!(!dev_census.css_sheet.enabled, "dev publish must exercise inactive CSS sheet");
    assert_eq!(dev_cached.files, dev_uncached.files, "dev cached files differ from uncached");
    let dev_hits = dev_census.activation_cache.as_ref().unwrap().lock().hits;
    let dev_misses = dev_census.activation_cache.as_ref().unwrap().lock().misses;
    eprintln!("mode_children dev activation cache: 1t=(hits={dev_hits}, misses={dev_misses})");
    assert!(dev_hits >= 15, "expected >=15 dev hits across 16 docs, got hits={dev_hits} misses={dev_misses}");
}
