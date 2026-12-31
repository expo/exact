//! Each MTA worker owns one player. Release the mailbox lock before calling
//! a decoder or delivering a Contract event.
#[path = "../audio.rs"]
mod audio;
#[cfg(feature = "video-feed")]
#[path = "network.rs"]
mod network;
#[path = "parts.rs"]
mod parts;
#[path = "video.rs"]
mod video;

use crate::{AudioEvent, AudioTrack, MediaFiles};
pub(super) use audio::{button, media_key, Target};
pub(crate) use audio::{Admission, Status};
use audio::{Sample, State};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use windows::{
    core::{Error, IInspectable, Result, HSTRING},
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackSession, MediaPlayer},
    },
    Storage::Streams::IRandomAccessStream,
    Win32::{System::WinRT::*, UI::Shell::SHCreateMemStream},
};

#[derive(Clone, Copy, Default)]
pub(super) struct Video {
    /// The video's box in pixels.
    pub room: (u32, u32),
    pub target: Target,
    pub part: Option<display::VideoPart>,
    /// Whether the preferred first rendition should cover the box.
    #[cfg(feature = "video-feed")]
    pub best: Option<bool>,
}

pub(super) struct Playback {
    state: Arc<Mutex<State>>,
    signal: Arc<mpsc::SyncSender<()>>,
}

impl Playback {
    pub(super) fn start<'scope>(
        scope: &'scope thread::Scope<'scope, '_>,
        handle: usize,
        files: MediaFiles,
        timed: bool,
        seekable: bool,
        wake: impl Fn() + Send + Sync + 'static,
        publish: impl Fn(Option<bool>) + Send + 'scope,
    ) -> Self {
        let (signal, incoming) = mpsc::sync_channel(1);
        let signal = Arc::new(signal);
        // The open callback must not keep the worker alive after the window closes.
        let opened = Arc::downgrade(&signal);
        let state = Arc::new(Mutex::new(State::default()));
        state.lock().unwrap().timed = timed;
        state.lock().unwrap().seekable = seekable;
        let shared = state.clone();
        let wake = Arc::new(wake);
        scope.spawn(move || {
            let runtime = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            let mut current = None;
            #[cfg(feature = "video-feed")]
            let mut pending: Option<network::Opening> = None;
            loop {
                // SeekCompleted carries no token. A lost acknowledgment
                // retires this decoder before another seek can start.
                let started = shared.lock().unwrap().seeking();
                if let Some(at) = started {
                    let left = Duration::from_secs(5).saturating_sub(at.elapsed());
                    match incoming.recv_timeout(left) {
                        Ok(()) => (),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            let mut state = shared.lock().unwrap();
                            let load = state.load;
                            if state.seeking() == started && state.complete(load, AudioEvent::Error)
                            {
                                drop(state);
                                current = None;
                                wake();
                            }
                            continue;
                        }
                    }
                } else if incoming.recv().is_err() {
                    break;
                }
                let (load, track, video, part) = {
                    let state = shared.lock().unwrap();
                    (state.load, state.track.clone(), state.video, state.part)
                };
                if current.as_ref().is_some_and(|p: &Player| p.load != load) {
                    current = None;
                }
                #[cfg(feature = "video-feed")]
                if pending.as_ref().is_some_and(|p| {
                    p.retired() || track.as_ref().is_some_and(|t| t.paused && part.is_none())
                }) {
                    pending = None;
                }
                let Some(track) = track else {
                    publish(None);
                    continue;
                };
                if current.is_none() && shared.lock().unwrap().over(load) {
                    continue;
                }
                let mailbox = shared.clone();
                let notify = wake.clone();
                let finish = Arc::new(move |event| {
                    if mailbox.lock().unwrap().complete(load, event) {
                        notify();
                    }
                });
                let latest =
                    |state: &State| state.load == load && state.track.as_ref() == Some(&track);
                let result = match &mut current {
                    Some(active) => (|| {
                        if let Some(part) = part.filter(|_| active.parts.is_none()) {
                            active.player.Pause()?;
                            let parts = parts::Parts::attach(&active.player, part, opened.clone())?;
                            shared.lock().unwrap().attached(load, parts.start());
                            active.parts = Some(parts);
                        }
                        active.update(&shared, wake.as_ref())
                    })(),
                    None if track.paused && part.is_none() => Ok(()),
                    None => runtime.clone().and_then(|_| {
                        let local = || {
                            files.source(&track.source, video, || {
                                shared.lock().unwrap().reader(load)
                            })
                        };
                        #[cfg(not(feature = "video-feed"))]
                        let source = local()?;
                        #[cfg(feature = "video-feed")]
                        let source = match &files {
                            MediaFiles::Online(_, permit) if video && permit(&track.source) => {
                                let room = {
                                    let state = shared.lock().unwrap();
                                    state.best.map(|cover| exact_linux_api::videos::Room {
                                        size: state.room,
                                        cover,
                                    })
                                };
                                let Some(source) = network::Opening::poll(
                                    &mut pending,
                                    || shared.lock().unwrap().reader(load),
                                    &opened,
                                    &track.source,
                                    room,
                                )?
                                else {
                                    return Ok(());
                                };
                                if !latest(&shared.lock().unwrap()) {
                                    let _ = source.Close();
                                    return Ok(());
                                }
                                source
                            }
                            _ => local()?,
                        };
                        let mut reader = None;
                        let mut parts = None;
                        let (mailbox, signal) = (shared.clone(), opened.clone());
                        let stop = Arc::new(move |event| {
                            if mailbox.lock().unwrap().stop(load, event) {
                                if let Some(tx) = signal.upgrade() {
                                    let _ = tx.try_send(());
                                }
                            }
                        });
                        let mut active = Player::open(load, source, stop, |player| {
                            if timed {
                                listen(player, load, &shared, &wake, seekable && part.is_none())?;
                            }
                            if let Some(part) = part {
                                parts = Some(parts::Parts::attach(player, part, opened.clone())?);
                            }
                            if video {
                                reader = Some(video::attach(
                                    player,
                                    load,
                                    shared.clone(),
                                    opened.clone(),
                                    handle,
                                    wake.clone(),
                                )?);
                            }
                            if video || shared.lock().unwrap().pending_rate(load).is_some() {
                                let signal = opened.clone();
                                let opening = shared.clone();
                                let reject = finish.clone();
                                let ready = TypedEventHandler::<MediaPlayer, IInspectable>::new(
                                    move |sender, _| {
                                        if video
                                            && sender
                                                .as_ref()
                                                .is_none_or(|p| video::dimensions(p).is_err())
                                        {
                                            reject(AudioEvent::Error);
                                        } else if opening.lock().unwrap().validated(load) {
                                            if let Some(tx) = signal.upgrade() {
                                                let _ = tx.try_send(());
                                            }
                                        }
                                        Ok(())
                                    },
                                );
                                player.MediaOpened(&ready)?;
                            }
                            Ok(())
                        })?;
                        active.reader = reader;
                        active.parts = parts;
                        active.update(&shared, wake.as_ref())?;
                        current = Some(active);
                        Ok(())
                    }),
                };
                if result.is_err() {
                    current = None;
                    finish(AudioEvent::Error);
                }
                let mut state = shared.lock().unwrap();
                if latest(&state) {
                    let status = state.session(current.is_some());
                    drop(state);
                    publish(status);
                }
            }
            #[cfg(feature = "video-feed")]
            drop(pending);
            drop(current);
            if runtime.is_ok() {
                unsafe { RoUninitialize() };
            }
        });
        Self { state, signal }
    }

    #[cfg(test)]
    pub(super) fn pictures(&self) -> display::Pictures {
        let state = self.state.clone();
        Box::new(move |key| state.lock().unwrap().take_frame(key))
    }

    #[cfg(test)]
    pub(super) fn seeker(&self) -> impl Fn(&AudioTrack, f64) + 'static + use<> {
        let state = self.state.clone();
        move |track, seconds| state.lock().unwrap().seek(track, seconds)
    }

    /// DirectComposition reports a lost device through WM_PAINT. A paused
    /// video has no next frame to wake the worker for a device check.
    pub(super) fn expose(&self) {
        let state = self.state.lock().unwrap();
        if let Some(audio::FrameRequest {
            target: Target::Visual(..),
            paused: Some(_),
            ..
        }) = state.frame_request(state.load)
        {
            let _ = self.signal.try_send(());
        }
    }

    pub(super) fn update(
        &self,
        next: Option<&AudioTrack>,
        volume: Option<f64>,
        rate: Option<f64>,
        video: Option<Video>,
        minimized: bool,
        admission: Option<&Admission>,
        idle: impl FnOnce() -> bool,
    ) -> (Option<AudioEvent>, bool) {
        let mut state = self.state.lock().unwrap();
        state.video = video.is_some();
        #[cfg(feature = "video-feed")]
        {
            state.best = video.and_then(|v| v.best);
        }
        let Video {
            room, target, part, ..
        } = video.unwrap_or_default();
        state.room = room;
        let moved = state.place(target);
        let restored = state.minimized && !minimized;
        state.minimized = minimized;
        let changed = state.request_rate(rate) | state.update_playback(next, volume);
        // A plan can drop both bounds from a running timeline.
        let part = part.or_else(|| state.part.map(|_| display::VideoPart::default()));
        let selected = state.part != part;
        state.part = part;
        if moved
            || selected
            || restored
            || changed
            || state.ready()
            || (target != Target::Hidden && state.wants_still(state.load))
        {
            let _ = self.signal.try_send(());
        }
        let event = match admission {
            Some(gate) => gate.next(&mut state, idle),
            None => state.take_event(idle()),
        };
        (event, std::mem::take(&mut state.clear_picture))
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.state.lock().unwrap().update(None);
    }
}

fn listen(
    player: &MediaPlayer,
    load: u64,
    shared: &Arc<Mutex<State>>,
    wake: &Arc<impl Fn() + Send + Sync + 'static>,
    seekable: bool,
) -> Result<()> {
    let session = player.PlaybackSession()?;
    if seekable {
        let mailbox = shared.clone();
        let notify = wake.clone();
        session.SeekCompleted(
            &TypedEventHandler::<MediaPlaybackSession, IInspectable>::new(move |sender, _| {
                if let Some(t) = sender.as_ref().and_then(|s| s.Position().ok()) {
                    let mut state = mailbox.lock().unwrap();
                    if state.landed(load, t.Duration) && (!state.minimized || state.ready()) {
                        drop(state);
                        notify();
                    }
                }
                Ok(())
            }),
        )?;
    }
    for duration in [true, false] {
        let mailbox = shared.clone();
        let notify = wake.clone();
        let handler =
            TypedEventHandler::<MediaPlaybackSession, IInspectable>::new(move |sender, _| {
                if let Some(session) = sender.as_ref() {
                    let epoch = mailbox.lock().unwrap().epoch();
                    if !duration && epoch.is_none() {
                        return Ok(());
                    }
                    let sample = if duration {
                        session
                            .NaturalDuration()
                            .map(|t| Sample::Duration(t.Duration))
                    } else {
                        session.Position().map(|t| Sample::Position(t.Duration))
                    };
                    let mut state = mailbox.lock().unwrap();
                    if (duration || epoch == state.epoch())
                        && sample.is_ok_and(|s| state.sample(load, s))
                    {
                        drop(state);
                        notify();
                    }
                }
                Ok(())
            });
        if duration {
            session.NaturalDurationChanged(&handler)?;
        } else {
            session.PositionChanged(&handler)?;
        }
    }
    Ok(())
}

impl MediaFiles {
    fn source(
        &self,
        id: &str,
        video: bool,
        reader: impl FnOnce() -> std::sync::Weak<()>,
    ) -> Result<MediaSource> {
        let (mime, bytes) = match self {
            #[cfg(feature = "video-feed")]
            Self::Online(files, _) => {
                return Self::Snapshots(files.clone()).source(id, video, reader)
            }
            Self::Snapshots(files) => {
                let file = files.get(id).ok_or_else(Error::empty)?;
                (
                    file.mime,
                    unsafe { SHCreateMemStream(Some(&file.bytes)) }.ok_or_else(Error::empty)?,
                )
            }
            Self::Selected(files) => {
                let file = files.get(id).ok_or_else(Error::empty)?;
                (file.mime, file.stream(reader()))
            }
        };
        if video != (mime == "video/mp4") {
            return Err(Error::empty());
        }
        let stream: IRandomAccessStream =
            unsafe { CreateRandomAccessStreamOverStream(&bytes, BSOS_DEFAULT)? };
        MediaSource::CreateFromStream(&stream, &HSTRING::from(mime))
    }
}

struct Player {
    load: u64,
    player: MediaPlayer,
    source: MediaSource,
    paused: bool,
    volume: Option<f64>,
    released: bool,
    reader: Option<video::Reader>,
    parts: Option<parts::Parts>,
}

impl Player {
    fn update(&mut self, shared: &Mutex<State>, wake: &dyn Fn()) -> Result<()> {
        if shared.lock().unwrap().over(self.load) {
            self.end(shared, wake);
            return Ok(());
        }
        let desired = || shared.lock().unwrap().playback(self.load);
        let Some(settings @ (paused, volume, validated)) = desired() else {
            return Ok(());
        };
        if self.volume != volume {
            self.player.SetVolume(volume.unwrap_or(1.))?;
            self.volume = volume;
        }
        // Waiting for MediaOpened also keeps the first Play at the requested speed.
        let pending = shared.lock().unwrap().pending_rate(self.load);
        if let Some(speed) = pending {
            if !validated {
                return Ok(());
            }
            let accepted = if let Some(parts) = &self.parts {
                parts.rate(speed)
            } else {
                let session = self.player.PlaybackSession()?;
                let matches = || session.PlaybackRate().ok() == Some(speed);
                matches() || session.SetPlaybackRate(speed).is_ok() && matches()
            };
            if shared
                .lock()
                .unwrap()
                .rate_result(self.load, speed, accepted)
            {
                wake();
            }
        }
        // Recheck after native calls. A changed level or load has its own wake.
        if validated && !self.released && desired() == Some(settings) {
            self.player.SetIsMuted(false)?;
            self.released = true;
        }
        if let Some(parts) = &mut self.parts {
            if validated && desired() == Some(settings) {
                parts.update(&self.player, self.load, shared, paused, wake)?;
                if let Some(reader) = &mut self.reader {
                    if parts.holding_last_frame() {
                        reader.hold(self.load, shared, wake)?;
                    } else {
                        reader.show(&self.player, self.load, shared, wake)?;
                    }
                }
            }
            return Ok(());
        }
        if self.paused != paused {
            let notify = if paused {
                self.player.Pause()?;
                let mut state = shared.lock().unwrap();
                state.running(self.load, false) && !state.minimized
            } else if desired() == Some(settings) {
                let Some(notify) = State::start(shared, self.load, || self.player.Play())? else {
                    return Ok(());
                };
                notify
            } else {
                return Ok(());
            };
            self.paused = paused;
            if notify {
                wake();
            }
        }
        let target = shared.lock().unwrap().begin_seek(self.load);
        if let Some(ticks) = target {
            let session = self.player.PlaybackSession()?;
            if !session.CanSeek()? {
                return Err(Error::empty());
            }
            session.SetPosition(TimeSpan { Duration: ticks })?;
        } else if let Some(reader) = &mut self.reader {
            reader.show(&self.player, self.load, shared, wake)?;
        }
        Ok(())
    }

    /// The surface goes with the reader, once the window has the last frame.
    fn end(&mut self, shared: &Mutex<State>, wake: &dyn Fn()) {
        let mut reader = self.reader.take();
        let last = reader.as_mut().and_then(|r| r.last(&self.player, shared));
        if shared.lock().unwrap().end(self.load, last) {
            wake();
        }
    }

    fn open(
        load: u64,
        source: MediaSource,
        finish: Arc<dyn Fn(AudioEvent) + Send + Sync>,
        configure: impl FnOnce(&MediaPlayer) -> Result<()>,
    ) -> Result<Self> {
        let active = Self {
            load,
            player: MediaPlayer::new()?,
            source,
            paused: true,
            volume: None,
            released: false,
            reader: None,
            parts: None,
        };
        let player = &active.player;
        player.SetAutoPlay(false)?;
        player.CommandManager()?.SetIsEnabled(false)?;
        configure(player)?;
        let ended = finish.clone();
        player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            ended(AudioEvent::Ended);
            Ok(())
        }))?;
        player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            finish(AudioEvent::Error);
            Ok(())
        }))?;
        player.SetSource(&active.source)?;
        Ok(active)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.player.Close();
        let _ = self.source.Close();
    }
}

#[cfg(test)]
#[path = "../../tests/player/parts.rs"]
mod part_tests;
#[cfg(test)]
#[path = "../../tests/player/still.rs"]
mod still;

/// The window's callbacks borrow the players weakly. The engine must close the
/// workers before leaving its thread scope, while the display still exists.
pub(super) struct Players {
    active: Rc<RefCell<BTreeMap<u32, Playback>>>,
    feed: bool,
}

impl Players {
    pub fn connect<C: crate::Sources>(display: &mut crate::Display<C>, files: &MediaFiles) -> Self {
        #[cfg(feature = "video-feed")]
        let feed = matches!(files, MediaFiles::Online(..));
        #[cfg(not(feature = "video-feed"))]
        let feed = false;
        let active = Rc::new(RefCell::new(BTreeMap::<u32, Playback>::new()));
        if C::MEDIA_SEEK {
            let players = Rc::downgrade(&active);
            display.host.on_media_seek(move |track, seconds| {
                if let Some(players) = players.upgrade() {
                    for player in players.borrow().values() {
                        player.state.lock().unwrap().seek(track, seconds);
                    }
                }
            });
        }
        if C::VIDEO {
            let files = files.clone();
            let players = Rc::downgrade(&active);
            display.host.video_pictures_with(
                move |key| {
                    #[cfg(feature = "video-feed")]
                    if key.starts_with("\0video/") {
                        return true;
                    }
                    match &files {
                        MediaFiles::Snapshots(map) => {
                            map.get(key).is_some_and(|file| file.mime == "video/mp4")
                        }
                        MediaFiles::Selected(map) => {
                            map.get(key).is_some_and(|file| file.mime == "video/mp4")
                        }
                        #[cfg(feature = "video-feed")]
                        MediaFiles::Online(..) => false,
                    }
                },
                Box::new(move |key| {
                    let players = players.upgrade()?;
                    let map = players.borrow();
                    map.values().find_map(|player| {
                        let mut state = player.state.lock().unwrap();
                        state.take_frame(key)
                    })
                }),
            );
        }
        Self { active, feed }
    }

    pub fn expose(&self) {
        for player in self.active.borrow().values() {
            player.expose();
        }
    }

    pub fn update<C: crate::Sources>(
        &self,
        display: &mut crate::Display<C>,
        minimized: bool,
        admission: Option<&Admission>,
        start: impl Fn() -> Playback,
        mut idle: impl FnMut() -> bool,
    ) -> std::result::Result<bool, String> {
        let companion = display.host.companion();
        let mut active = self.active.borrow_mut();
        let mut changes = Vec::new();
        let multiple = companion.audio.len() > 1;
        if multiple && !self.feed {
            return Err("Windows supports one active media element.".into());
        }
        // Player owns one system session across track changes. A feed instead
        // gives each visible row a worker and retires it when the row leaves.
        let wanted: &[u32] = &[0];
        #[cfg(feature = "video-feed")]
        let visible;
        #[cfg(feature = "video-feed")]
        let wanted = if self.feed {
            visible = display.active_videos();
            visible.as_slice()
        } else {
            wanted
        };
        active.retain(|node, _| {
            let keep = wanted.contains(node);
            if !keep {
                if let Some(track) = companion.audio.get(node) {
                    changes.push((track.clone(), None, true));
                }
            }
            keep
        });
        for &node in wanted {
            let player = active.entry(node).or_insert_with(&start);
            let track = if self.feed {
                companion.audio.get(&node)
            } else {
                companion.audio.values().next()
            };
            let settings = track.and_then(|t| companion.playback.get(&t.node));
            let video = track.map(|t| t.node).filter(|node| {
                let meta = companion.nodes.get(node);
                C::VIDEO && meta.is_some_and(|m| m.semantic_tag.as_deref() != Some("audio"))
            });
            let video = video.map(|node| {
                let room = display.box_size(node);
                let shown = display.host.presented().and_then(|p| p.video);
                let target = if room.0 == 0 || room.1 == 0 {
                    Target::Hidden
                } else if multiple {
                    // Only one DirectComposition target can own this window.
                    Target::Painter
                } else {
                    let grid = display::frame::Grid::new(display.host.size(), display.view.shown);
                    Target::for_video(shown.filter(|v| v.node == node), grid)
                };
                Video {
                    room,
                    target,
                    part: settings.and_then(|s| s.part),
                    #[cfg(feature = "video-feed")]
                    best: companion
                        .videos
                        .get(&node)
                        .filter(|v| v.best)
                        .map(|_| companion.nodes[&node].object_fit == 3),
                }
            });
            let timed = C::MEDIA_TIME || C::MEDIA_RATE || video.is_some_and(|v| v.part.is_some());
            let volume = settings.and_then(|s| s.volume);
            let rate = track
                .filter(|_| C::MEDIA_RATE)
                .map(|_| settings.and_then(|s| s.rate).unwrap_or(1.));
            let (event, clear) = player.update(
                track,
                volume,
                rate,
                video,
                minimized,
                admission.filter(|_| timed),
                || timed && idle(),
            );
            if let Some(track) = track.filter(|_| clear || event.is_some()) {
                changes.push((track.clone(), event, clear));
            }
        }
        drop(active);
        let mut redraw = false;
        for (track, event, clear) in changes {
            if clear {
                #[cfg(feature = "video-feed")]
                display
                    .host
                    .forget_picture(&display::paint::video_key(&track));
                #[cfg(not(feature = "video-feed"))]
                display.host.forget_picture(&track.source);
                redraw |= display.host.stale();
            }
            if let Some(event) = event {
                display.host.audio_event(&track, event)?;
                redraw = true;
            }
        }
        Ok(redraw)
    }
}
