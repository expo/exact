//! The calls of `worker.mjs`. It passes each the live session of `session_new`, and no call runs
//! inside another.
use crate::session::Session;
#[cfg(feature = "editor")]
use exact_gpu_surface::Edit;
use exact_gpu_surface::{Input, Key, Modifiers, Phase, Pinch, Pointer, PointerKind, Wheel};
use std::time::Duration;

macro_rules! exports {
    ($($(#[$doc:meta])* fn $name:ident($s:ident $(, $arg:ident: $ty:ty)* $(,)?) $(-> $out:ty)? $body:block)+) => {$(
        $(#[$doc])*
        #[unsafe(no_mangle)]
        extern "C" fn $name($s: &mut Session $(, $arg: $ty)*) $(-> $out)? $body
    )+};
}

exports! {
    fn open(s) { s.open(); }
    fn device(s, generation: u32) { s.device(generation); }
    /// Makes room for the text that the next call reads.
    fn put(s, length: usize) -> *mut u8 {
        s.input.clear();
        s.input.resize(length, 0);
        s.input.as_mut_ptr()
    }
    fn args(s) { s.args(); }
    fn resize(s, width: u32, height: u32, scale: f32) { s.resize([width, height], scale); }
    fn hide(s, hidden: u32) { s.hide(hidden != 0); }
    fn focus(s, focused: u32) { s.hear(Input::Focus(focused != 0)); }
    fn message(s) { s.hear_text(|text| Input::Message(text)); }
    /// The text is the `code` of a key and, for a press, a line with its `key`.
    fn key(s, down: u32, flags: u32) {
        s.hear_text(|text| {
            let (code, key) = text.split_once('\n').unwrap_or((text, ""));
            Input::Key(Key { key, modifiers: modifiers(flags), ..Key::new(code, down != 0) })
        });
    }
    /// The text is a commit for 0 and a draft for 1. 2 deletes one character before the cursor.
    #[cfg(feature = "editor")]
    fn edit(s, kind: u32) {
        let text = String::from_utf8_lossy(&std::mem::take(&mut s.input)).into_owned();
        let marked = [0, text.encode_utf16().count() as u32];
        s.hear(Input::Edit(&match kind {
            0 => Edit::Commit(text),
            1 => Edit::Compose { text, marked },
            _ => Edit::Delete { before: 1, after: 0, code_points: true },
        }));
    }
    /// The bits of `flags` above those of the modifiers are the pointer's place in `KINDS`.
    fn pointer(s, step: u32, contact: u32, button: u32, flags: u32, x: f32, y: f32) {
        let input = Input::Pointer(Pointer {
            phase: phase(step),
            at: [x, y],
            contact: contact as u8,
            button: button as u8,
            modifiers: modifiers(flags),
            kind: match flags >> 4 {
                1 => PointerKind::Mouse,
                2 => PointerKind::Touch,
                3 => PointerKind::Pen,
                _ => PointerKind::Unknown,
            },
        });
        match phase(step) {
            Phase::Hover => s.step(input),
            _ => s.hear(input),
        }
    }
    fn wheel(s, precise: u32, flags: u32, x: f32, y: f32, right: f32, down: f32) {
        s.step(Input::Wheel(Wheel {
            at: [x, y],
            delta: [right, down],
            precise: precise != 0,
            phase: None,
            momentum: false,
            modifiers: modifiers(flags),
        }));
    }
    fn pinch(s, step: u32, x: f32, y: f32, scale: f32) {
        s.step(Input::Pinch(Pinch { at: [x, y], scale, phase: phase(step) }));
    }
    fn due(s, lost: u32) -> f64 { s.due(lost != 0) }
    /// Sets the time at which the display shows the next frame, in milliseconds since the worker
    /// started. A browser can give the first frame a time before that.
    fn clock(s, now: f64) { s.now = Duration::from_secs_f64((now / 1000.0).max(0.0)); }
    /// 1 when the frame at the time of `clock` is to be left out.
    fn early(s) -> u32 { s.early().into() }
    /// Encodes a frame: 0 draws and presents, 1 draws, and 2 presents what 1 drew. Answers 1
    /// for a refusal, whose reason is in `text`.
    fn frame(s, what: u32, _phase: f32) -> u32 {
        if what == 2 {
            s.present();
        } else if let Err(why) = s.draw(what == 0) {
            s.text = why.0;
            return 1;
        }
        0
    }
    fn pictured(s) -> u32 { s.pictured().into() }
    fn output(s) -> *const u8 { s.output.as_ptr() }
    fn output_len(s) -> usize { s.output.len() }
    fn output_arena_len(s) -> usize { s.arena() }
    fn output_staged(s) -> u32 { s.makes().into() }
    /// 1 when `text` holds a message, 2 for a record, 3 for a description,
    /// 4 for the left edge, the top and the height of the text cursor, and 0 for nothing.
    fn take(s) -> u32 { s.take() as u32 }
    fn text(s) -> *const u8 { s.text.as_ptr() }
    fn text_len(s) -> usize { s.text.len() }
}

fn modifiers(flags: u32) -> Modifiers {
    Modifiers {
        shift: flags & 1 != 0,
        control: flags & 2 != 0,
        alt: flags & 4 != 0,
        meta: flags & 8 != 0,
    }
}

fn phase(step: u32) -> Phase {
    use Phase::*;
    [Down, Move, Up, Cancel, Hover, Leave][step as usize]
}
