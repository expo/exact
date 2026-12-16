use super::*;
use exact_engine_api::{DrawBox, DrawIdentity, DrawList};

#[test]
fn seeded_canvas_reuses_the_painter_only_within_one_recorder() {
    let mut drawing = CanvasDrawing {
        identity: DrawIdentity {
            session: 1,
            incarnation: DrawSession::new(1).advance().stamp().clone(),
            node: 7,
            generation: 1,
            version: 1,
        },
        content: DrawBox {
            x: 0.,
            y: 0.,
            width: 10.,
            height: 6.,
        },
        scale: 1.5,
        revision: 1,
        reset: true,
        list: DrawList {
            lists: vec![vec![]],
            wants_frame: false,
        },
    };
    let mut layers = Backings::default();
    let mut painter = |[width, height]: [u32; 2]| -> Result<Render, String> {
        assert_eq!([width, height], [15, 9]);
        let mut count = 0;
        Ok(Box::new(move |_| {
            count += 1;
            Ok(api::Raster {
                width,
                height,
                rgba: vec![count; 15 * 9 * 4],
            })
        }))
    };
    for (generation, reset, expected) in [(1, true, 1), (1, false, 2), (1, true, 1), (2, true, 1)] {
        drawing.identity.generation = generation;
        drawing.reset = reset;
        update(&mut layers, &mut painter, &drawing).unwrap();
        assert_eq!(layers[&(7, generation)].1.rgba[0], expected);
        drawing.revision += 1;
    }
    drawing.list.lists.clear();
    update(&mut layers, &mut painter, &drawing).unwrap();
    assert!(!layers.contains_key(&(7, 2)));
    assert!(layers.contains_key(&(7, 1)));
    drawing.list.lists.push(vec![]);
    drawing.scale = f64::MAX;
    assert!(update(&mut layers, &mut painter, &drawing).is_err());
    drawing.scale = 1.5;
    let mut short = |_| -> Result<Render, String> {
        Ok(Box::new(|_| {
            Ok(api::Raster {
                width: 15,
                height: 9,
                rgba: vec![],
            })
        }))
    };
    assert!(update(&mut layers, &mut short, &drawing).is_err());
}
