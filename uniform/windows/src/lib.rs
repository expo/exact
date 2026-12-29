//! Draws a scene as the uniform renderer does (LLP 1172.023.007 D19) in a window of Windows. Direct3D 11
//! draws tiles, and the system's compositor shows and moves them, with what the host draws itself above.
#![cfg(target_os = "windows")]
#![deny(unsafe_code, unsafe_op_in_unsafe_fn)]

mod fonts;
mod host;
mod tree;
mod view;

pub use exact_uniform::{
    Bytes, Drawn, Encoded, Known, LetterKey, Lines, Picture, Reader, Scheme, Sheet, Vectors,
};
pub use fonts::{letter, shaper};
pub use tree::wait_for_refresh;
pub use view::{Part, Patch, Storey, Update, View};
