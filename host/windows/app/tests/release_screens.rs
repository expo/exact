//! Exercise the installed provider without reading a display.
#![cfg(all(windows, feature = "modules"))]
#![allow(dead_code)]

mod api {
    pub use windows_sys;
    pub struct Context;
    impl Context {
        pub fn data_dir(&self) -> Result<&std::path::Path, String> {
            unreachable!()
        }
    }
    pub struct CaptureScreensArgs;
    pub struct ReleaseScreensArgs;
    pub struct Snapshot {
        pub left: f64,
        pub top: f64,
        pub width: f64,
        pub height: f64,
        pub pointer_x: f64,
        pub pointer_y: f64,
        pub displays: Vec<Still>,
    }
    pub struct Still {
        pub image: String,
        pub left: f64,
        pub top: f64,
        pub width: f64,
        pub height: f64,
        pub scale: f64,
        pub primary: bool,
    }
    pub trait Operations {
        fn capture_screens(
            &mut self,
            _: &Context,
            _: CaptureScreensArgs,
        ) -> Result<Snapshot, String>;
        fn release_screens(&mut self, _: &Context, _: ReleaseScreensArgs) -> Result<bool, String>;
    }
}

mod provider {
    include!("../../../../modules/schema/src/local/install/screen-capture/lib.rs");

    pub fn with_stills(folder: &Path) -> Provider {
        let mut provider = Provider::default();
        for name in ["left.png", "right.png"] {
            provider
                .files
                .push(save_still(&folder.join(name), b"still").unwrap());
        }
        provider
    }
}

#[test]
fn seeded_release_closes_both_stills_once() {
    use api::*;
    let folder = tempfile::tempdir().unwrap();
    let mut provider = provider::with_stills(folder.path());
    let files = || folder.path().read_dir().unwrap().count();
    assert_eq!(files(), 2);
    let mut release = || {
        provider
            .release_screens(&Context, ReleaseScreensArgs)
            .unwrap()
    };
    let first = release();
    assert_eq!(files(), 0);
    assert!(first);
    assert!(!release());
}
