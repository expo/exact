use super::*;
use crate::view::{Part, Update, View};
use exact_uniform::{Bytes, Change, Encoded, Item, Picture, Quad, Shape, Sheet, State, To};

#[path = "../../../gpu/measurements/readback.rs"]
mod readback;

const SIZE: Size = Size {
    width: 600,
    height: 300,
};

/// The colour of each pixel that the host draws of these, as `0xRRGGBB`.
fn look(host: &mut Host, stages: &[Stage]) -> impl Fn(usize, usize) -> u32 + use<> {
    host.screens += 1;
    let texture = Handle::new(host.screens, 1);
    let desc = TextureDesc {
        size: SIZE,
        format: FORMAT,
        usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
        samples: SampleCount::One,
        layers: 0,
    };
    let view = Command::CreateTextureView(Handle::new(host.screens, 1), texture);
    let made = [Command::CreateTexture(texture, desc), view];
    let drawn = host.draw(SIZE, stages, |_| [0; 2], host.screens);
    let (mut frame, lacks) = drawn.unwrap();
    assert!(lacks.iter().all(|(_, lacks)| lacks.is_empty()));
    frame.commands.splice(0..0, made);
    let read = Command::ReadTexture { texture, into: 1 };
    frame.commands.push(read);
    let id = SubmissionId(1 << 40 | u64::from(host.screens));
    let pixels = readback::run(&mut host.device, id, &frame);
    move |x, y| {
        let at = (y * SIZE.width as usize + x) * 4;
        u32::from_be_bytes([0, pixels[at], pixels[at + 1], pixels[at + 2]])
    }
}

fn stage(level: Level, corner: [i32; 2], ground: Option<[u8; 3]>) -> Stage {
    Stage {
        level,
        corner,
        ground,
        asked: Default::default(),
        live: Default::default(),
    }
}

/// A page with one box.
fn page(edges: [f32; 4], [red, green, blue]: [u8; 3]) -> Page {
    let mut page = Page::of_pictures([].into_iter());
    page.items.push(Item::Quad(Quad {
        outer: Shape {
            edges,
            ..Default::default()
        },
        hole: Shape::default(),
        group: 0,
        colour: [red, green, blue, 255],
    }));
    page
}

fn patch(edges: [i32; 4], pixels: &[u32]) -> impl Iterator<Item = ([i32; 4], &[u32])> {
    std::iter::once((edges, pixels))
}

#[test]
fn a_frame_has_the_pages_and_what_the_host_drew_in_their_order() {
    let mut host = Host::new(HWND::default()).unwrap();
    let size = [SIZE.width, SIZE.height];
    let [first, paper, second] = [Level::Page(7), Level::Paper(0), Level::Page(8)];
    host.keep(&[first, paper, second]).unwrap();
    let red = page([200., 200., 300., 300.], [255, 0, 0]);
    host.tiles(first).show(&red).unwrap();
    let green = page([0., 0., 10., 10.], [0, 255, 0]);
    host.tiles(second).show(&green).unwrap();

    // It touches four pieces. Its pixels have a number each, but for one line, through which half of the
    // page shows.
    let number = |x: usize, y: usize| match y {
        5 => 0x8000_0080,
        _ => 0xff00_0000 | (y << 8 | x) as u32,
    };
    let numbers = (0..20).flat_map(|y| (0..30).map(move |x| number(x, y)));
    let numbers: Vec<u32> = numbers.collect();
    host.write(0, size, patch([240, 250, 270, 270], &numbers))
        .unwrap();
    let white = Some([255; 3]);
    let mut stages = [
        stage(first, [0; 2], white),
        stage(paper, [0; 2], None),
        stage(second, [-262, -260], None),
    ];
    let shown = look(&mut host, &stages);
    assert_eq!(shown(10, 10), 0xff_ffff);
    assert_eq!(shown(239, 250), 0xff_0000);
    for (x, y) in [(0, 0), (15, 6), (16, 5), (17, 7), (29, 9), (21, 19)] {
        let expected = match y {
            5 => 0x7f_0080,
            _ => (y << 8 | x) as u32,
        };
        assert_eq!(shown(240 + x, 250 + y), expected, "{x} {y}");
    }
    assert_eq!(shown(262, 260), 0x00_ff00);
    assert_eq!(shown(271, 269), 0x00_ff00);
    assert_eq!(shown(272, 269), 0xff_0000);

    // The next frame has what is written anew, and the rest as it was.
    host.write(0, size, patch([250, 250, 260, 260], &[0; 100]))
        .unwrap();
    let shown = look(&mut host, &stages);
    assert_eq!(shown(255, 251), 0xff_0000);
    assert_eq!(shown(260, 251), 1 << 8 | 20);

    // A ground hides what is under it.
    stages[2].ground = Some([0, 0, 255]);
    let shown = look(&mut host, &stages);
    assert_eq!([shown(240, 250), shown(262, 260)], [0x00_00ff, 0x00_ff00]);

    // Another paper has none of these.
    host.keep(&[first]).unwrap();
    host.keep(&[first, paper]).unwrap();
    host.write(0, size, [].into_iter()).unwrap();
    let shown = look(&mut host, &stages[..2]);
    assert_eq!(shown(241, 250), 0xff_0000);
}

struct NoPicture;

impl Encoded for NoPicture {
    fn decode(&self) -> Picture {
        Picture {
            size: [1; 2],
            pixels: Bytes::from(vec![0; 4]),
        }
    }
}

#[test]
fn a_page_shows_the_states_of_its_elements_until_they_end() {
    let mut view = View::<NoPicture>::open(0, || ()).unwrap();
    let mut shown = |page: Option<Page>, states: &[(State, u32)]| {
        let sheet = page.map(|page| Sheet {
            page,
            pictures: vec![],
            gone: vec![],
        });
        let part = Part {
            name: 1,
            sheet,
            corner: [0; 2],
            ground: Some([255; 3]),
        };
        let update = Update {
            size: [SIZE.width, SIZE.height],
            storeys: vec![crate::Storey {
                parts: vec![part],
                over: vec![],
            }],
            scrolled: vec![],
            states: states.to_vec(),
        };
        view.update(update).unwrap();
        let (host, stages) = view.parts();
        look(host, stages)(50, 50)
    };
    let red = || {
        let mut page = page([0., 0., 100., 100.], [255, 0, 0]);
        page.changes.push(Change {
            state: State::Over,
            element: 7,
            to: To::Colour(0..1, [0, 0, 255, 255]),
        });
        Some(page)
    };
    let over = [(State::Over, 7)];
    assert_eq!(shown(red(), &[]), 0xff0000);
    assert_eq!(shown(None, &over), 0x0000ff);
    assert_eq!(shown(red(), &over), 0x0000ff);
    assert_eq!(shown(None, &[(State::Held, 7)]), 0xff0000);
}
