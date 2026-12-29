use crate::shown_file::{serve, Worker};
use tempfile::TempDir;
use windows::{
    core::{AgileReference, HSTRING},
    Storage::StorageFile,
    System::Launcher,
};

pub(super) struct Ready {
    file: AgileReference<StorageFile>,
    copy: TempDir,
}

impl Ready {
    /// The launcher needs the foreground window's apartment.
    pub(super) fn launch(self) {
        let launch = self
            .file
            .resolve()
            .and_then(|file| Launcher::LaunchFileAsync(&file));
        let copy = self.copy;
        let result = launch.and_then(|launched| {
            launched.when(move |answer| {
                if matches!(answer, Ok(true)) {
                    // The viewer may open the path after launch returns. Keep it until the window closes.
                    let _ = copy.keep();
                } else {
                    eprintln!("showFile: Windows declined the file");
                }
            })
        });
        if let Err(e) = result {
            eprintln!("showFile: {e}");
        }
    }
}

pub(super) fn worker(
    files: (std::path::PathBuf, String),
    post: impl Fn(u64, Ready) + Send + 'static,
) -> Worker {
    Worker::start(move |receive| {
        use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
        if let Err(e) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            eprintln!("showFile: {e}");
            return;
        }
        serve(receive, files, |token, path, copy| {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_path()))?.join()?;
            post(
                token,
                Ready {
                    file: AgileReference::new(&file)?,
                    copy,
                },
            );
            Ok(())
        });
        unsafe { RoUninitialize() }
    })
}
