use windows::Win32::{
    Foundation::HANDLE,
    System::{StationsAndDesktops::*, Threading::*},
};
use windows_core::{Owned, Result, HSTRING, PCWSTR};

pub struct Restore(HDESK, Owned<HDESK>, HSTRING);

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

/// The name of this thread's desktop.
fn name() -> Result<HSTRING> {
    let mut name = [0u16; 128];
    unsafe {
        let desktop = HANDLE(GetThreadDesktop(GetCurrentThreadId())?.0);
        let (into, bytes) = (name.as_mut_ptr().cast(), size_of_val(&name) as u32);
        GetUserObjectInformationW(desktop, UOI_NAME, Some(into), bytes, None)?;
    }
    let end = name.iter().position(|&unit| unit == 0);
    Ok(HSTRING::from_wide(&name[..end.unwrap()]))
}

/// Whether this thread, and so the window it finds, is on the desktop that the test made.
pub fn private(made: &HSTRING) -> Result<bool> {
    Ok(name()? == *made)
}

/// Whether this thread is on a desktop that this process made with [`enter`]. A process that a
/// test started there compares the name with [`private`] instead.
pub fn entered() -> Result<bool> {
    let ours = format!("ExactReflow{}x", std::process::id());
    Ok(name()?.to_string().starts_with(&ours))
}

/// Take a new thread to this thread's desktop. It starts on the one of its process, and GDI
/// refuses to clear or fill a window on any other.
#[allow(dead_code)]
pub fn follow() -> Result<impl FnOnce() -> Result<()> + Send> {
    let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId())? }.0 as usize;
    Ok(move || unsafe { SetThreadDesktop(HDESK(desktop as _)) })
}

pub fn enter() -> Result<Restore> {
    // Keep the focus and pixel checks on a desktop the user never sees.
    assert!(!entered()?, "already on a private desktop");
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
