//! The system menu of a button in the page (LLP 1271.005 D13).
//!
//! The engine's half, which says when, what and where, is `popover.rs`.
use super::*;
use crate::popover::{Edge, Shown};
use display::Rect;
use std::sync::Mutex;

/// The engine has another menu to show, or none.
pub(super) const CHANGED: u32 = WM_APP + 56;

/// What the two threads tell each other.
#[derive(Default)]
pub(crate) struct Slot(Mutex<State>);

#[derive(Default)]
struct State {
    next: Option<Shown>,
    /// The number of the menu on the display, and that of the last one that closed.
    open: Option<u64>,
    closed: u64,
}

pub(crate) struct Closed {
    pub serial: u64,
    /// The node and the generation of the row that the person picked.
    pub picked: Option<(u32, u32)>,
}

/// Give the window the menu to show now.
pub(super) fn publish<C: crate::Sources>(
    handle: usize,
    display: &mut Display<C>,
    minimized: bool,
) -> Result<(), String> {
    let shown = display.popover().filter(|_| !minimized);
    if shown.is_none() {
        // A menu without a place on the display does not open later.
        if let Some(menu) = display.host.opened_menu() {
            display.host.close_menu(menu.serial, None)?;
        }
    }
    let slot = display.view.targets.popover.clone();
    let mut state = slot.0.lock().unwrap();
    if state.next == shown {
        return Ok(());
    }
    state.next = shown;
    drop(state);
    match unsafe { PostMessageW(handle as HWND, CHANGED, 0, 0) } {
        0 => Err(error("posting a menu")),
        _ => Ok(()),
    }
}

/// Show the menu that the engine gave, and say how it closed. `foreground` tells whether a press
/// in the window can reach the clipboard.
pub(super) unsafe fn show(
    hwnd: HWND,
    targets: &Targets,
    foreground: impl Fn() -> bool,
) -> Option<Message> {
    let shown = {
        let mut state = targets.popover.0.lock().unwrap();
        let next = state.next.as_ref().map(|next| next.menu.serial);
        if let Some(open) = state.open {
            drop(state);
            // The loop of the open menu brought this message here.
            if next != Some(open) {
                EndMenu();
            }
            return None;
        }
        let shown = state.next.clone().filter(|_| next != Some(state.closed))?;
        state.open = next;
        shown
    };
    // The menu loop dispatches window messages. It must own no locks.
    let row = track(hwnd, &shown).and_then(|at| shown.menu.rows.get(at)?.as_ref());
    let serial = shown.menu.serial;
    let waits = {
        let mut state = targets.popover.0.lock().unwrap();
        (state.open, state.closed) = (None, serial);
        state.next.as_ref().is_some_and(|n| n.menu.serial != serial)
    };
    if waits {
        PostMessageW(hwnd, CHANGED, 0, 0);
    }
    let mut message = targets.capture(Input::Tick);
    message.popover = Some(Closed {
        serial,
        picked: row.map(|row| (row.node, row.generation)),
    });
    if row.is_some() && foreground() {
        message.press = Some(targets.copies.lock().unwrap().interval());
    }
    Some(message)
}

/// The place of the row that the person picks.
unsafe fn track(hwnd: HWND, shown: &Shown) -> Option<usize> {
    let focus = GetFocus();
    if focus != hwnd && IsChild(hwnd, focus) == 0 {
        return None;
    }
    let mut origin = POINT::default();
    if ClientToScreen(hwnd, &mut origin) == 0 {
        return None;
    }
    let popup = menu::Popup::new()?;
    popup.fill(&shown.menu.rows)?;
    let on_screen = |r: Rect| RECT {
        left: origin.x + r.x,
        top: origin.y + r.y,
        right: origin.x + r.x + r.w,
        bottom: origin.y + r.y + r.h,
    };
    let keep = shown.beside.map(|r| TPMPARAMS {
        cbSize: size_of::<TPMPARAMS>() as u32,
        rcExclude: on_screen(r),
    });
    let command = TrackPopupMenuEx(
        popup.0,
        TPM_RETURNCMD | TPM_NONOTIFY | flags(shown),
        origin.x + shown.across.0,
        origin.y + shown.down.0,
        hwnd,
        keep.as_ref().map_or(null(), |keep| keep),
    );
    if command == 0 {
        pass_over(hwnd, shown.opener);
    }
    usize::try_from(command).ok()?.checked_sub(1)
}

/// How the system lays the menu against its point.
fn flags(shown: &Shown) -> TRACK_POPUP_MENU_FLAGS {
    let rtl = shown.menu.binding.rtl;
    // Not seen on a screen: a mirrored menu is expected to swap the left and the right edge.
    let across = match shown.across.1 {
        Edge::Middle => TPM_CENTERALIGN,
        edge if (edge == Edge::Far) != rtl => TPM_RIGHTALIGN,
        _ => TPM_LEFTALIGN,
    };
    let down = match shown.down.1 {
        Edge::Near => TPM_TOPALIGN,
        Edge::Middle => TPM_VCENTERALIGN,
        Edge::Far => TPM_BOTTOMALIGN,
    };
    let turn = if shown.sideways {
        TPM_HORIZONTAL
    } else {
        TPM_VERTICAL
    };
    across | down | turn | if rtl { TPM_LAYOUTRTL } else { 0 }
}

/// Windows leaves the press that closed a menu in the queue. On the button of the menu it would
/// open the menu again.
unsafe fn pass_over(hwnd: HWND, opener: Rect) {
    let mut press = MSG::default();
    let mut peek = |remove| {
        PeekMessageW(&mut press, hwnd, WM_LBUTTONDOWN, WM_LBUTTONDOWN, remove) != 0
            && opener.contains(
                press.lParam as i16 as i32,
                (press.lParam >> 16) as i16 as i32,
            )
    };
    if peek(PM_NOREMOVE) {
        peek(PM_REMOVE);
    }
}
