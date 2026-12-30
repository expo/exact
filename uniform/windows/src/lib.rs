//! Draws a scene as the uniform renderer does (LLP 1172.023.007 D19) in a window of Windows: whole frames
//! with Direct3D 11, which have what the host draws itself too.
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
pub use view::{Part, Patch, Storey, Update, View};
