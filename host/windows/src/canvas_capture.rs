//! PNG export of one mounted Rust surface (LLP 1009).
use crate::{Host, Sources};
use display::surface_worker::Snapshot;
use exact_fs::{AppDirectories, FsError};
use exact_grants::GrantSet;
use std::sync::{mpsc, Arc};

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
        self.write(files.prepare_atomic(grants, path)?, None)
    }

    fn write(
        self,
        target: exact_fs::AtomicTarget,
        clip: Option<[f32; 4]>,
    ) -> Result<[u32; 2], FsError> {
        let frame = self
            .0
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| FsError::Unavailable("The canvas did not supply a frame.".into()))?;
        save(target, &frame, clip)
    }
}

fn save(
    target: exact_fs::AtomicTarget,
    frame: &Snapshot,
    clip: Option<[f32; 4]>,
) -> Result<[u32; 2], FsError> {
    let [w, h] = frame.size;
    let mut crop = Vec::new();
    let (bytes, width, height) = if let Some([x, y, width, height]) = clip {
        let pixels = |f: f32, n: u32| ((f * n as f32).round() as u32).clamp(1, n);
        let width = pixels(width, w);
        let height = pixels(height, h);
        let x = ((x * w as f32).round() as u32).min(w - width);
        let y = ((y * h as f32).round() as u32).min(h - height);
        for row in frame
            .rgba
            .chunks_exact(w as usize * 4)
            .skip(y as usize)
            .take(height as usize)
        {
            crop.extend_from_slice(&row[x as usize * 4..(x + width) as usize * 4]);
        }
        (crop.as_slice(), width, height)
    } else {
        (&*frame.rgba, w, h)
    };
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let failure = |e: png::EncodingError| FsError::Io(e.to_string());
    let mut writer = encoder.write_header().map_err(failure)?;
    // PNG stores straight alpha. The drawer blends with premultiplied channels.
    let rgba = straight(bytes);
    writer.write_image_data(&rgba).map_err(failure)?;
    writer.finish().map_err(failure)?;
    target.write(&data)?;
    Ok([width, height])
}

fn straight(bytes: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let mut rgba = std::borrow::Cow::Borrowed(bytes);
    if rgba.chunks_exact(4).any(|p| p[3] != 0 && p[3] != 255) {
        for p in rgba.to_mut().chunks_exact_mut(4) {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    rgba
}

struct Request {
    node: u32,
    generation: u32,
    path: String,
    clip: Option<[u32; 4]>,
    size: [f32; 2],
    read: Option<CanvasRead>,
}
type Files = ([std::path::PathBuf; 3], String);
type Outcome = Result<[u32; 2], (&'static str, String)>;

fn files((roots, lines): &Files) -> Result<(AppDirectories, GrantSet), FsError> {
    let grants = GrantSet::parse(lines).map_err(FsError::failed)?;
    let [root, cache, tmp] = roots;
    for folder in roots {
        std::fs::create_dir_all(folder).map_err(|e| FsError::from_io("canvas folder", e))?;
    }
    Ok((AppDirectories::new(root, cache, tmp)?, grants))
}

fn failure(e: FsError) -> (&'static str, String) {
    let name = match e {
        FsError::Denied { .. }
        | FsError::OutsideRoot(_)
        | FsError::InvalidArgument(_)
        | FsError::PermissionDenied(_) => "NotAllowedError",
        FsError::Unavailable(_) => "InvalidStateError",
        _ => "UnknownError",
    };
    (name, e.to_string())
}

impl Request {
    fn save(&mut self, folders: Option<&Files>) -> Outcome {
        let folders =
            folders.ok_or_else(|| ("InvalidStateError", "The app has no file folder.".into()))?;
        let (files, grants) = files(folders).map_err(failure)?;
        let target = files
            .prepare_atomic(&grants, &self.path)
            .map_err(|e| ("NotAllowedError", e.to_string()))?;
        let read = self
            .read
            .take()
            .ok_or_else(|| ("InvalidStateError", "The canvas is not drawing.".into()))?;
        let clip = if let Some(bits) = self.clip {
            let [w, h] = self.size;
            let [x, y, a, b] = bits.map(f32::from_bits);
            if !(x >= 0. && y >= 0. && a > 0. && b > 0. && x + a <= w && y + b <= h) {
                return Err((
                    "IndexSizeError",
                    "The clip must be inside the canvas.".into(),
                ));
            }
            Some([x / w, y / h, a / w, b / h])
        } else {
            None
        };
        read.write(target, clip).map_err(failure)
    }
    fn deliver<C: Sources>(self, host: &mut Host<C>, result: Outcome) -> Result<(), String> {
        let (size, error, message) = match result {
            Ok(size) => (size, "", String::new()),
            Err((name, message)) => ([0, 0], name, message),
        };
        host.surface_engine().surface_capture(
            self.node,
            self.generation,
            &self.path,
            size,
            error,
            &message,
        )?;
        host.settle()
    }
}

pub(super) struct Writer {
    send: mpsc::Sender<Request>,
    ready: mpsc::Receiver<(Request, Outcome)>,
}

impl Writer {
    pub fn new(folders: Option<Files>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (send, requests) = mpsc::channel::<Request>();
        let (done, ready) = mpsc::channel();
        std::thread::spawn(move || {
            for mut request in requests {
                let result = request.save(folders.as_ref());
                if done.send((request, result)).is_err() {
                    break;
                }
                wake();
            }
        });
        Self { send, ready }
    }
    pub fn drain<C: Sources>(&self, host: &mut Host<C>) -> Result<(), String> {
        while let Ok((request, result)) = self.ready.try_recv() {
            request.deliver(host, result)?;
        }
        Ok(())
    }
}

impl crate::surfaces::Canvases {
    pub fn capture<C: Sources>(&self, host: &mut Host<C>) {
        for (node, generation, capture) in host.take_captures() {
            let size = host
                .presented()
                .and_then(|p| p.controls.iter().find(|c| c.node == node))
                .map_or([0., 0.], |c| [c.rect.w as f32, c.rect.h as f32]);
            let request = Request {
                node,
                generation,
                path: capture.path,
                clip: capture.clip,
                size,
                read: self.read(node, generation).map(CanvasRead),
            };
            let _ = self.writer.send.send(request);
        }
    }
}

#[cfg(test)]
impl Writer {
    /// Stand in for the Vulkan drawer. The real file writer signals each completion.
    pub fn intercept(&mut self, root: std::path::PathBuf) -> impl Fn() {
        let (wake, woken) = mpsc::channel();
        *self = Self::new(
            Some((
                ["data", "cache", "tmp"].map(|name| root.join(name)),
                "fs.write app:/tmp".into(),
            )),
            Arc::new(move || wake.send(()).unwrap()),
        );
        let (send, requests) = mpsc::channel();
        let writer = std::mem::replace(&mut self.send, send);
        move || {
            let mut request = requests.try_recv().expect("the command reached the writer");
            assert!(request.read.is_some());
            let (send, read) = mpsc::channel();
            send.send(Snapshot {
                size: [120, 40],
                rgba: vec![255; 120 * 40 * 4].into(),
            })
            .unwrap();
            request.read = Some(CanvasRead(read));
            writer.send(request).unwrap();
            woken
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
        }
    }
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
        assert!(files
            .prepare_atomic(&grants, "app:/data/meter.png")
            .is_err());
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
        assert!(files
            .prepare_atomic(&grants, "app:/tmp/../meter.png")
            .is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    #[test]
    fn binary_alpha_borrows_pixels() {
        assert!(matches!(
            straight(&[0, 0, 0, 0, 1, 2, 3, 255]),
            std::borrow::Cow::Borrowed(_)
        ));
    }
    #[test]
    fn disconnected_reader_checks_path_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let files = AppDirectories::new(&root, &root, &root).unwrap();
        let grants = GrantSet::parse("fs.write app:/tmp").unwrap();
        let error = |path: &str| {
            let (_, read) = std::sync::mpsc::channel();
            CanvasRead(read).save(&files, &grants, path).unwrap_err()
        };
        assert!(matches!(error("app:/tmp/a.png"), FsError::Unavailable(_)));
        assert!(matches!(error("app:/data/a.png"), FsError::Denied { .. }));
        assert!(!matches!(
            error("app:/tmp/../a.png"),
            FsError::Unavailable(_)
        ));
    }
}
