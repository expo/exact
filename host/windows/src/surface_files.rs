use super::{Canvases, Inbox, Sources};
use display::surface_worker::FileError;
use exact_gpu_surface::*;
use std::{ffi::c_void, sync::Arc};

#[path = "../../../game/surface/linux/src/files.rs"]
mod drawer;
#[path = "../../linux/src/desktop/surface/files.rs"]
mod window;

extern "C" fn signal(_: *mut c_void) {}
extern "C" fn release(context: *mut c_void) {
    // SAFETY: Host::new transferred this reference to the drawer.
    drop(unsafe { Arc::from_raw(context.cast::<Inbox>()) });
}

struct Files(std::path::PathBuf, String);
impl crate::Calls for Files {
    fn call(&mut self, source: &str, args: &[exact_plan::Value], answer: crate::Answer) {
        ().call(source, args, answer);
    }
}
impl Sources for Files {
    const NAMES: &'static [&'static str] = &[];
    fn preview_files(&self) -> Option<(std::path::PathBuf, String)> {
        Some((self.0.clone(), self.1.clone()))
    }
}

struct Editor(Option<std::fs::File>);
impl Surface for Editor {
    const ARGS: &'static [Arg] = &[Arg::string("source")];
    const PIPELINES: &'static [Pipeline] = &[];
    fn new(_: &mut Cx) -> Result<Self, Refusal> {
        Ok(Self(None))
    }
    fn args(&mut self, args: &Args, cx: &mut Cx) -> Result<(), Refusal> {
        self.0 = Some(cx.open_granted_file(args.string("source")?)?);
        Ok(())
    }
    fn device(&mut self, _: &mut Gpu<'_>) -> Result<(), Refusal> {
        Ok(())
    }
    fn draw(&mut self, _: &View, _: &mut Gpu<'_>) -> Result<Next, Refusal> {
        Ok(Next::Rest)
    }
}

fn editor(root: &std::path::Path, grants: &str) -> Runner<Editor> {
    let calls = Files(root.into(), grants.into());
    let canvases = Canvases::new(Arc::new(|| {}), &calls);
    let (live, _) = canvases.mount(1, 1, "editor".into(), vec![], 0);
    let host = window::Host::new(live.inbox.clone());
    let link = Link::new(Arc::new(|| {}));
    // SAFETY: The callback transfers an owned file. Keep its inbox alive through the last call.
    unsafe {
        let inbox = Arc::from_raw(host.context.cast::<Inbox>());
        let open = host.open_file;
        drawer::install(&link, move |name, len| {
            open(Arc::as_ptr(&inbox).cast_mut().cast(), name, len)
        });
    }
    Runner::new(|| {}, link, || Box::new(Boxes)).unwrap()
}

#[test]
fn empty_names_and_panics_are_refused() {
    let mut inbox = Inbox::default();
    inbox.open_file = Some(Arc::new(|name| {
        if name.is_empty() {
            return Err(FileError::Denied);
        }
        panic!("file opener failed")
    }));
    let host = window::Host::new(Arc::new(inbox));
    assert!((host.open_file)(host.context, "".as_ptr(), 0).is_null());
    assert!((host.open_file)(host.context, std::ptr::null(), 0).is_null());
    assert!((host.open_file)(host.context, b"x".as_ptr(), 1).is_null());
    (host.release)(host.context);
}

#[test]
fn captured_pixels_are_read_only_and_scoped_to_the_grant() {
    use std::io::{BufReader, Write};
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("modules/screen-capture");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("display.png");
    let mut options = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    let mut still = options.create_new(true).write(true).open(&path).unwrap();
    let mut png = png::Encoder::new(&mut still, 2, 1);
    png.set_color(png::ColorType::Rgb);
    let pixels = [255, 0, 0, 0, 0, 255];
    png.write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    let name = "app:/data/modules/screen-capture/display.png";
    let mut other = editor(root.path(), "fs.read app:/data/other");
    let mut granted = editor(root.path(), "fs.read app:/data/modules/screen-capture");
    let args = |name: &str| Args::default().with_string("source", name);
    assert!(other.args(&args(name)).unwrap_err().0.contains("fs.read"));
    assert!(granted
        .args(&args(
            "app:/data/modules/screen-capture/../screen-capture/display.png"
        ))
        .is_err());
    let missing = granted
        .args(&args("app:/data/modules/screen-capture/missing.png"))
        .unwrap_err();
    assert!(missing.0.contains("Cannot open"));
    granted.args(&args(name)).unwrap();
    let mut file = granted.surface.0.take().unwrap();
    assert!(file.write_all(b"x").is_err());
    let mut decoder = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
    let mut row = [0; 6];
    decoder.next_frame(&mut row).unwrap();
    assert_eq!(row, pixels);
    drop(decoder);
    drop(still);
    #[cfg(windows)]
    assert!(!path.exists());
}
