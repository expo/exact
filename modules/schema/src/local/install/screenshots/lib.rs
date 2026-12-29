//! Copy a file into the Screenshots folder that Windows selects for this user.
use super::api::windows_sys::Win32::{
    Globalization::lstrlenW,
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath, KF_FLAG_CREATE},
};
use super::api::{copy_screenshot, Context, Operations, SaveScreenshotArgs, READS};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};

#[derive(Default)]
pub struct Provider;

impl Operations for Provider {
    fn save_screenshot(
        &mut self,
        context: &Context,
        args: SaveScreenshotArgs,
    ) -> Result<String, String> {
        // The module's own folder is app:/data/modules/screenshots.
        let app = context
            .data_dir()?
            .ancestors()
            .nth(2)
            .ok_or("Missing app data folder")?;
        let created = copy_screenshot(app, READS, &args.path, &args.destination, screenshots)?;
        Ok(if created { "saved" } else { "exists" }.into())
    }
}

fn screenshots() -> Result<PathBuf, String> {
    let mut path = null_mut();
    // The shell returns a terminated UTF-16 string on success. Free its buffer even on failure.
    unsafe {
        let result = SHGetKnownFolderPath(
            &FOLDERID_Screenshots,
            KF_FLAG_CREATE as u32,
            null_mut(),
            &mut path,
        );
        let folder = if result < 0 || path.is_null() {
            Err(format!(
                "Windows could not open Screenshots (0x{result:08x})"
            ))
        } else {
            let units = std::slice::from_raw_parts(path, lstrlenW(path) as usize);
            Ok(PathBuf::from(OsString::from_wide(units)))
        };
        CoTaskMemFree(path.cast());
        folder
    }
}
