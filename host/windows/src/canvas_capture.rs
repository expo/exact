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
}

type Files = ([std::path::PathBuf; 3], String);
type Failure = (&'static str, String);
type Outcome = Result<[u32; 2], Failure>;
type Drawing = Result<(CanvasRead, Option<[f32; 4]>), Failure>;

struct Destination {
    roots: [std::path::PathBuf; 3],
    grants: GrantSet,
}

fn files(roots: &[std::path::PathBuf; 3]) -> Result<AppDirectories, FsError> {
    let [root, cache, tmp] = roots;
    for folder in roots {
        std::fs::create_dir_all(folder).map_err(|e| FsError::from_io("canvas folder", e))?;
    }
    AppDirectories::new(root, cache, tmp)
}

fn failure(e: FsError) -> Failure {
    let name = match e {
        FsError::Denied { .. } => "NotAllowedError",
        FsError::Unavailable(_) => "InvalidStateError",
        _ => "UnknownError",
    };
    (name, e.to_string())
}

impl Request {
    fn save(&self, destination: &Destination, drawing: Drawing) -> Outcome {
        let (read, clip) = drawing?;
        let files = files(&destination.roots).map_err(failure)?;
        let target = files
            .prepare_atomic(&destination.grants, &self.path)
            .map_err(|e| {
                let folder = self
                    .path
                    .rsplit_once('/')
                    .map_or(&*self.path, |(dir, _)| dir);
                let (name, message) = failure(e);
                (name, format!("Cannot save in {folder}. {message}"))
            })?;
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
    destination: Result<Arc<Destination>, Failure>,
    send: mpsc::Sender<(Request, Drawing)>,
    ready: mpsc::Receiver<(Request, Outcome)>,
}

impl Writer {
    pub fn new(folders: Option<Files>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (send, requests) = mpsc::channel::<(Request, Drawing)>();
        let (done, ready) = mpsc::channel();
        let destination = folders
            .ok_or_else(|| ("InvalidStateError", "The app has no file folder.".into()))
            .and_then(|(roots, lines)| {
                let grants = GrantSet::parse(&lines).map_err(|e| ("UnknownError", e))?;
                Ok(Arc::new(Destination { roots, grants }))
            });
        let writer = Self {
            destination: destination.clone(),
            send,
            ready,
        };
        std::thread::spawn(move || {
            for (request, drawing) in requests {
                let result = destination
                    .as_deref()
                    .map_err(Clone::clone)
                    .and_then(|d| request.save(d, drawing));
                if done.send((request, result)).is_err() {
                    break;
                }
                wake();
            }
        });
        writer
    }

    fn drawing(
        &self,
        path: &str,
        clip: Option<[u32; 4]>,
        size: [f32; 2],
        read: impl FnOnce() -> Option<CanvasRead>,
    ) -> Drawing {
        let grants = &self.destination.as_ref().map_err(Clone::clone)?.grants;
        if let Some(message) = exact_grants::app_path_refusal("captureScreenshot", path) {
            return Err(("UnknownError", message));
        }
        if path.ends_with('/')
            || !["app:/data/", "app:/tmp/", "app:/cache/"]
                .iter()
                .any(|root| path.starts_with(root))
        {
            return Err((
                "UnknownError",
                "Choose a file below app:/data, app:/cache or app:/tmp.".into(),
            ));
        }
        exact_fs::admit(
            grants,
            &exact_grants::Operation::FsWrite { path: path.into() },
        )
        .map_err(failure)?;
        let clip = if let Some(bits) = clip {
            let [w, h] = size;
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
        let read =
            read().ok_or_else(|| ("InvalidStateError", "The canvas is not drawing.".into()))?;
        Ok((read, clip))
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
                .snapshot()
                .item(node)
                .map_or([0., 0.], |i| [i.node.width, i.node.height]);
            let drawing = self.writer.drawing(&capture.path, capture.clip, size, || {
                self.read(node, generation).map(CanvasRead)
            });
            let request = Request {
                node,
                generation,
                path: capture.path,
            };
            let _ = self.writer.send.send((request, drawing));
        }
    }
}

#[cfg(test)]
impl Writer {
    /// Stand in for the Vulkan drawer. The real file writer signals each completion.
    pub fn intercept(&mut self, root: std::path::PathBuf) -> impl Fn(bool) {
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
        move |expected| {
            let (request, drawing) = requests.try_recv().expect("the command reached the writer");
            assert_eq!(drawing.is_ok(), expected);
            let drawing = drawing.map(|(_, clip)| {
                let (send, read) = mpsc::channel();
                send.send(Snapshot {
                    size: [120, 40],
                    rgba: (0..120 * 40)
                        .flat_map(|i| {
                            [
                                if i % 120 < 60 { 10 } else { 20 },
                                if i / 120 < 20 { 30 } else { 40 },
                                0,
                                255,
                            ]
                        })
                        .collect(),
                })
                .unwrap();
                (CanvasRead(read), clip)
            });
            writer.send((request, drawing)).unwrap();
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

    fn outcome(path: &str, clip: Option<[f32; 4]>) -> Failure {
        let dir = tempfile::tempdir().unwrap();
        let writer = Writer::new(
            Some((
                ["data", "cache", "tmp"].map(|name| dir.path().join(name)),
                "fs.write app:/tmp".into(),
            )),
            Arc::new(|| {}),
        );
        let (_, rx) = mpsc::channel();
        let drawing = writer.drawing(path, clip.map(|v| v.map(f32::to_bits)), [60., 20.], || {
            assert!(clip.is_none() && path.starts_with("app:/tmp/") && !path.contains(".."));
            Some(CanvasRead(rx))
        });
        writer
            .send
            .send((
                Request {
                    node: 1,
                    generation: 1,
                    path: path.into(),
                },
                drawing,
            ))
            .unwrap();
        writer
            .ready
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .1
            .unwrap_err()
    }

    #[test]
    fn missing_folder_names_the_destination() {
        let (name, message) = outcome("app:/tmp/sub/shot.png", None);
        assert_eq!(name, "UnknownError", "{message}");
        assert!(message.contains("app:/tmp/sub."), "{message}");
    }

    #[test]
    fn invalid_clip_and_failed_frame_have_distinct_errors() {
        let path = "app:/tmp/shot.png";
        assert_eq!(outcome(path, Some([41., 0., 20., 20.])).0, "IndexSizeError");
        assert_eq!(outcome(path, None).0, "InvalidStateError");
        assert_eq!(outcome("app:/tmp/../shot.png", None).0, "UnknownError");
        assert_eq!(
            failure(FsError::PermissionDenied("disk".into())).0,
            "UnknownError"
        );
    }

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
