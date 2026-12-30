//! Files that a person drags in from another application, such as the file manager.
use super::*;
use crate::desktop::forms::files::{self, Batch, Reader, MAX_BATCH};
use exact_core_engine::drag::FileDrag;
use std::path::PathBuf;

type Path = Vec<(DropReceiver, [f64; 4])>;

/// The regular files of a drag, each with its name.
type Files = Rc<[(PathBuf, String)]>;

#[derive(Default)]
enum Offer {
    #[default]
    Unread,
    Reading,
    Refused,
    Files(Files),
}

pub(super) struct Outside {
    drop: gdk::Drop,
    id: u64,
    offer: Offer,
    /// Each `dropAccept` that the names were checked against, and whether it takes them all.
    checked: Vec<(String, bool)>,
    hover: (f64, f64, DragAction),
    preview: Option<(u64, Path)>,
}

/// A release on a target. The drag of the other application ends with the answer.
pub(in crate::desktop) struct Landing {
    id: u64,
    pub target: Target,
    receiver: DropReceiver,
    point: [f64; 4],
    answer: oneshot::Sender<bool>,
}

/// What the import thread copied for a release.
pub(in crate::desktop) struct Copied {
    landing: Landing,
    result: Result<Batch, &'static str>,
    busy: Arc<Reader>,
}

/// Whether `drop` comes from another application and can be read as files.
pub(super) fn offers_files(drop: &gdk::Drop) -> bool {
    drop.drag().is_none()
        && drop
            .formats()
            .union_deserialize_types()
            .contains_type(gdk::FileList::static_type())
}

async fn read(drop: &gdk::Drop) -> Option<Files> {
    let kind = gdk::FileList::static_type();
    let value = drop.read_value_future(kind, glib::Priority::DEFAULT).await;
    let files = value.ok()?.get::<gdk::FileList>().ok()?.files();
    let paths: Vec<_> = files.iter().map(|file| file.path()).collect();
    // A file on a network drive can take long to look up.
    let named = gtk4::gio::spawn_blocking(move || named(paths));
    named.await.ok()?.map(Rc::from)
}

/// `None` if there are too many, or one is a folder, a link, no local file or without a name in
/// UTF-8.
fn named(paths: Vec<Option<PathBuf>>) -> Option<Vec<(PathBuf, String)>> {
    if paths.is_empty() || paths.len() > MAX_BATCH {
        return None;
    }
    let named = paths.into_iter().map(|path| {
        let path = path?;
        let regular = std::fs::symlink_metadata(&path).ok()?.is_file();
        let name = path.file_name()?.to_str()?.to_owned();
        regular.then_some((path, name))
    });
    named.collect()
}

fn takes(accept: &str, files: &Files) -> bool {
    let kinds: Vec<_> = accept.split(',').map(str::trim).collect();
    let any = |kind: &&str| {
        let all = ["files", "*/*", "x-exact/file"];
        all.iter().any(|name| kind.eq_ignore_ascii_case(name))
    };
    kinds.iter().any(any) || files.iter().all(|(_, name)| files::accepts(&kinds, name))
}

impl Outside {
    /// Whether the target takes all of the files. `false` until their names are known.
    fn fits(&mut self, receiver: &DropReceiver) -> bool {
        let (Offer::Files(files), Some(accept)) = (&self.offer, receiver.files()) else {
            return false;
        };
        if let Some((_, fits)) = self.checked.iter().find(|(list, _)| list == accept) {
            return *fits;
        }
        let fits = takes(accept, files);
        self.checked.push((accept.to_owned(), fits));
        fits
    }
}

impl Display {
    fn over_files(&self, drop: &gdk::Drop) -> bool {
        let outside = self.outside.borrow();
        outside.as_ref().is_some_and(|held| held.drop == *drop)
    }

    /// The operation for files from another application at this point.
    pub(super) fn files_status(
        self: &Rc<Self>,
        root: &Widget,
        drop: &gdk::Drop,
        x: f64,
        y: f64,
    ) -> DragAction {
        if !self.over_files(drop) {
            if !offers_files(drop) {
                return DragAction::empty();
            }
            self.leave_files(None);
            let id = self.serial.get() + 1;
            self.serial.set(id);
            self.outside.replace(Some(Outside {
                drop: drop.clone(),
                id,
                offer: Offer::Unread,
                checked: Vec::new(),
                hover: (x, y, DragAction::empty()),
                preview: None,
            }));
            self.watch_files(root, id);
        }
        let mut outside = self.outside.borrow_mut();
        let Some(held) = outside.as_mut() else {
            return DragAction::empty();
        };
        let mut wanted = false;
        let copies = drop.actions().contains(DragAction::COPY);
        let aim = self.aim(root, x, y, |receiver| {
            wanted = copies && receiver.files().is_some();
            copies && held.fits(receiver)
        });
        if wanted && matches!(held.offer, Offer::Unread) {
            held.offer = Offer::Reading;
            self.read_files(drop.clone());
        }
        let action = match aim {
            Some(_) => DragAction::COPY,
            None => DragAction::empty(),
        };
        held.hover = (x, y, action);
        if let Some(aim) = aim.filter(|a| a.path.iter().any(|(site, _)| site.observes())) {
            let shown = (self.frame.get(), aim.path);
            if held.preview.as_ref() != Some(&shown) {
                self.send(Event::Files {
                    id: held.id,
                    frame: shown.0,
                    target: aim.target,
                    path: shown.1.clone(),
                });
                held.preview = Some(shown);
            }
        } else if held.preview.take().is_some() {
            self.send(Event::FilesLeft(held.id));
        }
        action
    }

    fn read_files(self: &Rc<Self>, drop: gdk::Drop) {
        let ui = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let files = read(&drop).await;
            let Some(ui) = ui.upgrade() else { return };
            let mut outside = ui.outside.borrow_mut();
            if let Some(held) = outside.as_mut().filter(|held| held.drop == drop) {
                held.offer = files.map_or(Offer::Refused, Offer::Files);
            }
        });
    }

    // The files are read, and the page scrolls and changes, without another motion event.
    fn watch_files(self: &Rc<Self>, root: &Widget, id: u64) {
        let ui = self.clone();
        root.add_tick_callback(move |root, _| {
            let held = {
                let outside = ui.outside.borrow();
                let held = outside.as_ref().filter(|held| held.id == id);
                held.map(|held| (held.drop.clone(), held.hover))
            };
            let Some((drop, (x, y, last))) = held else {
                return glib::ControlFlow::Break;
            };
            let action = ui.files_status(root, &drop, x, y);
            if action != last {
                drop.status(action, action);
            }
            glib::ControlFlow::Continue
        });
    }

    /// Ends the hover of `drop`, or of any drag.
    pub(super) fn leave_files(&self, drop: Option<&gdk::Drop>) {
        let mut outside = self.outside.borrow_mut();
        let left = outside.take_if(|held| drop.is_none_or(|drop| held.drop == *drop));
        if let Some(held) = left.filter(|held| held.preview.is_some()) {
            self.send(Event::FilesLeft(held.id));
        }
    }

    /// Hands the files that the person released here to their target.
    pub(super) fn drop_files(self: &Rc<Self>, root: &Widget, drop: &gdk::Drop, x: f64, y: f64) {
        let landing = if self.over_files(drop) && drop.actions().contains(DragAction::COPY) {
            let mut outside = self.outside.borrow_mut();
            let held = outside.as_mut().unwrap();
            self.aim(root, x, y, |receiver| held.fits(receiver))
        } else {
            None
        };
        let held = match landing {
            Some(_) => self.outside.take(),
            None => None,
        };
        let (
            Some(aim),
            Some(Outside {
                id,
                offer: Offer::Files(files),
                ..
            }),
        ) = (landing, held)
        else {
            self.leave_files(Some(drop));
            // The target can go away after the other application has seen its copy, and GTK leaves
            // a drop that nobody takes open.
            drop.finish(DragAction::empty());
            return;
        };
        let (answer, taken) = oneshot::channel();
        let landing = Landing {
            id,
            target: aim.target,
            receiver: aim.receiver,
            point: aim.point,
            answer,
        };
        let paths = files.iter().map(|(path, _)| path.clone()).collect();
        self.send(Event::Land(landing, paths));
        let (ui, drop) = (self.clone(), drop.clone());
        glib::spawn_future_local(async move {
            // The other application can remove what it offers once the drag ends, so the copies
            // come first.
            let taken = taken.await;
            if taken.is_err() {
                ui.send(Event::FilesLeft(id));
            }
            drop.finish(match taken {
                Ok(true) => DragAction::COPY,
                _ => DragAction::empty(),
            });
        });
    }
}

impl Session {
    pub(super) fn show_files(
        &mut self,
        engine: &mut CoreEngine,
        id: u64,
        path: &Path,
    ) -> Result<(), String> {
        if self.files.as_ref().is_none_or(|(held, _)| *held != id) {
            // The files of an earlier drag can still be on their way to its target.
            if let Some((_, mut earlier)) = self.files.take() {
                engine.preview_files(&mut earlier, &[])?;
            }
            self.files = engine.begin_files().map(|drag| (id, drag));
        }
        match &mut self.files {
            Some((_, drag)) => engine.preview_files(drag, path),
            None => Ok(()),
        }
    }

    pub(super) fn leave_files(&mut self, engine: &mut CoreEngine, id: u64) -> Result<(), String> {
        match self.files.take_if(|(held, _)| *held == id) {
            Some((_, mut drag)) => engine.preview_files(&mut drag, &[]),
            None => Ok(()),
        }
    }

    /// Hands the copies to the target. Without them it hears that the import failed.
    pub fn land(
        &mut self,
        engine: &mut CoreEngine,
        landing: &Landing,
        copies: Option<&str>,
    ) -> Result<bool, String> {
        let held: Option<(u64, FileDrag)> = self.files.take_if(|(held, _)| *held == landing.id);
        let Some(drag) = held.map(|(_, drag)| drag).or_else(|| engine.begin_files()) else {
            return Ok(false);
        };
        engine.drop_files(drag, &landing.receiver, landing.point, copies)
    }
}

/// Starts to copy the files of a release.
pub(in crate::desktop) fn copy(
    store: &mut files::Store,
    landing: Landing,
    paths: Vec<PathBuf>,
    session: &mut Session,
    tx: &Sender<Action>,
    port: Option<&windows::Port>,
    host: &mut impl backend::Backend,
) -> Result<(), String> {
    // The listeners around the target hear the end now, and the target keeps its preview.
    let target = Event::Files {
        id: landing.id,
        frame: 0,
        target: landing.target,
        path: vec![(landing.receiver.clone(), landing.point)],
    };
    host.transfer(session, target)?;
    let cancel = gtk4::gio::Cancellable::new();
    let (held, busy) = match store.begin(port, &cancel) {
        Ok(begun) => begun,
        Err(why) => return refuse(landing, why, session, host),
    };
    let tx = tx.clone();
    let _ = thread::Builder::new().spawn(move || {
        let result = files::copy(paths, held, &cancel);
        let copied = Copied {
            landing,
            result,
            busy,
        };
        let _ = tx.send(Action::Transfer(Box::new(Event::Copied(copied))));
    });
    Ok(())
}

/// Hands the complete copies to the app.
pub(in crate::desktop) fn deliver(
    store: &mut files::Store,
    copied: Copied,
    session: &mut Session,
    host: &mut impl backend::Backend,
) -> Result<(), String> {
    let landing = copied.landing;
    if !store.reads(&copied.busy) {
        return Ok(());
    }
    let batch = match copied.result {
        Ok(batch) => batch,
        Err(why) => return refuse(landing, why, session, host),
    };
    batch.announce(host);
    let taken = host.land(session, &landing, Some(&batch.wire))?;
    if taken {
        store.keep(batch);
    }
    let _ = landing.answer.send(taken);
    Ok(())
}

fn refuse(
    landing: Landing,
    why: &str,
    session: &mut Session,
    host: &mut impl backend::Backend,
) -> Result<(), String> {
    eprintln!("The window did not take the files that were dropped. {why}");
    host.land(session, &landing, None)?;
    let _ = landing.answer.send(false);
    Ok(())
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
