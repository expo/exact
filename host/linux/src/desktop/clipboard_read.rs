//! Read the clipboard's text for the press that asked (LLP 1172.008 E3).
use crate::providers::{Package, Presentation};
use exact_module_schema::local::clipboard::MAX_READ_BYTES;
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::{
    future::{select, Either},
    StreamExt,
};
use gtk4::{glib, prelude::*, Window};
use std::time::Duration;

/// The app that copied the text sends it, and may have stopped answering.
const WAIT: Duration = Duration::from_secs(5);

impl Package {
    pub fn clipboard_reader(bytes: &[u8]) -> Result<Self, String> {
        Self::linked(bytes, || unreachable!("the window reads the clipboard"))
    }
}

/// The reads that wait for the clipboard's owner. Dropping them ends them.
pub(super) struct Reads {
    pub requests: UnboundedReceiver<Presentation>,
    pub wait: Duration,
}

impl Reads {
    pub fn new(requests: UnboundedReceiver<Presentation>) -> Self {
        let wait = WAIT;
        Self { requests, wait }
    }

    /// Answers each read when its text arrives, whatever the window shows meanwhile.
    pub async fn serve(self, parent: &Window) {
        let wait = self.wait;
        let answer = |request: Presentation| async move {
            // Reading for a call that has ended could still show the person a system notice.
            let result = if request.live() && parent.is_mapped() && parent.is_active() {
                text(parent, wait).await
            } else {
                Err("readText requires the active window".into())
            };
            request.finish(result.map(|text| serde_json::json!({ "text": text })));
        };
        self.requests.for_each_concurrent(None, answer).await
    }
}

async fn text(parent: &Window, wait: Duration) -> Result<Option<String>, String> {
    let clipboard = parent.clipboard();
    // An empty clipboard, or one that holds only pictures or files, offers no text.
    let offered = clipboard.formats().union_deserialize_types();
    if !offered.contains_type(String::static_type()) {
        return Ok(None);
    }
    let read = Box::pin(clipboard.read_text_future());
    let text = match select(read, glib::timeout_future(wait)).await {
        Either::Left((Ok(text), _)) => text.unwrap_or_default(),
        Either::Left((Err(e), _)) => return Err(format!("Cannot read the clipboard: {e}")),
        Either::Right(_) => return Err("The app that copied the text does not answer".into()),
    };
    if text.len() > MAX_READ_BYTES {
        return Err("The clipboard holds more than 1 MiB of text".into());
    }
    Ok((!text.is_empty()).then(|| text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::{Mail, Mailbox};
    use crate::desktop::{editor, native::DialogSlot, views};
    use crate::providers::{tests::Pasting, Fields};
    use gtk4::gdk::{subclass::prelude::*, ContentFormats, ContentProvider, Texture};
    use std::{cell::Cell, future::Future, pin::Pin, rc::Rc, sync::Arc, time::Instant};

    #[gtk4::test]
    #[ignore = "requires a GTK display"]
    fn the_window_reads_text_of_at_most_one_mebibyte() {
        let window = Window::new();
        window.present();
        let clipboard = window.clipboard();
        let read = || glib::MainContext::default().block_on(text(&window, WAIT));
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

    /// An app that owns the clipboard and has stopped answering.
    #[derive(Default)]
    pub struct Silent(Cell<usize>);

    #[glib::object_subclass]
    impl ObjectSubclass for Silent {
        const NAME: &'static str = "ExactSilentOwner";
        type Type = SilentOwner;
        type ParentType = ContentProvider;
    }

    impl ObjectImpl for Silent {}

    impl ContentProviderImpl for Silent {
        fn formats(&self) -> ContentFormats {
            ContentFormats::new(&["text/plain;charset=utf-8"])
        }

        fn write_mime_type_future(
            &self,
            _: &str,
            _: &gtk4::gio::OutputStream,
            _: glib::Priority,
        ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
            self.0.set(self.0.get() + 1);
            Box::pin(std::future::pending())
        }
    }

    glib::wrapper! {
        pub struct SilentOwner(ObjectSubclass<Silent>) @extends ContentProvider;
    }

    fn pause(time: Duration) {
        glib::MainContext::default().block_on(glib::timeout_future(time));
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < end, "waited too long for {what}");
            pause(Duration::from_millis(10));
        }
    }

    fn edit(_: &str, _: &str, _: &Fields) -> Result<editor::Action, String> {
        let editor = editor::Editor {
            title: "Edit".into(),
            content: gtk4::Label::new(None).upcast(),
            finish: Box::new(|_| "edited".to_owned()),
        };
        Ok(editor.encode())
    }

    fn editing() -> bool {
        let mut windows = Window::list_toplevels().into_iter();
        windows.any(|w| {
            let w = w.downcast::<Window>().unwrap();
            w.title().as_deref() == Some("Edit") && w.is_mapped()
        })
    }

    /// Drops what the window awaits, as closing it does.
    fn end(serving: glib::JoinHandle<()>) {
        serving.abort();
    }

    #[gtk4::test]
    #[ignore = "requires a GTK display"]
    fn a_silent_owner_holds_up_no_dialog_and_ends_with_its_limit_or_the_window() {
        const LIMIT: Duration = Duration::from_millis(1500);
        let app = Pasting::new();
        let mut calls = app.services();
        let factories = [views::Bindings {
            package: "local/meter",
            views: &[],
            present: Some(edit),
        }];
        let registry = views::Registry::bind(&app.plan, &calls, &factories).unwrap();
        let (window, root) = (Window::new(), gtk4::Overlay::new());
        let page = gtk4::ScrolledWindow::new();
        root.set_child(Some(&page));
        window.set_child(Some(&root));
        window.present();
        until("the window", || window.is_active() && window.is_mapped());
        let card = Rc::new(DialogSlot::new(&root));
        let serve = |calls: &mut _| {
            let inbox = editor::Inbox::connect(calls, &factories, &registry).unwrap();
            let mut inbox = inbox.unwrap();
            inbox.reads.as_mut().unwrap().wait = LIMIT;
            let (window, card) = (window.clone(), card.clone());
            glib::spawn_future_local(async move { editor::serve(Some(inbox), &window, card).await })
        };
        let mail = Arc::new(Mailbox::default());
        let replies = || {
            let replies = mail.take(true).into_iter().map(|mail| match mail {
                Mail::Called(key, reply) => (key, reply.map_err(|e| e.message)),
                _ => panic!("expected a reply"),
            });
            replies.collect::<Vec<_>>()
        };
        let owner: SilentOwner = glib::Object::new();
        let clipboard = window.clipboard();
        clipboard.set_content(Some(&owner)).unwrap();

        let serving = serve(&mut calls);
        until("the focus", || calls.foreground.active());
        app.press(&mut calls, 1, "readText", &mail);
        until("the owner", || owner.imp().0.get() == 1);
        app.press(&mut calls, 2, "read", &mail);
        until("the dialog", editing);
        assert!(replies().is_empty(), "the dialog waited for the read");
        pause(LIMIT);
        let replied = replies();
        let [(1, Err(refusal))] = &replied[..] else {
            panic!("expected one refused read, got {replied:?}")
        };
        assert!(refusal.contains("does not answer"), "{refusal}");
        assert!(editing(), "the read closed the dialog");
        end(serving);
        until("the dialog's end", || !editing());
        // Without a window manager, no window has the focus now.
        window.present();

        // A press inside a dialog of the page reads too.
        let serving = serve(&mut calls);
        until("the focus", || calls.foreground.active());
        card.display(&page, true);
        assert!(card.is_open());
        clipboard.set_text("npm run build");
        app.press(&mut calls, 3, "readText", &mail);
        pause(LIMIT / 2);
        assert!(matches!(&replies()[..], [(3, Ok(_))]));

        clipboard.set_content(Some(&owner)).unwrap();
        app.press(&mut calls, 4, "readText", &mail);
        until("the owner", || owner.imp().0.get() == 2);
        end(serving);
        pause(LIMIT * 2);
        assert!(replies().is_empty(), "the read outlived its window");
    }
}
