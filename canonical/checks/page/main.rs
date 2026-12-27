//! Draws the first pages of apps to pictures, without what the canonical renderer refuses, which
//! it names. `canonical/README.md` says how to run it.
#[path = "../tests/support/device.rs"]
#[allow(dead_code)]
mod device;
#[path = "../../../painted/tests/support/mod.rs"]
mod support;

use device::Screen;
use exact_canonical::{Item, Page, Picture, Pictures, Scheme, Vectors, lower};
use exact_canonical_text::InterShaper;
use exact_core_engine::{CoreEngine, HostInputs};
use exact_engine_api::{Engine, Reply, Viewport};
use exact_painted::{Drawing, Figure, Read};
use exact_vector::{Catalogue, lower::lower_catalogue, shapes};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
    rc::Rc,
};
use support::{Harness, Mono};

/// A phone's screen, in points.
const VIEW: [u32; 2] = [393, 852];
const SCALE: u32 = 2;

/// The app's first page with its requests answered from the files in its `data/`.
fn open(app: &Path) -> Result<(Read, Vectors), String> {
    let plan = contract::compile_path(&app.join("app.contract")).map_err(|e| format!("{e:?}"))?;
    let vectors = vectors(&plan)?;
    let [width, height] = VIEW.map(|side| side as f32);
    let host = HostInputs {
        viewport: Viewport {
            width,
            height,
            font: 17.,
        },
        platform: Box::new(Mono),
        column: exact_core_plan::StyleColumn::Ios,
    };
    let mut engine = CoreEngine::new(plan, 1, host).map_err(|e| format!("{e:?}"))?;
    let driver = || {
        let shaper = Rc::new(RefCell::new(InterShaper::default()));
        exact_core_layout::driver_all_with_inline(shaper)
    };
    engine.set_tier2_layout_factory(Box::new(driver), Box::new(()));
    engine.open("/").map_err(|e| format!("{e:?}"))?;
    let mut session = Harness {
        engine,
        scene: Default::default(),
        last_revision: None,
    };
    session.sync_scene();
    // An answer may ask for more.
    for _ in 0..4 {
        for work in session.engine.take_work() {
            let Some(body) = answer(&app.join("data"), &work.url, &work.body) else {
                continue;
            };
            let headers = vec![("content-type".into(), "application/json".into())];
            let reply = Reply::Response {
                status: 200,
                headers,
                body,
            };
            session.engine.deliver(&work.capability, reply);
            session.sync_scene();
        }
    }
    Ok((exact_painted::read(session.snapshot())?, vectors))
}

/// The file named by a GraphQL operation or by the end of the URL.
fn answer(data: &Path, url: &str, body: &[u8]) -> Option<Vec<u8>> {
    let body = String::from_utf8_lossy(body);
    let operation = body.split("operationName\":\"").nth(1);
    let operation = operation.and_then(|rest| rest.split('"').next());
    let end = url.split('?').next()?.rsplit('/').next()?;
    let names = match operation {
        Some(name) => {
            let name = name.to_lowercase();
            [format!("{name}.json"), format!("{name}-1.json")]
        }
        None => [end.to_owned(), format!("{end}.json")],
    };
    names
        .iter()
        .find_map(|name| std::fs::read(data.join(name)).ok())
}

fn vectors(plan: &exact_plan::Plan) -> Result<Vectors, String> {
    let (records, refused) = lower_catalogue(plan, None, Catalogue::Desktop);
    for refused in refused {
        println!("  a vector: {}", refused.what);
    }
    let mut vectors = Vectors::default();
    for record in records {
        vectors.insert(record.site, shapes::Drawing::read(&record.encode()?)?);
    }
    Ok(vectors)
}

/// Two colours for a picture that would come from the network.
fn stand_in(source: &str) -> Picture {
    let seed = source.bytes().fold(7u32, |seed, byte| {
        seed.wrapping_mul(31).wrapping_add(byte.into())
    });
    let pixel = |x: u32, y: u32| {
        let shade = [0, 8, 16].map(|shift| 120 + (seed >> shift) % 100);
        let light = (x / 60 + y / 60) % 2 * 20;
        let [red, green, blue] = shade.map(|channel| (channel + light) as u8);
        [red, green, blue, 255]
    };
    let size @ [width, height] = [600, 800];
    let rows = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    Picture {
        size,
        pixels: rows.flat_map(|(x, y)| pixel(x, y)).collect(),
    }
}

fn main() {
    let out = std::env::var_os("EXACT_PAGES").expect("EXACT_PAGES names a folder for the pictures");
    let mut screen = Screen::open();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for app in std::env::args().skip(1) {
        println!("{app}");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
        let opened = std::panic::catch_unwind(|| open(&root.join(&app)));
        let (read, vectors) = match opened {
            Ok(Ok(opened)) => opened,
            Ok(Err(why)) => {
                println!("  does not open: {why}");
                continue;
            }
            Err(_) => continue,
        };
        let mut known = Pictures::default();
        let mut pictures: Vec<Picture> = vec![];
        let sources = read
            .display
            .iter()
            .filter_map(|d| match d.figure.as_deref() {
                Some(Figure::Picture(picture)) => Some(&picture.source),
                _ => None,
            });
        for source in sources.collect::<BTreeSet<_>>() {
            let picture = stand_in(source);
            known.insert(source, picture.size);
            pictures.push(picture);
        }
        let page = |list: &[Drawing]| {
            let scale = SCALE as f32;
            lower(list, &read.clippers, &known, &vectors, Scheme::Light, scale)
        };
        let mut refused: BTreeMap<String, usize> = BTreeMap::new();
        let mut drawn = read.display.clone();
        drawn.retain(|drawing| match page(std::slice::from_ref(drawing)) {
            Ok(_) => true,
            Err(why) => {
                let what = why.split(" yet;").next().unwrap_or(&why);
                let what = what.split("does not draw ").last().unwrap_or(what);
                *refused.entry(what.to_owned()).or_default() += 1;
                false
            }
        });
        for (what, count) in refused {
            println!("  {count} times {what}");
            *totals.entry(what).or_default() += count;
        }
        let page: Page = page(&drawn).unwrap();
        let count = |is: fn(&Item) -> bool| page.items.iter().filter(|item| is(item)).count();
        println!(
            "  drawn: {} boxes, {} glyphs, {} vector parts, {} pictures",
            count(|item| matches!(item, Item::Quad(_))),
            count(|item| matches!(item, Item::Glyph(_))),
            count(|item| matches!(item, Item::Outlined(_))),
            count(|item| matches!(item, Item::Image(_))),
        );
        let [width, height] = VIEW.map(|side| side * SCALE);
        let pixels = screen.draw([width, height], [255; 3], &page, &pictures, |_| [0, 0]);
        let file = std::fs::File::create(Path::new(&out).join(format!("{app}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
    }
    println!("in all: {totals:?}");
}
