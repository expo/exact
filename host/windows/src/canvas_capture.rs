//! PNG export of one mounted Rust surface (LLP 1009).
use display::surface_worker::Snapshot;
use exact_fs::{AppDirectories, FsError};
use exact_grants::GrantSet;

/// A read queued on the drawer's thread. Finish it on the file writer.
pub struct CanvasRead(std::sync::mpsc::Receiver<Snapshot>);

impl<C: crate::Sources> crate::Display<C> {
    /// Request the next completed drawing after dispatching the action's arguments.
    pub fn read_canvas(&self, node: u32, generation: u32) -> Option<CanvasRead> {
        self.view.surfaces.read(node, generation).map(CanvasRead)
    }
}

impl CanvasRead {
    /// Wait off the window thread and publish the complete PNG under the app's grant.
    pub fn save(
        self,
        files: &AppDirectories,
        grants: &GrantSet,
        path: &str,
    ) -> Result<[u32; 2], FsError> {
        let frame = self
            .0
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| FsError::Unavailable("The canvas did not supply a frame.".into()))?;
        save(files, grants, path, &frame)
    }
}

fn save(
    files: &AppDirectories,
    grants: &GrantSet,
    path: &str,
    frame: &Snapshot,
) -> Result<[u32; 2], FsError> {
    let target = files.prepare_atomic(grants, path)?;
    let [width, height] = frame.size;
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let failure = |e: png::EncodingError| FsError::Io(e.to_string());
    let mut writer = encoder.write_header().map_err(failure)?;
    // PNG stores straight alpha. The drawer blends with premultiplied channels.
    let mut rgba = std::borrow::Cow::Borrowed(&*frame.rgba);
    if rgba.chunks_exact(4).any(|p| p[3] != 255) {
        for p in rgba.to_mut().chunks_exact_mut(4) {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    writer.write_image_data(&rgba).map_err(failure)?;
    writer.finish().map_err(failure)?;
    target.write(&data)?;
    Ok(frame.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn png_keeps_physical_pixels_and_alpha_and_respects_the_write_grant() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let files = AppDirectories::new(&root, &root, &root).unwrap();
        let grants = GrantSet::parse("fs.write app:/tmp").unwrap();
        let frame = Snapshot {
            size: [4, 1],
            rgba: [
                40, 180, 90, 255, 40, 180, 90, 255, 40, 180, 90, 255, 64, 32, 0, 128,
            ]
            .into(),
        };
        let path = root.join("meter.png");
        assert!(save(&files, &grants, "app:/data/meter.png", &frame).is_err());
        assert!(!path.exists());
        let (send, recv) = std::sync::mpsc::channel();
        send.send(frame.clone()).unwrap();
        assert_eq!(
            CanvasRead(recv)
                .save(&files, &grants, "app:/tmp/meter.png")
                .unwrap(),
            [4, 1]
        );
        let bytes = std::fs::read(&path).unwrap();
        let mut reader = png::Decoder::new(BufReader::new(Cursor::new(&bytes)))
            .read_info()
            .unwrap();
        let mut pixels = [0; 16];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (4, 1));
        assert_eq!(&pixels[..12], &frame.rgba[..12]);
        assert_eq!(&pixels[12..], &[128, 64, 0, 128]);
        assert!(save(&files, &grants, "app:/tmp/../meter.png", &frame).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
