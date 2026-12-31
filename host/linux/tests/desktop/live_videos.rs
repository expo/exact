//! A video in a window that a signed release replaces (LLP 1042).
use super::*;
use crate::desktop::{
    origin::tests::{channels, target, wait_for},
    updates::tests::{
        common::{Fixture, NOW},
        metadata,
    },
    video::Event as Played,
    worker::{self, Frame, Target},
    LaunchUrl,
};
use exact_plan::EventKind::Ended;
use std::sync::atomic::AtomicBool;

const CLIP: &str = "assets/numbers.mp4";
/// The second release shows this one too.
const SECOND: &str = "assets/second.mp4";
const NUMBERS: &[u8] =
    include_bytes!("../../../../web/tests/fixtures/video-part/assets/numbers.mp4");

/// A release with videos of the app's own files. The end of the first counts up.
fn release(label: &str, clips: &[&str]) -> Vec<u8> {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("assets")).unwrap();
    for clip in clips {
        fs::write(root.path().join(clip), NUMBERS).unwrap();
    }
    let clip = clips[0];
    let place = "      button \"Increment\"";
    let source = SOURCE.replace("Morning", label).replacen(
        place,
        &format!("      video \"{clip}\" id=\"clip\" ended=increment width=256 height=100\n      button \"Back\" press=back\n{place}"),
        1,
    );
    let source = source.replacen(
        "  action check:",
        "  action back:\n    fastSeek(\"clip\", 1)\n  action check:",
        1,
    );
    let more = clips[1..].iter();
    let more = more.map(|clip| format!("      video \"{clip}\" width=256 height=100\n"));
    let source = source + &more.collect::<String>();
    package_in(root.path(), &source, SLOTS).unwrap()
}

/// The installed app, with its clip beside it.
fn installed() -> (Fixture, Installation) {
    let (f, install) = app(api::Provider::Live, release("Morning", &[CLIP]));
    let folder = &install.config.embedded_dir;
    fs::create_dir_all(folder.join("assets")).unwrap();
    for clip in [CLIP, SECOND] {
        fs::write(folder.join(clip), NUMBERS).unwrap();
    }
    (f, install)
}

#[test]
fn seeded_an_update_needs_the_clips_that_the_installed_app_has() {
    let (f, install) = installed();
    let other = release("Evening", &["assets/other.mp4"]);
    let signed = metadata(
        &f,
        1,
        &[("app.exact", &other), ("evolution.json", EVOLUTION)],
    );
    let refused = install.install_at(&signed, &other, || Some(NOW));
    let refused = refused.unwrap_err();
    assert_eq!(refused.refusal.map(|r| r.reason), Some(Incompatible));
    assert!(
        refused.detail.contains("assets/other.mp4"),
        "{}",
        refused.detail
    );
    let opened = install.launch().unwrap();
    assert_eq!(opened.active_release(), ActiveRelease::Embedded);
    drop(opened);
    publish(&f, &install, 2, &release("Evening", &[CLIP, SECOND]));
}

struct End(mpsc::Sender<Action>);

impl Drop for End {
    fn drop(&mut self) {
        let _ = self.0.send(Action::End);
    }
}

#[test]
fn seeded_a_video_of_the_last_release_cannot_reach_the_next_one() {
    let (f, install) = installed();
    let session = install.launch().unwrap();
    let content = install.load(&session).unwrap();
    let (seen, measure) = (appearance::Seen::default(), Box::new(crate::font::Measurer));
    let (mut owner, host) =
        Owner::start(install, session, content, (540, 480), &seen, measure).unwrap();
    let start = Instant::now();
    publish(&f, &owner.install, 1, &release("Evening", &[CLIP, SECOND]));
    owner.painted(1, start).unwrap();
    owner.healthy(1, start + Duration::from_secs(30)).unwrap();

    let (channels, mut frames) = channels(
        LaunchUrl::default(),
        #[cfg(feature = "commands")]
        false,
    );
    let input = channels.input.clone();
    let ready = Arc::new(AtomicBool::new(false));
    let update = ready.clone();
    let window = std::thread::spawn(move || {
        // The worker waits for this window, also after a failure here.
        let _end = End(input.clone());
        let send = |action| input.send(action).unwrap();
        let clip = |f: &Frame| {
            f.controls
                .iter()
                .find(|c| c.video.is_some())
                .unwrap()
                .target
        };
        let ended = |target| {
            send(Action::Played(Box::new(Played {
                target,
                source: CLIP.into(),
                kind: Ended,
                time: None,
            })))
        };
        let node = |t: Target| (t.node, t.generation);
        let first = wait_for(&input, &mut frames, |f| target(f, "Count 0").is_some());
        send(Action::Presented(first.receipt.id));
        ended(clip(&first));
        let heard = wait_for(&input, &mut frames, |f| target(f, "Count 1").is_some());
        update.store(true, Ordering::Release);
        send(Action::Presented(heard.receipt.id));
        let next = wait_for(&input, &mut frames, |f| target(f, "Evening").is_some());
        let videos = next.controls.iter().filter_map(|c| c.video.as_ref());
        let videos = videos.map(|v| (v.facts.source.as_str(), v.permitted));
        assert_eq!(videos.collect::<Vec<_>>(), [(CLIP, true), (SECOND, true)]);
        // Only the visit tells the two videos apart.
        assert_eq!(node(clip(&first)), node(clip(&next)));
        send(Action::Presented(next.receipt.id));
        ended(clip(&first));
        send(Action::Size(520, 450));
        let still = wait_for(&input, &mut frames, |f| f.size == (520, 450));
        assert!(
            target(&still, "Count 1").is_some(),
            "the last release was heard"
        );
        send(Action::Presented(still.receipt.id));
        ended(clip(&next));
        let heard = wait_for(&input, &mut frames, |f| target(f, "Count 2").is_some());
        send(Action::Presented(heard.receipt.id));
        send(Action::Press(target(&heard, "Back").unwrap()));
        let moved = wait_for(&input, &mut frames, |f| !f.seeks.is_empty());
        assert_eq!(moved.seeks, [(clip(&next).node, 1.)]);
    });
    let mut control = |host: &mut Host, event: Event| {
        let idle = matches!(event, Event::Idle) && host.ready_for_update();
        if idle && ready.swap(false, Ordering::Acquire) {
            owner.check(host)?;
            assert!(owner.offer.is_some());
            return Ok(Step::None);
        }
        // The page says that an update waits before it is replaced.
        if !idle || owner.offer.is_none() {
            return Ok(Step::None);
        }
        assert!(owner.adopt(host)?);
        Ok(Step::Replace)
    };
    worker::drive::<false, _>(
        host,
        Default::default(),
        Default::default(),
        api::Images::default(),
        27.,
        start,
        channels,
        Some(&mut control),
    )
    .unwrap();
    window.join().unwrap();
}
