//! What a desktop host draws of a shape that follows state.
use exact_core_engine::{CoreEngine, HostInputs};
use exact_engine_api::{Engine, Measurement, Metrics, StyledPlatform, Viewport};
use exact_vector::{lower::lower_catalogue, record::Record, shapes::Drawing, Catalogue};
use std::sync::Arc;

struct Text;
impl StyledPlatform for Text {
    fn measure(&self, _: &Measurement<'_>) -> Metrics {
        Metrics { width: 40., height: 17., baseline: 17. }
    }
}

/// The one drawing of an app with what its shapes have at launch, as a desktop host reads it.
fn drawing(source: &str) -> Arc<Record> {
    let plan = contract::compile(source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    let (drawings, refusals) = lower_catalogue(&plan, None, Catalogue::Desktop);
    assert!(refusals.is_empty(), "{refusals:?}");
    let drawing = Drawing::read(&drawings[0].encode().unwrap()).unwrap();
    let viewport = Viewport { width: 390., height: 844., font: 17. };
    let column = exact_kernel_style::style::metrics::Column::Ios;
    let mut engine = CoreEngine::new(plan, 1, HostInputs { viewport, platform: Box::new(Text), column }).unwrap();
    engine.open("/").unwrap();
    let (_, rows) = engine.image_and_vector_rows().unwrap();
    drawing.now(|site| rows.iter().find(|row| row.site == site).map(|row| &row.shape))
}

fn app(shape: &str) -> String {
    format!(
        "component App:\n  state on = true\n  state n = 3\n  state d = \"M1 1L9 9H2\"\n  view:\n    svg width=24 height=24 viewBox=\"0 0 24 24\" stroke=\"#000\":\n      {shape}\n"
    )
}

#[test]
fn a_bound_shape_equals_the_literal_one() {
    for (bound, literal) in [
        ("circle cx=9 cy=9 r=n", "circle cx=9 cy=9 r=3"),
        ("circle cx=n cy=9 r=n", "circle cx=3 cy=9 r=3"),
        ("ellipse cx=9 cy=9 rx=n ry=(n + 1)", "ellipse cx=9 cy=9 rx=3 ry=4"),
        ("rect x=n y=2 width=(n * 4) height=9 rx=2", "rect x=3 y=2 width=12 height=9 rx=2"),
        ("line x1=n y1=1 x2=9 y2=n", "line x1=3 y1=1 x2=9 y2=3"),
        ("path d=d", "path d=\"M1 1L9 9H2\""),
        ("polygon points=`${n},1 9,9 1,9`", "polygon points=\"3,1 9,9 1,9\""),
        (
            "path d=\"M1 1H9\" stroke-width=n stroke-opacity=(n / 6)",
            "path d=\"M1 1H9\" stroke-width=3 stroke-opacity=0.5",
        ),
        ("path d=\"M1 1H9\" stroke-opacity=n", "path d=\"M1 1H9\""),
        ("circle r=9 stroke-dasharray=`${n} 1 2`", "circle r=9 stroke-dasharray=\"3 1 2\""),
        ("circle r=9 stroke-dasharray=(on ? \"none\" : \"4 2\")", "circle r=9"),
        (
            "circle r=9 stroke-dasharray=\"4 2\" stroke-dashoffset=n",
            "circle r=9 stroke-dasharray=\"4 2\" stroke-dashoffset=3",
        ),
        (
            "circle r=9 pathLength=100 stroke-dasharray=`${n * 10} 100` stroke-dashoffset=n",
            "circle r=9 pathLength=100 stroke-dasharray=\"30 100\" stroke-dashoffset=3",
        ),
        ("path d=d pathLength=1 stroke-dasharray=1", "path d=\"M1 1L9 9H2\" pathLength=1 stroke-dasharray=1"),
    ] {
        let (bound, literal) = (drawing(&app(bound)), drawing(&app(literal)));
        assert!(literal.rows.is_empty() && !bound.rows.is_empty());
        let (mut bound, literal) = (bound.nodes[0].clone(), &literal.nodes[0]);
        // With a `pathLength` the outline counts as 1/256 of a unit longer.
        let (shape, exact) = (bound.shape.as_mut().unwrap(), literal.shape.as_ref().unwrap());
        assert_eq!(shape.dashes.len(), exact.dashes.len());
        let dashes = shape.dashes.iter_mut().chain([&mut shape.dash_offset]);
        for (dash, exact) in dashes.zip(exact.dashes.iter().chain([&exact.dash_offset])) {
            assert!((*dash - exact).abs() <= exact.abs() * 0.0005, "{dash} for {exact}");
            *dash = *exact;
        }
        assert_eq!(&bound, literal);
    }
}

#[test]
fn a_value_that_no_shape_can_have_clears_that_shape_alone() {
    let drawn = |shape: &str| {
        let record = drawing(&app(&format!("{shape}\n      circle r=2")));
        let [first, second] = &record.nodes[..] else { panic!("two shapes") };
        assert!(!second.shape.as_ref().unwrap().geometry.segments().is_empty());
        let shape = first.shape.clone().unwrap();
        (!shape.geometry.segments().is_empty(), shape.width)
    };
    assert_eq!(drawn("circle r=n"), (true, 1.0));
    assert_eq!(drawn("circle r=(n - 3)"), (false, 1.0));
    assert_eq!(drawn("circle r=(n * 100000)"), (false, 1.0));
    assert_eq!(drawn("path d=(on ? \"\" : d)"), (false, 1.0));
    assert_eq!(drawn("path d=\"M0 0H9\" stroke-width=(n * 30)"), (true, 0.0));
    // More than 1,000 dashes.
    assert_eq!(drawn("path d=\"M0 0H9\" stroke-dasharray=(n / 1000)"), (true, 0.0));
}

#[test]
fn a_damaged_drawing_is_refused() {
    let plan = contract::compile(&app("circle r=n pathLength=9 stroke-dasharray=4")).unwrap();
    let (drawings, _) = lower_catalogue(&plan, None, Catalogue::Desktop);
    let bytes = drawings[0].encode().unwrap();
    assert!(Drawing::read(&bytes).is_ok());
    for end in 0..bytes.len() {
        assert!(Drawing::read(&bytes[..end]).is_err(), "{end}");
    }
    // The target of the row, then of the path length, names a shape that the record lacks.
    let row = bytes.len() - 2 - 6 - 2;
    for at in [row, bytes.len() - 6] {
        let mut wrong = bytes.clone();
        wrong[at] = 7;
        assert!(Drawing::read(&wrong).is_err(), "{at}");
    }
    // The first shape says whether its dashes move, after the 22 bytes of the record's own values.
    let mut wrong = bytes;
    wrong[25] ^= 128;
    assert_eq!(Drawing::read(&wrong).unwrap_err(), "moving dashes need a row of their shape");
}
