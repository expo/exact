// What `Dashes.swift` reads: the fixture and its seeds as a host's `vectors.bin`, the bound values
// of each state, and the browser's pixels.
use exact_vector::record::Dynamic;
use std::{fs, path::Path};

pub const DRAWING: &str = include_str!("app.contract");

/// Changes of the drawing that a comparison must notice. Each keeps the bound values in place.
const SEEDS: [(&str, &str); 7] = [
    ("pathLength=1 ", ""),
    ("pathLength=100", "pathLength=80"),
    ("stroke-linecap=\"round\"", "stroke-linecap=\"butt\""),
    ("stroke-linecap=\"square\"", "stroke-linecap=\"butt\""),
    ("0.35 0.15", "0.25 0.25"),
    ("stroke-dashoffset=-0.1", "stroke-dashoffset=0.1"),
    ("fill=\"#000000\"", "fill=\"none\""),
];

/// The fixture's first curve in units 100 times larger, where the browser's own length is too rough
/// to compare with.
const LARGE_UNITS: &str = r##"component App:
  state offset = 0.5
  view:
    svg width=240 height=180 viewBox="0 0 2.4 1.8" fill="none" stroke="#000000" stroke-width=0.1:
      path d="M0.12 0.74C0.12 1.2 0.48 1.2 0.48 0.74" pathLength=1 stroke-dasharray=1 stroke-dashoffset=offset
"##;

/// The outlines at first, then after `draw`.
const OUTLINES: [&str; 6] = [
    "M0 0H10",
    "M8 129H52M8 164H52",
    "M12 12L48 48",
    "M12 14C12 60 48 60 48 14",
    "M12 14H50M12 44H32",
    "M8 144H52M8 164H52",
];

/// The value of each bound row, in the record's order: at first, then after `draw`, `more`, `more`
/// and `clear`. An outline is its place in `OUTLINES`.
pub fn states(plan: &exact_plan::Plan) -> Vec<Vec<f32>> {
    let (records, refusals) = exact_vector::lower::lower_plan(plan, None);
    assert!(refusals.is_empty(), "{refusals:?}");
    let state = |(progress, radius, drawn): (f32, f32, bool)| {
        let (mut paths, mut offsets) = (0, 0);
        let value = |what: Dynamic| match what {
            Dynamic::Path(_) => {
                paths += 1;
                let of = if drawn { [2 + (paths - 1) % 3, 5] } else { [0, 1] };
                of[usize::from(paths > 9)] as f32
            }
            Dynamic::Radius(_) => radius,
            Dynamic::StrokeWidth(_) => 10.0,
            Dynamic::DashOffset(_) => {
                offsets += 1;
                let of = [1.0 - progress, 100.0 - 100.0 * progress, -12.0 * progress];
                of[usize::max(offsets, 9) - 9]
            }
            other => panic!("{other:?}"),
        };
        records[0].record.rows.iter().map(|row| row.what).map(value).collect()
    };
    [(0.0, 3.0, false), (0.5, 18.0, true), (0.75, 18.0, true), (1.0, 18.0, true), (0.0, 18.0, true)].map(state).into()
}

/// Writes the files that `Dashes.swift` reads and returns the number of seeds.
pub fn write(dir: &Path) -> usize {
    let bake = |source: &str| exact_vector::bake_uikit(&contract::compile(source).unwrap()).unwrap();
    fs::write(dir.join("0"), bake(DRAWING)).unwrap();
    for (i, (from, to)) in SEEDS.iter().enumerate() {
        assert!(DRAWING.contains(from), "{from}");
        fs::write(dir.join((i + 1).to_string()), bake(&DRAWING.replace(from, to))).unwrap();
    }
    fs::write(dir.join("large-units"), bake(LARGE_UNITS)).unwrap();
    for (i, d) in OUTLINES.iter().enumerate() {
        fs::write(dir.join(format!("outline{i}")), exact_vector::lower::path_wire(d).unwrap()).unwrap();
    }
    let line = |row: Vec<f32>| row.iter().map(f32::to_string).collect::<Vec<_>>().join(" ") + "\n";
    let rows = states(&contract::compile(DRAWING).unwrap());
    fs::write(dir.join("rows"), rows.into_iter().map(line).collect::<String>()).unwrap();
    fs::write(dir.join("pixels"), include_str!("pixels.txt")).unwrap();
    SEEDS.len()
}
