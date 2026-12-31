//! The start of an HLS stream (LLP 1042).
use gstreamer::{self as gst, prelude::*};
use std::sync::{Arc, Mutex};

use exact_linux_api::videos::LIMIT;
pub(super) use exact_linux_api::videos::{best, Room};

/// Starts the streams of `pipe` at the sharpest rendition that fits `room`. The demuxer has the
/// master playlist before it chooses, so the host reads it there and asks the server for nothing.
pub(super) fn start_best(pipe: &gst::Element, room: Room) {
    let Some(bin) = pipe.dynamic_cast_ref::<gst::Bin>() else {
        return;
    };
    bin.connect_deep_element_added(move |_, _, demuxer| {
        if !is_demuxer(Some(demuxer.upcast_ref())) {
            return;
        }
        let (Some(pad), demuxer) = (demuxer.static_pad("sink"), demuxer.downgrade()) else {
            return;
        };
        let master = Arc::new(Mutex::new(Vec::new()));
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
            let best = best(&String::from_utf8_lossy(&master), room);
            if let (Some(demuxer), Some(best)) = (demuxer.upgrade(), best) {
                demuxer.set_property("start-bitrate", best);
            }
            gst::PadProbeReturn::Remove
        });
    });
}

/// Whether `object` reads HLS playlists.
pub(super) fn is_demuxer(object: Option<&gst::Object>) -> bool {
    let factory = object.and_then(|o| o.downcast_ref::<gst::Element>()?.factory());
    factory.is_some_and(|f| f.name() == "hlsdemux2")
}
