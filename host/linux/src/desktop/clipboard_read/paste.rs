//! Paste the copied picture as a PNG that only this window holds (LLP 1231.000 D29).
use crate::providers::{Json, Presentation};
use exact_linux_api::{copied_png, pasted::Pasted, pasted::Picture};
use exact_pkg_clipboard::{sanitize_png, SanitizeError, MAX_CLIPBOARD_BYTES, MAX_PIXELS};
use futures_util::future::{select, Either};
use gtk4::{gdk, gio, glib, prelude::*, Window};
use serde_json::json;
use std::{future::Future, time::Duration};

/// The kinds that the app decodes itself, which turns a photo upright. GDK reads the others.
const KINDS: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
const INVALID: &str = "INVALID_IMAGE";
const LARGE: &str = "PAYLOAD_TOO_LARGE";
const UNREAD: &str = "UNAVAILABLE";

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
    let copied = clipboard.formats();
    // What this app copied can be a value, which GDK gives as a file too.
    let offered = match clipboard.content() {
        Some(own) => own.formats().union_serialize_mime_types(),
        None => copied.clone(),
    };
    let mimes = offered.mime_types();
    let others = mimes.iter().map(|kind| kind.as_str()).filter(|kind| {
        let read = gdk::ContentFormats::new(&[kind]).union_deserialize_types();
        !KINDS.contains(kind) && read.contains_type(gdk::Texture::static_type())
    });
    let own = KINDS
        .into_iter()
        .filter(|kind| offered.contain_mime_type(kind));
    let mut failure = None;
    for kind in own.chain(others) {
        // Another copy brings formats of its own. The person did not ask to paste that one.
        if failure.is_some() && clipboard.formats().as_ptr() != copied.as_ptr() {
            break;
        }
        let file = match bytes(clipboard, kind, wait).await? {
            Ok(file) => file,
            Err(e) => {
                eprintln!("Linux cannot read the copied picture: {e}");
                failure.get_or_insert(UNREAD.into());
                continue;
            }
        };
        let decodes = KINDS.contains(&kind);
        match gio::spawn_blocking(move || save(file, decodes)).await {
            Ok(Err(reason)) if reason == INVALID => {
                failure.get_or_insert(reason);
            }
            saved => return saved.map_err(|_| INVALID)?.map(Some),
        }
    }
    failure.map_or(Ok(None), Err)
}

/// A read that fails leaves the other kinds to try. Silence and a file over the limit end the paste.
async fn bytes(
    clipboard: &gdk::Clipboard,
    kind: &str,
    wait: Duration,
) -> Result<Result<Vec<u8>, glib::Error>, String> {
    let priority = glib::Priority::DEFAULT;
    let kinds = [kind];
    let stream = match within(wait, clipboard.read_future(&kinds, priority)).await? {
        Ok((stream, _)) => stream,
        Err(e) => return Ok(Err(e)),
    };
    let mut all = Vec::new();
    loop {
        let part = match within(wait, stream.read_bytes_future(1 << 18, priority)).await? {
            Ok(part) => part,
            Err(e) => return Ok(Err(e)),
        };
        if part.is_empty() {
            return Ok(Ok(all));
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
        Either::Right(_) => {
            eprintln!("The app that copied the picture does not answer");
            Err(UNREAD.into())
        }
    }
}

/// Runs off the window's thread. GDK decodes what the app does not.
fn save(mut file: Vec<u8>, decodes: bool) -> Result<(Picture, u32, u32), String> {
    if !decodes {
        let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(file));
        let texture = texture.map_err(|_| INVALID)?;
        if texture.width() as u64 * texture.height() as u64 > MAX_PIXELS {
            return Err(LARGE.into());
        }
        file = texture.save_to_png_bytes().to_vec();
    }
    // A decoded picture can be larger as a PNG than what was copied.
    let png = sanitize_png(&copied_png(&file)?).map_err(|e| match e {
        SanitizeError::PayloadTooLarge { .. } => LARGE,
        _ => INVALID,
    })?;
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
