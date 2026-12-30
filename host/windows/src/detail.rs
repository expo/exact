//! How large the page draws each picture, for readers that reduce it while decoding
//! (LLP 1271.003 D1).
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Sources are remembered up to this many, then forgotten together.
const MOST: usize = 4096;

#[derive(Default)]
struct Drawn {
    /// The largest box of the source, in device pixels.
    size: (u32, u32),
    /// The size that the page holds, while a larger box would get more pixels.
    held: Option<(u32, u32)>,
    /// The page has been woken to ask for them.
    woken: bool,
}

impl Drawn {
    fn wants(&self) -> bool {
        let less = |(w, h): (u32, u32)| w < self.size.0 || h < self.size.1;
        self.held.is_some_and(less)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Detail {
    drawn: Arc<Mutex<HashMap<String, Drawn>>>,
    #[cfg(all(windows, feature = "uniform"))]
    pub files: crate::uniform::Files,
}

impl Detail {
    /// The page draws `source` in a box of `size`. Whether the page has to be woken to ask
    /// for a larger picture.
    #[cfg(any(feature = "artwork", test))]
    pub(crate) fn drawn(&self, source: &str, size: (u32, u32)) -> bool {
        let mut all = self.drawn.lock().unwrap();
        let drawn = Self::record(&mut all, source, size);
        drawn.wants() && !std::mem::replace(&mut drawn.woken, true)
    }

    #[cfg(any(feature = "artwork", test))]
    fn record<'a>(
        all: &'a mut HashMap<String, Drawn>,
        source: &str,
        size: (u32, u32),
    ) -> &'a mut Drawn {
        if !all.contains_key(source) {
            if all.len() >= MOST {
                all.clear();
            }
            all.insert(source.to_owned(), Drawn::default());
        }
        let drawn = all.get_mut(source).unwrap();
        drawn.size = (drawn.size.0.max(size.0), drawn.size.1.max(size.1));
        drawn
    }

    #[cfg(feature = "provider-images")]
    pub(crate) fn measure(
        &self,
        art: &crate::Artwork,
        scene: &exact_scene::Snapshot,
        images: &[exact_core_engine::ImageNodeRow],
        (x, y): (f32, f32),
    ) {
        use exact_linux_api::providers::Saved;
        let Some(decoders) = &art.decoders else {
            return;
        };
        let saved = images.iter().filter(|row| {
            Saved::owner(&row.source).is_some_and(|name| decoders.0.contains_key(name))
        });
        let mut all = self.drawn.lock().unwrap();
        // Share the largest box in this layout, without carrying either axis
        // over from a different display.
        for row in saved.clone() {
            if let Some(drawn) = all.get_mut(&row.source) {
                drawn.size = (0, 0);
            }
        }
        for row in saved {
            let Some(item) = scene.item(row.node) else {
                continue;
            };
            let size = match row.fit {
                4 => (u32::MAX, u32::MAX),
                _ => (
                    (item.node.width * x).round() as u32,
                    (item.node.height * y).round() as u32,
                ),
            };
            Self::record(&mut all, &row.source, size);
        }
    }

    /// The box to decode for, once the page has drawn it.
    pub(crate) fn cover(&self, source: &str) -> Option<(u32, u32)> {
        let all = self.drawn.lock().unwrap();
        all.get(source).map(|drawn| drawn.size)
    }

    /// Whether the page holds a picture of `source` that is too small for its box.
    pub(crate) fn wants(&self, source: &str) -> bool {
        self.drawn
            .lock()
            .unwrap()
            .get(source)
            .is_some_and(Drawn::wants)
    }

    /// No page draws `source` again.
    pub(crate) fn forget(&self, source: &str) {
        self.drawn.lock().unwrap().remove(source);
    }

    /// The page takes a picture of `source`.
    pub(crate) fn gives(&self, source: &str, shown: &crate::picture::Shown) {
        self.holds(source, shown.held);
        #[cfg(all(windows, feature = "uniform"))]
        if let Some(file) = &shown.file {
            self.files.give(source, file);
        }
    }

    /// The page now holds `size` pixels of `source`. `None` for all that it can get.
    pub(crate) fn holds(&self, source: &str, size: Option<(u32, u32)>) {
        let mut all = self.drawn.lock().unwrap();
        if let Some(size) = size {
            let drawn = all.entry(source.to_owned()).or_default();
            (drawn.held, drawn.woken) = (Some(size), false);
        } else if let Some(drawn) = all.get_mut(source) {
            drawn.held = None;
        }
    }
}
