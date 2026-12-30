//! The Windows colour dialog of a colour input (LLP 1271.002 D5).
use display::host::choosing::colour;
use windows_sys::{
    s, w,
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
        UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW},
    },
};

/// A `COLORREF` holds red in its low byte, so its bytes are those of RGB in reverse.
fn reversed(colour: u32) -> u32 {
    colour.swap_bytes() >> 8
}

fn hex(colour: u32) -> String {
    format!("#{:06x}", reversed(colour))
}

/// Cancel returns None.
pub(super) unsafe fn choose(owner: HWND, value: &str) -> Option<String> {
    // Only a press loads the dialog's library, so an app without a colour input does not pay for it.
    let library = LoadLibraryExW(
        w!("comdlg32.dll"),
        std::ptr::null_mut(),
        LOAD_LIBRARY_SEARCH_SYSTEM32,
    );
    if library.is_null() {
        return None;
    }
    let dialog = GetProcAddress(library, s!("ChooseColorW"))?;
    let dialog: unsafe extern "system" fn(*mut CHOOSECOLORW) -> i32 = std::mem::transmute(dialog);
    let mut custom = [0xff_ffff; 16];
    let mut request = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: reversed(colour(value) >> 8),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    (dialog(&mut request) != 0).then(|| hex(request.rgbResult))
}

#[test]
fn a_colour_crosses_the_dialog_with_its_channels_in_order() {
    assert_eq!(reversed(colour("#123456") >> 8), 0x56_3412);
    assert_eq!(hex(0x56_3412), "#123456");
}
