use windows::Win32::{
    Foundation::HANDLE,
    System::{StationsAndDesktops::*, Threading::*},
};
use windows_core::{Owned, Result, HSTRING, PCWSTR};

struct Restore(HDESK, Owned<HDESK>, HSTRING);

impl AsRef<HSTRING> for Restore {
    fn as_ref(&self) -> &HSTRING {
        &self.2
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        unsafe {
            let _ = SetThreadDesktop(self.0);
        }
    }
}

/// Whether this thread, and so the window it finds, is on the desktop that the test made.
pub fn private(made: &HSTRING) -> Result<bool> {
    let mut name = [0u16; 128];
    unsafe {
        let desktop = HANDLE(GetThreadDesktop(GetCurrentThreadId())?.0);
        let (into, bytes) = (name.as_mut_ptr().cast(), size_of_val(&name) as u32);
        GetUserObjectInformationW(desktop, UOI_NAME, Some(into), bytes, None)?;
    }
    Ok(name.split(|&unit| unit == 0).next() == Some(&made[..]))
}

pub fn enter() -> Result<impl Drop + AsRef<HSTRING>> {
    // Keep the focus and pixel checks on a desktop the user never sees.
    let thread = unsafe { GetCurrentThreadId() };
    let prior = unsafe { GetThreadDesktop(thread)? };
    let name = HSTRING::from(format!("ExactReflow{}x{thread}", std::process::id()));
    let desktop = unsafe {
        Owned::new(CreateDesktopW(
            &name,
            PCWSTR::null(),
            None,
            Default::default(),
            DESKTOP_CREATEWINDOW.0
                | DESKTOP_CREATEMENU.0
                | DESKTOP_READOBJECTS.0
                | DESKTOP_WRITEOBJECTS.0,
            None,
        )?)
    };
    let restore = Restore(prior, desktop, name);
    unsafe {
        SetThreadDesktop(*restore.1)?;
        assert_ne!(*restore.1, prior);
        assert!(private(&restore.2)?);
    }
    Ok(restore)
}
