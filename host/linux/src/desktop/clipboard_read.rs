//! Read the clipboard's text for the press that asked (LLP 1172.008 E3).
use crate::providers::{Package, Presentation};
use exact_module_schema::local::clipboard::MAX_READ_BYTES;
use futures_util::future::{select, Either};
use gtk4::{glib, prelude::*, Window};
use std::{rc::Rc, time::Duration};

/// The app that copied the text sends it, and may have stopped answering.
const WAIT: Duration = Duration::from_secs(5);

impl Package {
    pub fn clipboard_reader(bytes: &[u8]) -> Result<Self, String> {
        Self::linked(bytes, || unreachable!("the window reads the clipboard"))
    }
}

/// Reads in a task of its own, so later copies and presentations do not wait for the owner.
pub(super) fn answer(parent: &Window, card: &Rc<super::native::DialogSlot>, request: Presentation) {
    let (parent, card) = (parent.clone(), card.clone());
    glib::spawn_future_local(async move {
        let eligible =
            request.live() && parent.is_mapped() && parent.is_active() && !card.is_open();
        let result = if eligible {
            text(&parent).await
        } else {
            Err("readText requires the active window".into())
        };
        request.finish(result.map(|text| serde_json::json!({ "text": text })));
    });
}

async fn text(parent: &Window) -> Result<Option<String>, String> {
    let clipboard = parent.clipboard();
    // An empty clipboard, or one that holds only pictures or files, offers no text.
    let offered = clipboard.formats().union_deserialize_types();
    if !offered.contains_type(String::static_type()) {
        return Ok(None);
    }
    let read = Box::pin(clipboard.read_text_future());
    let text = match select(read, glib::timeout_future(WAIT)).await {
        Either::Left((Ok(text), _)) => text.unwrap_or_default(),
        Either::Left((Err(e), _)) => return Err(format!("Cannot read the clipboard: {e}")),
        Either::Right(_) => return Err("The app that copied the text does not answer".into()),
    };
    if text.len() > MAX_READ_BYTES {
        return Err("The clipboard holds more than 1 MiB of text".into());
    }
    Ok((!text.is_empty()).then(|| text.into()))
}

#[test]
#[ignore = "requires a GTK display"]
fn the_window_reads_text_of_at_most_one_mebibyte() {
    use gtk4::gdk::{ContentProvider, Texture};
    gtk4::init().unwrap();
    let window = Window::new();
    window.present();
    let clipboard = window.clipboard();
    let read = || glib::MainContext::default().block_on(text(&window));
    let picture = {
        let pixels = glib::Bytes::from_static(&[0; 4]);
        let format = gtk4::gdk::MemoryFormat::R8g8b8a8;
        let texture: Texture = gtk4::gdk::MemoryTexture::new(1, 1, format, &pixels, 4).upcast();
        ContentProvider::for_value(&texture.to_value())
    };
    clipboard.set_content(None::<&ContentProvider>).unwrap();
    assert_eq!(read(), Ok(None));
    clipboard.set_content(Some(&picture)).unwrap();
    assert_eq!(read(), Ok(None));
    clipboard.set_text("");
    assert_eq!(read(), Ok(None));
    clipboard.set_text("npm run build\n");
    assert_eq!(read(), Ok(Some("npm run build\n".into())));
    clipboard.set_text(&"é".repeat(MAX_READ_BYTES / 2));
    assert_eq!(read().unwrap().unwrap().len(), MAX_READ_BYTES);
    clipboard.set_text(&"a".repeat(MAX_READ_BYTES + 1));
    assert!(read().unwrap_err().contains("more than 1 MiB"));
}
