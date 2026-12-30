//! Models from glTF 2.0.
//!
//! The checked readers of glTF, PNG, JPEG and KTX2 are here. The bake reads a game's
//! own files with them (LLP 1183.006 B4). [`convert`] reads one GLB that nobody
//! has checked, such as a creator's upload, while a server or an app runs
//! (LLP 1183.007 L6). It gives the records the bake gives for the same file, and
//! it counts what they take against a [`Budget`] before it allocates them. It
//! needs no GPU and no file system.

#![forbid(unsafe_code)]
#![allow(clippy::result_large_err)]

mod admit;
mod budget;
mod catalogue;
#[doc(hidden)]
pub mod compress;
mod convert;
mod etc1s;
mod fault;
pub mod gltf;
mod gltf_accessor;
mod gltf_animation;
mod gltf_document;
#[doc(hidden)]
pub mod gltf_json;
mod gltf_morph;
mod gltf_motion;
mod gltf_primitive;
pub mod inflate;
#[doc(hidden)]
pub mod ktx2;
#[doc(hidden)]
pub mod picture;
pub mod png;
mod seeds;
mod uastc;
mod zstd;

pub use budget::{Budget, LargePictures};
pub use catalogue::{catalogue, digest, layer_pool, model_entry, picture_entry};
pub use convert::{convert, convert_encoded, convert_with_ktx2, Converted, Picture};
pub use fault::Fault;
pub use seeds::{Seed, Seeds};
