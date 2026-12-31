//! Which rendition of an HLS stream plays (LLP 1042).
use gstreamer::{self as gst, glib, prelude::*};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// The box of a video in pixels of the screen.
#[derive(Clone, Copy, Default, PartialEq)]
pub(in crate::desktop) struct Room {
    pub size: (u32, u32),
    /// The `object-fit` of the picture, as `image_box` takes it.
    pub fit: u32,
}

/// The longest master playlist that the host reads. A longer one keeps the ordinary start and has
/// no limit.
const LIMIT: usize = 128 << 10;
/// How many measurements count, and for how long.
const SAMPLES: usize = 4;
const FRESH: Duration = Duration::from_secs(30);
/// The share of a measured rate that a rendition may need. The demuxer steps down above the same
/// share (`bandwidth-target-ratio`), so it keeps a start that this allows.
const SHARE: f64 = 0.8;

/// What the streams of one window measured last, in bits a second.
#[derive(Clone, Default)]
pub(in crate::desktop) struct Rates(Arc<Mutex<VecDeque<(Instant, u32)>>>);

impl Rates {
    pub(super) fn record(&self, at: Instant, rate: u32) {
        if rate > 0 {
            let mut all = self.0.lock().unwrap();
            all.push_back((at, rate));
            if all.len() > SAMPLES {
                all.pop_front();
            }
        }
    }

    /// The rate that a rendition may need at `at`, or none without a recent measurement.
    pub(super) fn budget(&self, at: Instant) -> Option<f64> {
        let all = self.0.lock().unwrap();
        let fresh = all
            .iter()
            .filter(|(then, _)| at.saturating_duration_since(*then) < FRESH);
        fresh
            .map(|(_, rate)| f64::from(*rate) * SHARE)
            .reduce(f64::max)
    }
}

/// Guides the demuxer of one player: where a stream starts, and how high it may go.
#[derive(Clone, Default)]
pub(in crate::desktop) struct Guide {
    /// The app asks for the best start.
    best: bool,
    rates: Rates,
    stream: Arc<Mutex<Stream>>,
}

#[derive(Default)]
struct Stream {
    room: Room,
    speed: f64,
    renditions: Vec<Rendition>,
    demuxer: Option<glib::WeakRef<gst::Element>>,
}

impl Stream {
    /// Sets the highest rate that the demuxer may switch to.
    fn bound(&self) {
        let demuxer = self.demuxer.as_ref().and_then(|d| d.upgrade());
        if let (Some(demuxer), Some(most)) = (demuxer, most(&self.renditions, self.room)) {
            // The demuxer divides the limit by the speed and drops the fraction.
            let most = (f64::from(most) * self.speed.max(1.)) as u32;
            demuxer.set_property("max-bitrate", most.saturating_add(1));
        }
    }
}

impl Guide {
    pub fn new(room: Room, best: bool, rates: Rates) -> Self {
        let stream = Stream {
            room,
            ..Stream::default()
        };
        Self {
            best,
            rates,
            stream: Arc::new(Mutex::new(stream)),
        }
    }

    /// Follows the box. One without a size keeps the limit of the last.
    pub fn fit(&self, room: Room) {
        if room.size.0 > 0 && room.size.1 > 0 {
            let mut stream = self.stream.lock().unwrap();
            stream.room = room;
            stream.bound();
        }
    }

    pub(super) fn pace(&self, speed: f64) {
        let mut stream = self.stream.lock().unwrap();
        stream.speed = speed;
        stream.bound();
    }

    /// Guides the streams of `pipe`. The demuxer has the master playlist before it chooses, so the
    /// host reads it there and asks the server for nothing.
    pub(super) fn watch(&self, pipe: &gst::Element) {
        let Some(bin) = pipe.dynamic_cast_ref::<gst::Bin>() else {
            return;
        };
        let guide = self.clone();
        bin.connect_deep_element_added(move |_, _, demuxer| {
            if !is_demuxer(Some(demuxer.upcast_ref())) {
                return;
            }
            let rates = guide.rates.clone();
            demuxer.connect_notify(Some("current-bandwidth"), move |demuxer, _| {
                rates.record(Instant::now(), demuxer.property("current-bandwidth"));
            });
            if let Some(pad) = demuxer.static_pad("sink") {
                guide.read(&pad, demuxer.downgrade());
            }
        });
    }

    fn read(&self, pad: &gst::Pad, demuxer: glib::WeakRef<gst::Element>) {
        let (guide, master) = (self.clone(), Mutex::new(Vec::new()));
        let kinds = gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM;
        pad.add_probe(kinds, move |_, info| {
            let mut master = master.lock().unwrap();
            if let Some(bytes) = info.buffer().and_then(|b| b.map_readable().ok()) {
                if master.len() + bytes.len() > LIMIT {
                    return gst::PadProbeReturn::Remove;
                }
                master.extend_from_slice(&bytes);
            }
            let ends = info
                .event()
                .is_some_and(|e| e.type_() == gst::EventType::Eos);
            if !ends {
                return gst::PadProbeReturn::Ok;
            }
            let renditions = renditions(&String::from_utf8_lossy(&master));
            let mut stream = guide.stream.lock().unwrap();
            stream.renditions = renditions;
            stream.demuxer = Some(demuxer.clone());
            stream.bound();
            if guide.best {
                let budget = guide.rates.budget(Instant::now());
                let budget = budget.map(|rate| rate / stream.speed.max(1.));
                let best = best(&stream.renditions, stream.room, budget);
                if let (Some(demuxer), Some(best)) = (demuxer.upgrade(), best) {
                    demuxer.set_property("start-bitrate", best);
                }
            }
            gst::PadProbeReturn::Remove
        });
    }
}

/// Whether `object` reads HLS playlists.
pub(super) fn is_demuxer(object: Option<&gst::Object>) -> bool {
    let factory = object.and_then(|o| o.downcast_ref::<gst::Element>()?.factory());
    factory.is_some_and(|f| f.name() == "hlsdemux2")
}

#[derive(Clone, Copy)]
pub(super) struct Rendition {
    size: (u32, u32),
    /// The bits a second by which the demuxer knows it.
    rate: u32,
}

impl Rendition {
    fn pixels(&self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1)
    }
}

/// The renditions of a master playlist that have a `RESOLUTION`.
pub(super) fn renditions(master: &str) -> Vec<Rendition> {
    let read = |line: &str| {
        let list = line.trim_end().strip_prefix("#EXT-X-STREAM-INF:")?;
        let (w, h) = attribute(list, "RESOLUTION")?.split_once('x')?;
        let rate = |name| attribute(list, name)?.parse().ok().filter(|rate| *rate > 0);
        Some(Rendition {
            size: (w.parse().ok()?, h.parse().ok()?),
            // The demuxer compares the average too, if the playlist has it.
            rate: rate("AVERAGE-BANDWIDTH").or_else(|| rate("BANDWIDTH"))?,
        })
    };
    master.lines().filter_map(read).collect()
}

/// The rate of the rendition to start at: the largest one that fits the room, or the smallest if
/// none does. With a `budget`, the largest of those within it, or the cheapest if none is.
pub(super) fn best(all: &[Rendition], room: Room, budget: Option<f64>) -> Option<u32> {
    let (width, height) = room.size;
    if width == 0 || height == 0 {
        return None;
    }
    let size = |r: &&Rendition| (r.pixels(), r.rate);
    let fitting = all
        .iter()
        .filter(|Rendition { size: (w, h), .. }| match room.fit {
            3 => *w <= width || *h <= height,
            _ => *w <= width && *h <= height,
        });
    let affordable = |r: &&Rendition| budget.is_none_or(|budget| f64::from(r.rate) <= budget);
    let best = fitting.clone().filter(affordable).max_by_key(size);
    let best = best.or_else(|| fitting.min_by_key(|r| r.rate));
    Some(best.or_else(|| all.iter().min_by_key(size))?.rate)
}

/// The highest rate that shows more in the room. The smallest rendition that the room does not
/// enlarge is as sharp there as a larger one. Without one, every rendition is allowed, and with
/// `none` too, because each shows at its own size.
pub(super) fn most(all: &[Rendition], room: Room) -> Option<u32> {
    let (width, height) = room.size;
    if width == 0 || height == 0 {
        return None;
    }
    let enough = all
        .iter()
        .filter(|Rendition { size: (w, h), .. }| match room.fit {
            2 | 5 => *w >= width || *h >= height,
            4 => false,
            _ => *w >= width && *h >= height,
        });
    let enough = enough.map(Rendition::pixels).min().unwrap_or(u64::MAX);
    let useful = all.iter().filter(|r| r.pixels() <= enough);
    useful.map(|r| r.rate).max()
}

/// A value of an attribute list. A quoted value can hold commas.
fn attribute<'a>(list: &'a str, name: &str) -> Option<&'a str> {
    let mut quoted = false;
    let mut fields = list.split(move |c| {
        quoted ^= c == '"';
        c == ',' && !quoted
    });
    fields.find_map(|field| field.trim_start().strip_prefix(name)?.strip_prefix('='))
}
