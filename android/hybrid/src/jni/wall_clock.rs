//! Opt-in JNI entry points seeding and refreshing `exactTime()` wall-clock facts on Android
//! (`LLP 1027.000.000`, `P9`).
//!
//! Only compiled when `--cfg exact_wall_clock` is enabled (`--has-wall-clock == 1`).

use super::{read_jstring, JBoolean, JClass, JDouble, JLong, JNIEnv, JString};
use crate::{Session, WallClockSample};

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn Java_exact_android_WallClockNative_seedLaunch(
    env: JNIEnv,
    _class: JClass,
    epoch_ms: JDouble,
    utc_offset_minutes: JDouble,
    time_zone: JString,
    locale: JString,
    format_locale: JString,
) {
    let sample = WallClockSample {
        epoch_ms,
        utc_offset_minutes,
        time_zone: read_jstring(env, time_zone),
        locale: read_jstring(env, locale),
        format_locale: read_jstring(env, format_locale),
    };
    crate::wall_clock::seed_launch_wall_clock(sample);
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn Java_exact_android_WallClockNative_refresh(
    env: JNIEnv,
    _class: JClass,
    handle: JLong,
    now_ms: JLong,
    epoch_ms: JDouble,
    utc_offset_minutes: JDouble,
    time_zone: JString,
    locale: JString,
    format_locale: JString,
) -> JBoolean {
    if handle == 0 {
        return 0;
    }
    let session = &mut *(handle as *mut Session);
    let sample = WallClockSample {
        epoch_ms,
        utc_offset_minutes,
        time_zone: read_jstring(env, time_zone),
        locale: read_jstring(env, locale),
        format_locale: read_jstring(env, format_locale),
    };
    u8::from(session.refresh_wall_clock(sample, now_ms.max(0) as u64))
}
