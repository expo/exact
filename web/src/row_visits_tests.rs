//! What a script reads of its plan grows with the plan, not with the plan times its routes.
use crate::census::Census;
use std::fmt::Write;

const SCREENS: usize = 4;

/// `routes` pages over four screens, which hold `regions` conditions and lists between them.
fn app(routes: usize, regions: usize) -> String {
    let mut source = String::from(
        "type Item = { id: string, name: string }
source items(kind: string) -> Item[]:
  url \"https://data.example/api/items?kind={kind}\"
routes nav:
",
    );
    for route in 0..routes {
        let path = if route == 0 {
            String::new()
        } else {
            format!("r{route}")
        };
        writeln!(source, "  r{route} \"/{path}\" Screen{}", route % SCREENS).unwrap();
    }
    source += "component App:\n  view:\n    column:\n      outlet\n";
    for screen in 0..SCREENS {
        write!(
            source,
            "component Screen{screen}:
  state n = 0
  action add:
    n = n + 1
  resource rows = items(\"k{screen}\") as shape Item[] else empty()
  view:
    column:
      button \"Add\" press=add
"
        )
        .unwrap();
        // Each section has two regions.
        for section in 0..regions / SCREENS / 2 {
            write!(
                source,
                "      column:
        if n > {section}:
          text \"Section {section}\"
        for row in rows key=row.id:
          text row.name
"
            )
            .unwrap();
        }
    }
    source
}

/// The nodes and regions visited for the kept rows of one script.
fn visits(routes: usize, regions: usize) -> usize {
    let (_dir, request) = crate::regressions_tests::fixture(&app(routes, regions));
    let mut census = Census::default();
    census.check_only = true;
    census.unpublished = true;
    let work = std::rc::Rc::get_mut(&mut census.publication_work).unwrap();
    work.available_threads = Some(1);
    crate::prepare_recorded(&request, &mut census).unwrap();
    let scripts = census.activation_cache.as_ref().unwrap().spent().printed;
    census.publication_work.row_visits.get() / scripts as usize
}

#[test]
fn a_script_visits_rows_in_proportion_to_its_regions_whatever_its_routes() {
    let sizes = [(16, 1000), (32, 2000), (64, 4000)];
    let counts = sizes.map(|(routes, regions)| visits(routes, regions));
    let proportional = |pair: &[usize]| pair[1] * 10 < pair[0] * 21;
    assert!(counts.windows(2).all(proportional), "{counts:?}");
}
