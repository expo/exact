//! Open the system's share panel for a window. A desktop program asks for it by window handle:
//! <https://learn.microsoft.com/windows/apps/develop/data/share-data>
use super::*;
use crate::share::{stage, words};
use display::host::Share;
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};
use windows::{
    core::{factory, AgileReference, Error, Interface, Ref, Result, HSTRING},
    ApplicationModel::DataTransfer::{
        DataPackage, DataRequestedEventArgs, DataTransferManager, HtmlFormatHelper,
    },
    Foundation::{TypedEventHandler, Uri},
    Storage::{IStorageItem, StorageFile},
    Win32::{
        Foundation::{E_FAIL, HWND as Window},
        System::Com::CoIncrementMTAUsage,
        UI::Shell::IDataTransferManagerInterop,
    },
};
use windows_collections::IIterable;

/// One window's panel. The desk outlives each share, and so do the handlers that read it.
#[derive(Default)]
pub(crate) struct Panel {
    desk: crate::share::Desk<AgileReference<StorageFile>>,
    manager: OnceLock<AgileReference<DataTransferManager>>,
    /// Whether the process keeps the apartment in which the files open. The panel reads them after
    /// the thread that opened them has ended.
    apartment: OnceLock<Result<()>>,
}

const READY: u32 = WM_APP + 57;
/// The panel asks for the data at once when it opens.
const OPENING: (usize, u32) = (0x5348_4101, 10_000);
/// Windows can report the end of a share shortly after it gives the focus back.
const RETURNED: (usize, u32) = (0x5348_4102, 1_000);

/// Copy the files away from the engine's thread, then hand the share to the window.
pub(super) fn offer(
    handle: usize,
    panel: &Arc<Panel>,
    share: Share,
    files: Option<(PathBuf, String)>,
) {
    if cfg!(feature = "authored-tests") {
        // A test drives the app without the person whom the panel would wait for.
        if let Some(answer) = share.answer {
            answer.give(Err("a test opens no share panel".into()));
        }
        return;
    }
    let Some((token, paths)) = panel.desk.begin(share) else {
        return;
    };
    let ready = {
        let panel = panel.clone();
        move |files| {
            let desk = &panel.desk;
            desk.ready(token, files);
            // A refused share leaves nothing to open.
            if unsafe { PostMessageW(handle as HWND, READY, 0, 0) } == 0 {
                desk.end(token, Err("could not notify the window".into()));
            }
        }
    };
    if paths.is_empty() {
        return ready(Ok(Vec::new()));
    }
    let opener = panel.clone();
    std::thread::spawn(move || ready(copies(&opener, &paths, files)));
}

fn copies(
    panel: &Panel,
    paths: &[String],
    files: Option<(PathBuf, String)>,
) -> std::result::Result<Vec<AgileReference<StorageFile>>, String> {
    let (folder, grants) = files.ok_or("this app has no folder to read")?;
    let app = folder.file_name().ok_or("this app has no folder to read")?;
    let root = std::env::temp_dir().join("exact-share").join(app);
    let kept = || unsafe { CoIncrementMTAUsage() }.map(|_| ());
    let kept = panel.apartment.get_or_init(kept);
    kept.as_ref().map_err(|e| e.to_string())?;
    stage(&root, (&folder, &grants), paths, |copy| {
        let open = || {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(copy))?.join()?;
            AgileReference::new(&file)
        };
        open().map_err(|e| e.to_string())
    })
}

/// The window's part of a share. Returns whether the message was only for it.
pub(super) unsafe fn handle(port: &Port, message: u32, wparam: WPARAM) -> bool {
    let (hwnd, panel) = (port.hwnd, &port.targets.share);
    let desk = &panel.desk;
    match message {
        READY => {
            KillTimer(hwnd, RETURNED.0);
            if desk.present(in_foreground(hwnd), |_| {
                show(hwnd, panel).map_err(|e| e.message())
            }) {
                SetTimer(hwnd, OPENING.0, OPENING.1, None);
            }
        }
        WM_ACTIVATE => {
            if desk.focused(wparam as u32 & 0xffff != WA_INACTIVE) {
                SetTimer(hwnd, RETURNED.0, RETURNED.1, None);
            } else {
                KillTimer(hwnd, RETURNED.0);
            }
            return false;
        }
        WM_TIMER if wparam == OPENING.0 => {
            KillTimer(hwnd, wparam);
            desk.unopened();
        }
        WM_TIMER if wparam == RETURNED.0 => {
            KillTimer(hwnd, wparam);
            desk.unreported();
        }
        _ => return false,
    }
    true
}

/// The desk stays unlocked: Windows can ask for the data before the panel returns.
unsafe fn show(hwnd: HWND, panel: &Arc<Panel>) -> Result<()> {
    if !DataTransferManager::IsSupported()? {
        return Err(Error::new(E_FAIL, "this Windows has no share panel"));
    }
    // An address that Windows cannot read fails here, before the panel opens.
    let link = |share: &Share| words(share).1.map(address).transpose();
    panel.desk.offered(|_, share, _| link(share)).transpose()?;
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    if panel.manager.get().is_none() {
        let manager = interop.GetForWindow(Window(hwnd))?;
        listen(&manager, hwnd, panel)?;
        let _ = panel.manager.set(AgileReference::new(&manager)?);
    }
    interop.ShowShareUIForWindow(Window(hwnd))
}

fn listen(manager: &DataTransferManager, hwnd: HWND, panel: &Arc<Panel>) -> Result<()> {
    let (window, weak) = (hwnd as usize, Arc::downgrade(panel));
    manager.DataRequested(&TypedEventHandler::new(
        move |_, args: Ref<DataRequestedEventArgs>| {
            let Some(panel) = weak.upgrade() else {
                return Ok(());
            };
            let request = args.ok()?.Request()?;
            let data = request.Data()?;
            let caption = unsafe { title(window as HWND) };
            let filled = panel
                .desk
                .offered(|token, share, files| (token, fill(&data, share, files, &caption)));
            let Some((token, filled)) = filled else {
                return Ok(());
            };
            match filled.and_then(|()| reports(&data, &panel, token)) {
                Ok(()) => panel.desk.asked(),
                Err(e) => {
                    panel.desk.end(token, Err(e.message()));
                    request.FailWithDisplayText(&HSTRING::from(e.message()))?;
                }
            }
            Ok(())
        },
    ))?;
    let weak = Arc::downgrade(panel);
    manager.TargetApplicationChosen(&TypedEventHandler::new(move |_, _| {
        if let Some(panel) = weak.upgrade() {
            panel.desk.chosen();
        }
        Ok(())
    }))?;
    Ok(())
}

fn reports(data: &DataPackage, panel: &Arc<Panel>, token: u64) -> Result<()> {
    let ended = |outcome: &'static str| {
        let panel = Arc::downgrade(panel);
        move || {
            if let Some(panel) = panel.upgrade() {
                panel.desk.end(token, Ok(outcome));
            }
            Ok(())
        }
    };
    let (completed, cancelled) = (ended("completed"), ended("cancelled"));
    data.ShareCompleted(&TypedEventHandler::new(move |_, _| completed()))?;
    data.ShareCanceled(&TypedEventHandler::new(move |_, _| cancelled()))?;
    Ok(())
}

fn address(url: &str) -> Result<Uri> {
    Uri::CreateUri(&HSTRING::from(url))
}

fn fill(
    data: &DataPackage,
    share: &Share,
    files: &[AgileReference<StorageFile>],
    caption: &str,
) -> Result<()> {
    // Windows refuses a package without a title.
    let title = share.title.as_deref().unwrap_or(caption);
    data.Properties()?.SetTitle(&HSTRING::from(title))?;
    let (text, link) = words(share);
    if let Some(text) = text {
        data.SetText(&HSTRING::from(text))?;
    }
    if let Some(html) = &share.html {
        let html = HtmlFormatHelper::CreateHtmlFormat(&HSTRING::from(html))?;
        data.SetHtmlFormat(&html)?;
    }
    if let Some(url) = link {
        data.SetWebLink(&address(url)?)?;
    }
    if !files.is_empty() {
        let items = files
            .iter()
            .map(|file| file.resolve()?.cast::<IStorageItem>().map(Some))
            .collect::<Result<Vec<_>>>()?;
        data.SetStorageItemsReadOnly(&IIterable::from(items))?;
    }
    Ok(())
}

unsafe fn title(hwnd: HWND) -> String {
    let mut text = [0; 256];
    let length = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
    match length {
        1.. => String::from_utf16_lossy(&text[..length as usize]),
        _ => "Share".into(),
    }
}
