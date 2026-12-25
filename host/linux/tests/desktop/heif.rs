use super::{raster::Cache, *};
use std::{sync::mpsc, time::Duration};

const HEIC: &[u8] = include_bytes!("../photos/quarters.heic");
const AVIF: &[u8] = include_bytes!("../photos/quarters.avif");

/// The decoder is optional on a computer, so a test that needs it says when it is missing.
fn available(name: &str, bytes: &[u8]) -> bool {
    match installed(bytes, EDGE) {
        Ok(_) => true,
        Err(error) => {
            assert!(error.contains("heif-gdk-pixbuf"), "{error}");
            eprintln!("{name} unavailable on this computer: {error}");
            false
        }
    }
}

#[test]
fn seeded_photo_turns_and_mirrors_as_its_file_says() {
    // Stored 128 by 64 with red and blue above green and white, and an `irot`
    // box. An `imir` box has the same length, so a copy of the file can ask for
    // any turn, counted in quarters anticlockwise, or for either mirror.
    let color = |p: &[u8]| match [p[0] > 128, p[1] > 128, p[2] > 128] {
        [true, false, false] => 'r',
        [false, true, false] => 'g',
        [false, false, true] => 'b',
        [true, true, true] => 'w',
        _ => '?',
    };
    for (format, bytes) in [("HEIC", HEIC), ("AVIF", AVIF)] {
        if !available(format, bytes) {
            continue;
        }
        let at = bytes.windows(4).position(|w| w == b"irot").unwrap();
        for (kind, value, corners) in [
            (b"irot", 0, "rbgw"),
            (b"irot", 1, "bwrg"),
            (b"irot", 2, "wgbr"),
            (b"irot", 3, "grwb"),
            (b"imir", 0, "gwrb"),
            (b"imir", 1, "brwg"),
        ] {
            let mut file = bytes.to_vec();
            file[at..at + 4].copy_from_slice(kind);
            file[at + 4] = value;
            let (raster, natural) = installed(&file, 32).unwrap();
            let case = format!("{format} {} {value}", kind.escape_ascii());
            let upright = kind == b"irot" && value % 2 == 1;
            let turned = |w, h| if upright { (h, w) } else { (w, h) };
            assert_eq!(natural, turned(128, 64), "{case}");
            assert_eq!((raster.width, raster.height), turned(32, 16), "{case}");
            let (w, h) = (raster.width as usize, raster.height as usize);
            let pixel = |x, y| color(&raster.rgba[(y * w + x) * 4..]);
            let shown = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)];
            let shown = shown.map(|(x, y)| pixel(x, y)).iter().collect::<String>();
            assert_eq!(shown, corners, "{case}");
        }
    }
}

#[test]
fn seeded_photo_above_the_limit_is_refused_before_a_decoder_sees_it() {
    // 6000 by 4000. A decoder that ran would name the packages or succeed.
    let error = installed(include_bytes!("../photos/large.heic"), 32);
    let error = error.map(|_| ()).unwrap_err();
    assert!(error.contains("6000 by 4000"), "{error}");
}

#[test]
fn seeded_photo_without_a_decoder_names_the_packages_and_a_damaged_one_fails() {
    // The size is still declared, and no loader can read the rest.
    for bytes in [HEIC, AVIF] {
        let mut damaged = bytes.to_vec();
        let data = damaged.windows(4).position(|w| w == b"mdat").unwrap();
        damaged.truncate(data + 8);
        let error = installed(&damaged, EDGE).map(|_| ()).unwrap_err();
        assert!(error.contains("libheif-plugin-libde265"), "{error}");
    }
}

/// Answers each request with the bytes of its photo, on the calling thread.
struct Web;
impl crate::Http for Web {
    fn image(&self, url: String, answer: Box<dyn FnOnce(Option<Vec<u8>>) + Send>) -> bool {
        answer(url.ends_with("heic").then(|| HEIC.to_vec()));
        true
    }
}

const SOURCE: &str = r#"type Row = { id: number }
source rows() -> Row[]:
  url "https://photos.example/rows"
component App:
  state shown = "waiting"
  action loaded:
    shown = "loaded"
  action failed(message: string):
    shown = "failed"
  view:
    column:
      image "https://photos.example/a.heic?key=secret.heic" load=loaded error=failed testId="photo"
      text shown testId="shown"
"#;

/// Resolve the page's one photo with `decode`. Answers what the page then says, the
/// photo's box and whether the host marks the place as broken.
fn show(decode: Decode) -> (String, (u32, u32), bool) {
    let plan = contract::compile(SOURCE).unwrap();
    let app = api::describe(std::path::Path::new("."), &plan, false).unwrap();
    let mut host: crate::Host =
        crate::Host::boot_product(plan, "/", (), (), (360, 240), api::desktop_links()).unwrap();
    host.frame().unwrap();
    let (events, arrived) = mpsc::channel();
    let mut cache = Cache::with_codec(app.images, events, Codec::decoding(decode));
    let rows = host.engine.image_and_vector_rows().unwrap().0;
    assert_eq!(rows.len(), 1);
    let (_, sizes) = cache.resolve(&Web, host.snapshot(), &rows, 16.);
    assert!(sizes.is_empty(), "a photo is decoded on another thread");
    let Ok(Action::Image(url, serial, image)) = arrived.recv() else {
        panic!("expected a picture")
    };
    cache.finish(url, serial, image);
    let (photos, sizes) = cache.resolve(&Web, host.snapshot(), &rows, 16.);
    let size = sizes
        .first()
        .map_or((0, 0), |s| (s.width as u32, s.height as u32));
    let outcomes = cache.outcomes(host.snapshot(), &rows, &HashMap::new());
    raster::deliver(&mut host.engine, outcomes).unwrap();
    host.settle().unwrap();
    host.frame().unwrap();
    (
        host.text("shown").unwrap(),
        size,
        photos[&rows[0].node].failed,
    )
}

#[test]
fn seeded_photo_reports_the_size_of_its_file_and_its_failure_leaves_the_place_empty() {
    // A panic on the decoding thread would leave the test waiting, so refuse instead.
    let reduced: Decode = |_, edge| {
        if edge != 1024 {
            return Err(format!("asked for {edge} pixels"));
        }
        let raster = api::Raster {
            width: 1024,
            height: 768,
            rgba: vec![255; 1024 * 768 * 4],
        };
        Ok((raster, (4032, 3024)))
    };
    assert_eq!(show(reduced), ("loaded".into(), (4032, 3024), false));
    let missing: Decode = |_, _| Err("no decoder".into());
    assert_eq!(show(missing), ("failed".into(), (0, 0), false));
}

#[test]
fn seeded_window_decodes_one_photo_at_a_time() {
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    static ACTIVE: AtomicU32 = AtomicU32::new(0);
    let codec = Codec::decoding(|_, _| {
        assert_eq!(ACTIVE.fetch_add(1, SeqCst), 0);
        // Long enough for another thread to arrive.
        thread::sleep(Duration::from_millis(20));
        ACTIVE.fetch_sub(1, SeqCst);
        Err("decoded".into())
    });
    let (events, arrived) = mpsc::channel();
    for serial in 0..4 {
        let load = Load {
            source: serial.to_string(),
            serial,
            codec: codec.clone(),
            events: events.clone(),
        };
        load.fetched(Some(HEIC.to_vec()));
    }
    for _ in 0..4 {
        let action = arrived.recv_timeout(Duration::from_secs(30));
        assert!(matches!(action, Ok(Action::Image(_, _, Loaded::Undecoded))));
    }
}
