//! Letters skip what other items need, and have the instances that they would have without that.
use super::*;
use crate::{Apart, Border, Fade, Pattern};
use exact_uniform_text::{Face, GlyphKey};

struct Dice(u64);

impl Dice {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        (self.0 >> 33) as usize % end
    }

    fn edges(&mut self) -> [f32; 4] {
        let [x, y, width, height] = [300, 300, 200, 90].map(|end| self.below(end) as f32);
        [x, y, x + 9. + width, y + 9. + height]
    }
}

/// Letters in groups and colours that change, with borders between them, and fades and views around them.
fn page(dice: &mut Dice, groups: usize) -> Page {
    let mut page = Page {
        groups: vec![Group::PAGE],
        ..Page::default()
    };
    for node in 1..groups {
        let radius = [0., 0., 5.][dice.below(3)];
        page.groups.push(Group {
            node: node as u32,
            within: dice.below(node),
            clip: dice.edges(),
            corners: Corners {
                x: [radius; 4],
                y: [radius; 4],
            },
            scrolls: dice.below(2) == 0,
        });
    }
    let (mut group, mut colour) = (0, [0, 0, 0, 255]);
    for nth in 0..4 * groups + 200 {
        if dice.below(if groups > 99 { 2 } else { 9 }) == 0 {
            group = dice.below(groups) as u32;
        }
        if dice.below(9) == 0 {
            colour[0] = dice.below(3) as u8;
        }
        if dice.below(9) == 0 {
            let outer = Shape {
                edges: dice.edges(),
                ..Shape::default()
            };
            let mut inner = outer;
            inner.edges[3] -= 2.;
            page.items.push(Item::Border(page.borders.len() as u32));
            page.borders.push(Border {
                outer,
                inner,
                colours: [colour; 4],
                patterns: [Pattern::Dashed; 4],
                group,
            });
            continue;
        }
        if dice.below(40) == 0 {
            page.fades.push(Fade {
                items: nth..nth + 1 + dice.below(5),
                opacity: 128,
                group,
            });
        }
        if dice.below(40) == 0 {
            page.apart.push(Apart {
                node: 1,
                over: nth,
                group: 0,
            });
        }
        let size = [16f32, 90.][dice.below(2)];
        page.items.push(Item::Glyph(Glyph {
            key: GlyphKey {
                face: Face::of(400),
                glyph: dice.below(60) as u16,
                size: size.to_bits(),
                scale: 1f32.to_bits(),
                quarter: 0,
            },
            origin: [dice.below(400) as i32, dice.below(400) as i32],
            group,
            colour,
        }));
    }
    // One fade is in another or after it.
    let mut ends = vec![page.items.len()];
    for fade in &mut page.fades {
        while ends.len() > 1 && ends.last().is_some_and(|end| *end <= fade.items.start) {
            ends.pop();
        }
        fade.items.end = fade.items.end.min(*ends.last().unwrap());
        ends.push(fade.items.end);
    }
    page
}

/// The same with each letter as a shade of one mask, which looks the same.
fn shaded(page: &Page) -> Page {
    let mut page = page.clone();
    for item in &mut page.items {
        let Item::Glyph(glyph) = *item else { continue };
        *item = Item::Shade(page.shades.len() as u32);
        page.shades.push(Shade {
            masks: vec![(MaskKey::Glyph(glyph.key), glyph.origin)],
            images: vec![],
            group: glyph.group,
            colour: glyph.colour,
        });
    }
    page
}

#[test]
fn letters_have_the_instances_of_other_items() {
    let (mut textures, mut rooms) = (0, 0);
    for seed in 0..40 {
        let page = page(&mut Dice(seed), [12, 600][usize::from(seed % 20 == 0)]);
        let shaded = shaded(&page);
        let [(ours, atlas), (theirs, _)] = [&page, &shaded].map(|page| {
            let mut atlas = Atlas::open(256);
            let made = Instances::of(page, &mut atlas, &mut vec![], vec![]).unwrap();
            (made, atlas)
        });
        assert!(ours.data == theirs.data, "{seed}");
        let marks = |made: &Instances| -> Vec<_> {
            let marks = made.marks.iter();
            marks.map(|mark| (mark.edges, mark.hash)).collect()
        };
        assert_eq!(marks(&ours), marks(&theirs), "{seed}");
        assert_eq!(ours.chunks.len(), theirs.chunks.len(), "{seed}");
        for (a, b) in ours.chunks.iter().zip(&theirs.chunks) {
            let place = |of: &Chunk| (of.instances.clone(), of.group, of.mover, of.bounds);
            assert_eq!(place(a), place(b), "{seed}");
            assert!(
                a.shows == b.shows && (a.fade, a.over) == (b.fade, b.over),
                "{seed}"
            );
        }
        textures = textures.max(atlas.textures());
        rooms = rooms.max(ours.rooms.len());
    }
    assert!(textures > 1 && rooms > 1, "{textures} {rooms}");
}
