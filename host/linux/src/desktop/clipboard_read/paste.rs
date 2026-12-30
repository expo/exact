//! Paste the copied picture as a PNG that only this window holds (LLP 1231.000 D29).
use crate::providers::{Json, Presentation};
use exact_linux_api::{copied_png, pasted::Pasted, pasted::Picture};
use exact_pkg_clipboard::{sanitize_png, MAX_CLIPBOARD_BYTES, MAX_PIXELS};
use futures_util::future::{select, Either};
use gtk4::{gdk, gio, glib, prelude::*, Window};
use serde_json::json;
use std::{future::Future, time::Duration};

/// The kinds that the app decodes itself, which turns a photo upright. GDK reads the others.
const KINDS: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
const INVALID: &str = "INVALID_IMAGE";
const LARGE: &str = "PAYLOAD_TOO_LARGE";

enum Copied {
    File(Vec<u8>),
    Pixels(gdk::Texture),
}

pub(super) async fn read(
    parent: &Window,
    request: &Presentation,
    pasted: &Pasted,
    wait: Duration,
) -> Result<Json, String> {
    let Some((picture, width, height)) = picture(&parent.clipboard(), wait).await? else {
        return Ok(json!({ "path": null, "type": null, "width": null, "height": null }));
    };
    if !request.live() {
        return Err("The paste was cancelled".into());
    }
    let path = pasted.keep(&glib::uuid_string_random(), picture);
    let path = path.ok_or("SAVE_FAILED")?;
    Ok(json!({ "path": path, "type": "image/png", "width": width, "height": height }))
}

/// The first copied picture that can be read, with its size, or `None` without one.
pub(super) async fn picture(
    clipboard: &gdk::Clipboard,
    wait: Duration,
) -> Result<Option<(Picture, u32, u32)>, String> {
    // What this app copied can be a value, which GDK gives as a file too.
    let offered = match clipboard.content() {
        Some(own) => own.formats().union_serialize_mime_types(),
        None => clipboard.formats(),
    };
    let mut failure = None;
    for kind in KINDS {
        if !offered.contain_mime_type(kind) {
            continue;
        }
        let file = bytes(clipboard, kind, wait).await?;
        match gio::spawn_blocking(move || save(Copied::File(file))).await {
            Ok(Err(reason)) if reason == INVALID => failure = Some(reason),
            saved => return saved.map_err(|_| INVALID)?.map(Some),
        }
    }
    if let Some(reason) = failure {
        return Err(reason);
    }
    let read = clipboard.formats().union_deserialize_types();
    if !read.contains_type(gdk::Texture::static_type()) {
        return Ok(None);
    }
    let texture = within(wait, clipboard.read_texture_future()).await?;
    let Some(texture) = texture.map_err(|_| INVALID)? else {
        return Ok(None);
    };
    let saved = gio::spawn_blocking(move || save(Copied::Pixels(texture))).await;
    saved.map_err(|_| INVALID)?.map(Some)
}

async fn bytes(clipboard: &gdk::Clipboard, kind: &str, wait: Duration) -> Result<Vec<u8>, String> {
    let failed = |e: glib::Error| format!("Cannot read the clipboard: {e}");
    let priority = glib::Priority::DEFAULT;
    let kinds = [kind];
    let (stream, _) = within(wait, clipboard.read_future(&kinds, priority))
        .await?
        .map_err(failed)?;
    let mut all = Vec::new();
    loop {
        let part = within(wait, stream.read_bytes_future(1 << 18, priority)).await?;
        let part = part.map_err(failed)?;
        if part.is_empty() {
            return Ok(all);
        }
        if all.len() + part.len() > MAX_CLIPBOARD_BYTES {
            return Err(LARGE.into());
        }
        all.extend_from_slice(&part);
    }
}

/// The app that copied the picture sends it, and may have stopped answering.
async fn within<T>(wait: Duration, read: impl Future<Output = T>) -> Result<T, String> {
    match select(Box::pin(read), glib::timeout_future(wait)).await {
        Either::Left((read, _)) => Ok(read),
        Either::Right(_) => Err("The app that copied the picture does not answer".into()),
    }
}

/// Runs off the window's thread.
fn save(copied: Copied) -> Result<(Picture, u32, u32), String> {
    let file = match copied {
        Copied::File(file) => file,
        Copied::Pixels(texture) => {
            if texture.width() as u64 * texture.height() as u64 > MAX_PIXELS {
                return Err(LARGE.into());
            }
            texture.save_to_png_bytes().to_vec()
        }
    };
    let png = sanitize_png(&copied_png(&file)?).map_err(|_| INVALID)?;
    // A decoded picture can be larger as a PNG than what was copied.
    if png.len() > MAX_CLIPBOARD_BYTES {
        return Err(LARGE.into());
    }
    let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    let (width, height) = (side(16), side(20));
    let key = glib::uuid_string_random();
    let saved = Picture::save(&png, &glib::user_cache_dir(), &key);
    let picture = saved.map_err(|e| {
        eprintln!("Linux cannot keep the pasted picture: {e}");
        "SAVE_FAILED"
    })?;
    Ok((picture, width, height))
}
