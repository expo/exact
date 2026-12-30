//! One child on an invisible desktop, with its own storage and presentation receipts.
use super::*;
use exact_session::cli::{
    web_test::{Problem, Unpublished},
    WindowsStart, WindowsTestHost,
};
use std::{
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{StationsAndDesktops::*, Threading::*},
    UI::WindowsAndMessaging::*,
};

pub(in crate::ops) fn publish(root: &Path, dir: &Path) -> Result<WindowsStart, Unpublished> {
    platform()?;
    let package = compile_for(root, false, true)?;
    let (exe, _) = package.host(root, package.tool(false)?, false, dir)?;
    fs::write(dir.join(PACKAGE), package.bytes).map_err(|e| e.to_string())?;
    Ok(Box::new(move || {
        Ok(Box::new(Window::open(&exe).map_err(|e| e.to_string())?))
    }))
}

struct Window {
    desktop: HDESK,
    process: PROCESS_INFORMATION,
    data: tempfile::TempDir,
    releases: usize,
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Only this case owns these handles, including on a failed launch.
        unsafe {
            if !self.process.hProcess.is_null() {
                TerminateProcess(self.process.hProcess, 0);
                WaitForSingleObject(self.process.hProcess, 5000);
                CloseHandle(self.process.hThread);
                CloseHandle(self.process.hProcess);
            }
            CloseDesktop(self.desktop);
        }
    }
}

type Target = (String, i32, i32, Option<String>);
type Frame = (usize, usize, Vec<Target>);

impl Window {
    fn open(exe: &Path) -> io::Result<Self> {
        let data = tempfile::tempdir()?;
        let mut name: Vec<_> = format!(
            "ExactTest-{}",
            data.path().file_name().unwrap().to_string_lossy()
        )
        .encode_utf16()
        .chain([0])
        .collect();
        let program: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
        let mut vars: Vec<_> = std::env::vars_os().collect();
        for key in ["LOCALAPPDATA", "APPDATA", "EXACT_TEST_DIRECTORY"] {
            vars.retain(|(name, _)| !name.eq_ignore_ascii_case(key));
            vars.push((key.into(), data.path().as_os_str().to_owned()));
        }
        vars.sort_by_key(|(name, _)| name.to_ascii_uppercase());
        let mut environment = Vec::new();
        for (key, value) in vars {
            environment.extend(key.encode_wide());
            environment.push(b'=' as u16);
            environment.extend(value.encode_wide());
            environment.push(0);
        }
        environment.push(0);
        // SAFETY: The desktop name, executable and Unicode environment live through
        // CreateProcessW. The child inherits no handles or input desktop.
        unsafe {
            let access = DESKTOP_CREATEWINDOW
                | DESKTOP_CREATEMENU
                | DESKTOP_READOBJECTS
                | DESKTOP_WRITEOBJECTS;
            let desktop = CreateDesktopW(name.as_ptr(), null(), null(), 0, access, null());
            if desktop.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut window = Self {
                desktop,
                process: Default::default(),
                data,
                releases: 0,
            };
            let startup = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                lpDesktop: name.as_mut_ptr(),
                ..Default::default()
            };
            if CreateProcessW(
                program.as_ptr(),
                null_mut(),
                null(),
                null(),
                0,
                CREATE_UNICODE_ENVIRONMENT,
                environment.as_ptr().cast(),
                null(),
                &startup,
                &mut window.process,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(window)
        }
    }

    /// A release count fences observations even when the tap changes no pixels.
    fn wait<T>(&self, read: impl Fn(HWND, &[Target]) -> Result<T, String>) -> Result<T, Problem> {
        let deadline = Instant::now() + Duration::from_secs(15);
        let path = self.data.path().join("shown");
        let mut why = Problem::Incomplete("Windows did not present the requested frame.".into());
        loop {
            // SAFETY: This process handle stays open for the case.
            if unsafe { WaitForSingleObject(self.process.hProcess, 0) } != WAIT_TIMEOUT {
                return Err(Problem::Incomplete(
                    "The Windows app exited before presentation.".into(),
                ));
            }
            match fs::read(&path) {
                Ok(bytes) => {
                    let (window, releases, targets): Frame =
                        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    if releases == self.releases {
                        match read(window as HWND, &targets) {
                            Ok(value) => return Ok(value),
                            Err(reason) => why = Problem::Failed(reason),
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(Problem::Incomplete(e.to_string())),
            }
            if Instant::now() >= deadline {
                return Err(why);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn target<'a>(targets: &'a [Target], id: &str) -> Result<&'a Target, String> {
    let mut found = targets.iter().filter(|t| t.0 == id);
    let first = found
        .next()
        .ok_or_else(|| format!("No painted element has testId {id:?}."))?;
    if found.next().is_some() {
        return Err(format!("Multiple painted targets have testId {id:?}."));
    }
    Ok(first)
}

impl WindowsTestHost for Window {
    fn tap(&mut self, id: &str) -> Result<(), Problem> {
        let (hwnd, x, y) = self.wait(|hwnd, targets| {
            let (_, x, y, _) = target(targets, id)?;
            Ok((hwnd, *x, *y))
        })?;
        if !(0..=32767).contains(&x) || !(0..=32767).contains(&y) {
            return Err(Problem::Failed(format!(
                "{id:?} is outside the pointer range."
            )));
        }
        // Window handles are local to a desktop. Attach only a new thread and
        // join it before this case can close the desktop or process handle.
        let desktop = self.desktop as usize;
        let process = self.process.hProcess as usize;
        let child = self.process.dwProcessId;
        let window = hwnd as usize;
        let send = move || {
            // SAFETY: The desktop and process remain live through the join.
            // Check the window owner before each message on that desktop.
            unsafe {
                if SetThreadDesktop(desktop as HDESK) == 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
                let hwnd = window as HWND;
                for (msg, buttons) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
                    let mut pid = 0;
                    if hwnd.is_null()
                        || GetWindowThreadProcessId(hwnd, &mut pid) == 0
                        || pid != child
                        || WaitForSingleObject(process as HANDLE, 0) != WAIT_TIMEOUT
                    {
                        return Err("The app no longer owns the presented window.".into());
                    }
                    if PostMessageW(hwnd, msg, buttons, (x | (y << 16)) as isize) == 0 {
                        return Err(io::Error::last_os_error().to_string());
                    }
                }
            }
            Ok(())
        };
        std::thread::spawn(send)
            .join()
            .map_err(|_| Problem::Incomplete("The Windows input thread stopped.".into()))?
            .map_err(|why| Problem::Incomplete(format!("Could not tap {id:?}: {why}")))?;
        self.releases += 1;
        self.wait(|_, _| Ok(()))
    }
    fn expect_text(&mut self, id: &str, value: &str) -> Result<(), Problem> {
        self.wait(|_, targets| {
            let text = &target(targets, id)?.3;
            match text {
                Some(actual) if actual == value => Ok(()),
                Some(actual) => Err(format!(
                    "Expected text {id:?} to be {value:?}, got {actual:?}."
                )),
                None => Err(format!("No text was presented for {id:?}.")),
            }
        })
    }
}
