//! Only the top-level window lends its input context to a canvas. Field children own theirs.
use super::*;
use crate::surfaces::composition::{Target, Update};
use std::{cell::RefCell, sync::Arc};
use windows_sys::Win32::UI::Input::Ime::*;

const PLACE: u32 = WM_APP + 67;

pub(super) fn publish(
    handle: usize,
    targets: &Targets,
    next: Option<Target>,
) -> Result<(), String> {
    let mut slot = targets.canvas.lock().unwrap();
    if *slot != next {
        *slot = next;
        if unsafe { PostMessageW(handle as HWND, PLACE, 0, 0) } == 0 {
            return Err(error("PostMessageW(canvas caret)"));
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Ime(RefCell<Option<Target>>);

unsafe fn context(hwnd: HWND, run: impl FnOnce(HIMC)) {
    let im = ImmGetContext(hwnd);
    if !im.is_null() {
        run(im);
        ImmReleaseContext(hwnd, im);
    }
}

unsafe fn place(hwnd: HWND, [left, top, height]: [i32; 3]) {
    context(hwnd, |im| {
        let form = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x: left, y: top },
            rcArea: RECT {
                left,
                top,
                right: left.saturating_add(1),
                bottom: top.saturating_add(height),
            },
        };
        ImmSetCandidateWindow(im, &form);
    });
}

impl Ime {
    pub(super) unsafe fn attach(&self, hwnd: HWND, next: Option<Target>) {
        let old = self.0.take();
        let changed = !matches!((&old,&next), (Some(a),Some(b)) if Arc::ptr_eq(&a.focus,&b.focus));
        if changed && old.is_some() {
            // Cancellation can send another composition message synchronously.
            context(hwnd, |im| {
                ImmNotifyIME(im, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            });
        }
        let area = next.as_ref().map(|t| t.area);
        self.0.replace(next);
        if changed {
            ImmAssociateContextEx(
                hwnd,
                null_mut(),
                if area.is_some() { IACE_DEFAULT } else { 0 },
            );
        }
        if let Some(area) = area {
            place(hwnd, area);
        }
    }

    unsafe fn message(
        &self,
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        read: impl FnOnce(HIMC, u32) -> Update,
        send: impl FnOnce(Arc<()>, Update),
    ) -> Option<LRESULT> {
        if !matches!(
            msg,
            WM_IME_STARTCOMPOSITION
                | WM_IME_ENDCOMPOSITION
                | WM_IME_COMPOSITION
                | WM_IME_CHAR
                | WM_IME_SETCONTEXT
                | WM_KEYDOWN
                | WM_SYSKEYDOWN
                | WM_KEYUP
                | WM_SYSKEYUP
        ) {
            return None;
        }
        let target = self.0.borrow().clone()?;
        match msg {
            WM_IME_SETCONTEXT => {
                return Some(DefWindowProcW(
                    hwnd,
                    msg,
                    w,
                    l & !(ISC_SHOWUICOMPOSITIONWINDOW as isize),
                ))
            }
            WM_IME_STARTCOMPOSITION => place(hwnd, target.area),
            WM_IME_ENDCOMPOSITION => send(
                target.focus,
                Update {
                    end: true,
                    ..Default::default()
                },
            ),
            WM_IME_COMPOSITION => {
                context(hwnd, |im| send(target.focus, read(im, l as u32)));
            }
            // DefWindowProc would translate the result a second time into WM_CHAR.
            WM_IME_CHAR => (),
            _ if w == VK_PROCESSKEY as usize => (),
            _ => return None,
        }
        Some(0)
    }
}

impl Port {
    pub(super) unsafe fn composition(&self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if msg == PLACE {
            let next = self.targets.canvas.lock().unwrap().clone();
            self.ime.attach(self.hwnd, next);
            return Some(0);
        }
        if msg == WM_KILLFOCUS {
            self.ime.attach(self.hwnd, None);
        }
        self.ime.message(
            self.hwnd,
            msg,
            w,
            l,
            |im, flags| read(im, flags),
            |focus, update| {
                let mut message = self.targets.capture(Input::Tick);
                message.composition = Some(Box::new((focus, update)));
                if let Err(TrySendError::Full(_)) = self.tx.try_send(message) {
                    PostQuitMessage(2);
                }
            },
        )
    }
}

unsafe fn read(im: HIMC, flags: u32) -> Update {
    let bytes = |kind| {
        let size = ImmGetCompositionStringW(im, kind, null_mut(), 0);
        if size <= 0 {
            return Vec::new();
        }
        let mut data = vec![0u8; size as usize];
        let count = ImmGetCompositionStringW(im, kind, data.as_mut_ptr().cast(), size as u32);
        data.truncate(count.max(0) as usize);
        data
    };
    let string = |kind| {
        let data = bytes(kind);
        char::decode_utf16(
            data.chunks_exact(2)
                .map(|u| u16::from_le_bytes([u[0], u[1]])),
        )
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect::<String>()
    };
    let mut update = Update {
        result: (flags & GCS_RESULTSTR != 0).then(|| string(GCS_RESULTSTR)),
        end: flags == 0,
        ..Default::default()
    };
    if flags & (GCS_COMPSTR | GCS_COMPATTR | GCS_COMPCLAUSE | GCS_CURSORPOS) != 0 {
        let draft = string(GCS_COMPSTR);
        update.end = draft.is_empty();
        update.draft = Some(draft);
        update.attributes = bytes(GCS_COMPATTR);
        update.cursor = ImmGetCompositionStringW(im, GCS_CURSORPOS, null_mut(), 0).max(0) as usize;
    }
    update
}

#[cfg(test)]
#[path = "../../tests/desktop/isolated.rs"]
mod isolated;

#[cfg(test)]
pub(crate) fn replay(target: Target) -> Vec<(Arc<()>, Update)> {
    #[derive(Default)]
    struct Probe {
        ime: Ime,
        heard: RefCell<Vec<(Arc<()>, Update)>>,
    }

    unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let probe = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Probe;
        if let Some(probe) = probe.as_ref() {
            // Replay a conversion without installing a language pack or training an IME.
            let replay = |_: HIMC, flags: u32| Update {
                draft: (flags == GCS_COMPSTR).then(|| "に".into()),
                result: (flags == GCS_RESULTSTR).then(|| "日本".into()),
                ..Default::default()
            };
            if let Some(r) = probe.ime.message(hwnd, msg, w, l, replay, |focus, update| {
                probe.heard.borrow_mut().push((focus, update))
            }) {
                return r;
            }
        }
        DefWindowProcW(hwnd, msg, w, l)
    }

    let _desktop = isolated::enter().unwrap();
    let probe = Probe::default();
    // The probe outlives the window and only this thread handles its messages.
    unsafe {
        with_window(Some(procedure), |hwnd| {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &probe as *const Probe as isize);
            probe.ime.attach(hwnd, Some(target));
            let mut form = CANDIDATEFORM::default();
            context(hwnd, |im| {
                ImmGetCandidateWindow(im, 0, &mut form);
            });
            assert_eq!(
                [form.rcArea.left, form.rcArea.top, form.rcArea.bottom],
                [24, 36, 51]
            );
            SendMessageW(hwnd, WM_IME_STARTCOMPOSITION, 0, 0);
            for flags in [GCS_COMPSTR, GCS_RESULTSTR] {
                SendMessageW(hwnd, WM_IME_COMPOSITION, 0, flags as isize);
            }
            SendMessageW(hwnd, WM_IME_ENDCOMPOSITION, 0, 0);
            probe.ime.attach(hwnd, None);
            assert!(ImmGetContext(hwnd).is_null());
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            Ok(())
        })
        .unwrap();
    }
    probe.heard.into_inner()
}
