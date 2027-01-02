//! The pictures of a window whose signed release gives way to another (LLP 1231.000 D30).
use super::*;

impl Cache {
    /// Whether the release that the window shows has no picture.
    pub fn empty(&self) -> bool {
        self.opening.inputs.empty()
    }

    /// Take the pictures of another release. A file can have other bytes under the same name.
    pub fn replace(&mut self, images: api::Images) {
        let mut opening = Opening::from(images);
        opening.scale = self.opening.scale;
        *self = Self {
            #[cfg(feature = "commands")]
            imports: std::mem::take(&mut self.imports),
            // Loads of the last release still end here.
            serial: self.serial,
            pending: self.pending,
            ..Self::with_codec(opening, self.events.clone(), self.codec.clone())
        };
    }
}

/// Two releases name a photo that this computer decodes on another thread. The decode of the first
/// one ends after the second release has asked for its own.
#[test]
fn seeded_a_replaced_release_cannot_finish_a_picture_of_the_next_one() {
    let images = || {
        let mut images = api::Images::default();
        let photo = include_bytes!("../../../tests/photos/quarters.heic").to_vec();
        images.files.insert("assets/a.heic".into(), photo);
        images
    };
    let codec = heif::Codec::decoding(|_, _| Err("no codec".into()));
    let mut opening = Opening::from(images());
    opening.scale = 2;
    let mut cache = Cache::with_codec(opening, mpsc::channel().0, codec);
    cache.start(&(), "assets/a.heic", (8, 8), &mut None);
    cache.replace(images());
    assert!(cache.current.is_empty());
    assert_eq!(cache.opening.device((8., 8.)), (16, 16));
    cache.start(&(), "assets/a.heic", (8, 8), &mut None);
    let url = || "assets/a.heic".to_string();
    cache.finish(url(), 1, Loaded::failed());
    assert!(matches!(cache.current[&url()], State::Pending(2)));
    assert!(cache.loads());
    cache.finish(url(), 2, Loaded::failed());
    assert!(matches!(cache.current[&url()], State::Failed(_)));
    assert!(!cache.loads());
}
