use super::*;
use exact_core_engine::StreamInput;

/// Give the app its declared streams before it opens a window. Each window gives the same rows.
#[no_mangle]
pub unsafe extern "C" fn Java_exact_android_StreamNative_declare(
    env: JNIEnv,
    _class: JClass,
    app: JLong,
    rows: JByteArray,
) {
    let rows = read_byte_array(env, rows).unwrap_or_default();
    if let Some(app) = (app as *const crate::window::AndroidApp).as_ref() {
        let rows = String::from_utf8_lossy(&rows).into_owned();
        app.event_streams.get_or_init(|| rows);
    }
}

session_jni!(Java_exact_android_StreamNative_take(
    env, session: &mut Session, now_ms: JLong,
) -> JByteArray, fallback(ptr::null_mut()) {
    let commands = session.take_streams(now_ms.max(0) as u64);
    if commands.is_empty() {
        return ptr::null_mut();
    }
    new_byte_array(env, &commands)
});

// Kinds 0 to 4 are `StreamInput` in order. `data` is a content type, a read or a reason.
session_jni!(Java_exact_android_StreamNative_input(
    env, session: &mut Session, id: JLong, kind: JInt, status: JInt, data: JByteArray, now_ms: JLong,
) -> (), fallback(()) {
    let bytes = read_byte_array(env, data).unwrap_or_default();
    let text = String::from_utf8_lossy(if kind == 1 { &[] } else { &bytes });
    let input = match kind {
        0 => StreamInput::Open(status as u16, &text),
        1 => StreamInput::Bytes(&bytes),
        2 => StreamInput::Closed,
        3 => StreamInput::Idle,
        _ => StreamInput::Failed(&text),
    };
    session.stream_input(id as u64, input, now_ms.max(0) as u64);
});
