// Compiled in place of the installed screen reader for authored tests.
use super::api::{CaptureScreensArgs, Context, Operations, ReleaseScreensArgs, Snapshot, Still};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Provider {
    held: Option<PathBuf>,
    calls: u32,
}

impl Provider {
    fn release(&mut self) -> Result<bool, String> {
        let Some(path) = &self.held else {
            return Ok(false);
        };
        fs::remove_file(path).map_err(|e| e.to_string())?;
        self.held = None;
        Ok(true)
    }

    fn take(&mut self, directory: &Path, folder: &Path) -> Result<Snapshot, String> {
        self.release()?;
        let image = fs::read(directory.join("display.png")).map_err(|_| {
            r#"captureScreens requires `answer call "captureScreens" with {"image":"display.png"}` first in the test."#.to_string()
        })?;
        // The driver decodes the PNG before opening the window.
        let size = image.get(16..24).ok_or("Missing display dimensions")?;
        let width = f64::from(u32::from_be_bytes(size[..4].try_into().unwrap()));
        let height = f64::from(u32::from_be_bytes(size[4..].try_into().unwrap()));
        self.calls += 1;
        let name = format!("{}-0.png", self.calls);
        let file = folder.join(&name);
        fs::create_dir_all(folder)
            .and_then(|()| fs::write(&file, image))
            .map_err(|e| e.to_string())?;
        self.held = Some(file);
        Ok(Snapshot {
            left: 0.,
            top: 0.,
            width,
            height,
            pointer_x: width / 2.,
            pointer_y: height / 2.,
            displays: vec![Still {
                image: format!("app:/data/modules/screen-capture/{name}"),
                left: 0.,
                top: 0.,
                width,
                height,
                scale: 1.,
                primary: true,
            }],
        })
    }
}

impl Operations for Provider {
    fn capture_screens(
        &mut self,
        context: &Context,
        _: CaptureScreensArgs,
    ) -> Result<Snapshot, String> {
        let directory = std::env::var_os("EXACT_TEST_DIRECTORY").ok_or("Missing test directory")?;
        self.take(Path::new(&directory), context.data_dir()?)
    }

    fn release_screens(&mut self, _: &Context, _: ReleaseScreensArgs) -> Result<bool, String> {
        self.release()
    }
}
