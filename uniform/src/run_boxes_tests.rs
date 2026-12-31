use super::*;
use crate::{
    Colours, Item, Pictures, Scheme, Use, Vectors,
    lower::Corners,
    lower_rest,
    tests::{boxed, written},
};
use exact_layout::FontStyle;
use exact_painted::{Decor, Drawing, Roles};
use exact_scene::Paint;

const RED: u32 = 0xff0000ff;
const BLUE: u32 = 0x0000ffff;
const LIME: u32 = 0x00ff00ff;

fn run(node: u32, ground: u32, pieces: Vec<([f32; 4], [bool; 2])>) -> RunBox {
    RunBox {
        node,
        paint: Paint {
            background_light: ground,
            ..Paint::default()
        },
        patterns: 0,
        roles: Roles::default(),
        pieces,
    }
}

/// A text with these runs over a box.
fn list(runs: Vec<RunBox>) -> [Drawing; 2] {
    let text = Drawing {
        rectangle: (10., 20., 100., 40.),
        decor: Some(Box::new(Decor {
            runs,
            ..Decor::default()
        })),
        ..written("I", &FontStyle::default())
    };
    let under = boxed(Paint {
        background_light: LIME,
        ..Paint::default()
    });
    [under, text]
}

fn page(list: &[Drawing], colours: Colours) -> Page {
    let manner = Manner {
        scheme: Scheme::Light,
        scale: 1.,
        by: [0.; 2],
        looks: &[],
        lines: &[],
        colours,
    };
    let (pictures, vectors) = (Pictures::default(), Vectors::default());
    let (page, refused) = lower_rest(list, &[], &pictures, &vectors, manner);
    assert_eq!(refused, [""; 0]);
    page
}

#[test]
fn a_run_is_under_the_letters_and_over_the_run_that_it_is_in() {
    let whole = [true; 2];
    let outer = run(3, RED, vec![([0., 0., 60., 20.], whole)]);
    let inner = run(4, BLUE, vec![([20., 0., 30., 20.], whole)]);
    let mut list = list(vec![outer, inner]);
    let boxes = |page: &Page| {
        let (last, boxes) = page.items.split_last().unwrap();
        assert!(matches!(last, Item::Letters(0)));
        let quad = |item: &Item| match item {
            Item::Quad(nth) => &page.quads[*nth as usize],
            other => panic!("{other:?}"),
        };
        let shown = boxes.iter().map(quad);
        let shown = shown.map(|quad| (u32::from_be_bytes(quad.colour), quad.outer.edges));
        shown.collect::<Vec<_>>()
    };
    let first = page(&list, Colours::default());
    let mut shown = [
        (LIME, [10., 20., 110., 60.]),
        (RED, [10., 20., 70., 40.]),
        (BLUE, [30., 20., 60., 40.]),
    ];
    assert_eq!(boxes(&first), shown);

    // The letters stay as they are when only what is under them changes.
    let [outer, inner] = &mut list[1].decor.as_mut().unwrap().runs[..] else {
        panic!()
    };
    outer.paint.background_light = LIME;
    inner.pieces[0].0[0] = 25.;
    let second = page(&list, Colours::default());
    (shown[1].0, shown[2].1) = (LIME, [35., 20., 65., 40.]);
    assert_eq!(boxes(&second), shown);
    assert_eq!(
        second.texts[0].letters.number,
        first.texts[0].letters.number
    );
}

#[test]
fn a_run_on_several_lines_is_open_where_it_goes_on() {
    let pieces = vec![
        ([40., 0., 60., 20.], [true, false]),
        ([0., 20., 100., 20.], [false; 2]),
        ([0., 40., 30., 20.], [false, true]),
    ];
    let mut marked = run(3, RED, pieces);
    let paint = &mut marked.paint;
    [paint.top, paint.right, paint.bottom, paint.left] = [1.; 4];
    [paint.top_light, paint.right_light] = [BLUE; 2];
    [paint.bottom_light, paint.left_light] = [BLUE; 2];
    (paint.top_left_x, paint.top_left_y) = (6., 6.);
    (paint.bottom_right_x, paint.bottom_right_y) = (4., 4.);
    let page = page(&list(vec![marked]), Colours::default());
    // A ground and a border for each piece, after the box under the text.
    let quads = &page.quads[1..];
    let of = |colour: u32| {
        let quads = quads.iter();
        quads.filter(move |quad| quad.colour == colour.to_be_bytes())
    };
    let corners = of(RED).map(|quad| (quad.outer.edges, quad.outer.corners));
    let square = Corners::default();
    let rounded = |corner: usize, radius| {
        let mut radii = [0.; 4];
        radii[corner] = radius;
        Corners { x: radii, y: radii }
    };
    let (first, last) = (rounded(0, 6.), rounded(2, 4.));
    let edges = [
        [49., 19., 110., 41.],
        [10., 39., 110., 61.],
        [10., 59., 41., 81.],
    ];
    let expected = [(edges[0], first), (edges[1], square), (edges[2], last)];
    assert_eq!(corners.collect::<Vec<_>>(), expected);
    let words = [
        [50., 20., 110., 40.],
        [10., 40., 110., 60.],
        [10., 60., 40., 80.],
    ];
    let holes = of(BLUE).map(|quad| quad.hole.edges);
    assert_eq!(holes.collect::<Vec<_>>(), words);
}

#[test]
fn a_run_asks_for_the_platforms_colour_by_its_own_node() {
    let mut marked = run(3, 0, vec![([0., 0., 60., 20.], [true; 2])]);
    marked.roles.background = 5;
    let of = |node, of, role, own| match (node, of, role) {
        (3, Use::Ground, 5) => Some([RED, BLUE]),
        (_, _, 0) => Some(own),
        _ => None,
    };
    let list = list(vec![marked]);
    for all in [false, true] {
        let page = page(&list, Colours { of: &of, all });
        assert_eq!(page.quads[1].colour, RED.to_be_bytes());
    }
}
