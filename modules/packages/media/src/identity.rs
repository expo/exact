//! Names shared by the package schema and the compiler.
pub const PACKAGE_ID: &str = "@exact/media";
pub const START: &str = "startAudioRecording";
pub const STOP: &str = "stopAudioRecording";
pub const AUDIO: &str = "audio";
pub const LEVEL: &str = "audioLevel";
pub const PLAYBACK: &str = "playback";
pub const PLAYBACK_LEVEL: &str = "playbackLevel";
pub const CAMERA: &str = "camera";
pub const PHOTO: &str = "takePhoto";
pub const VIEW: &str = "Viewfinder";
/// Framing controls that the native camera providers do not implement.
pub const WEB_VIEW_PROPS: &[&str] = &["object-fit", "zoom"];
pub const VIDEO: &str = "video";
pub const START_VIDEO: &str = "startVideoRecording";
pub const STOP_VIDEO: &str = "stopVideoRecording";
pub const MUTE_VIDEO: &str = "setVideoRecordingMuted";
pub const VIDEO_CALLS: &[&str] = &[START_VIDEO, STOP_VIDEO, MUTE_VIDEO];
/// The options of `startVideoRecording`, which only Android takes. A plan records whether a call
/// passes them.
pub const VIDEO_OPTIONS: &[&str] = &["facingMode", "frameRate", "height", "maxDuration", "width"];
