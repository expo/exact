use super::*;
use serde_json::json;

#[test]
fn ahap_overlapping_events_and_automation() {
    let pattern = json!({"Version": 1.0, "Metadata": {}, "Pattern": [
        {"Event": {"EventType":"HapticTransient", "Time": 0.3}},
        {"Event": {"EventType":"HapticContinuous", "Time": 0, "EventDuration": 30,
            "EventParameters":[{"ParameterID":"HapticSharpness","ParameterValue":0.6}]}},
        {"Parameter":{"Time":0.1, "ParameterID":"HapticSharpnessControl", "ParameterValue":-0.2}},
        {"ParameterCurve":{"Time":0.2, "ParameterID":"HapticIntensityControl",
            "ParameterCurveControlPoints":[{"Time":0,"ParameterValue":1},{"Time":1,"ParameterValue":0}]}}
    ]});
    let check = |p: &serde_json::Value| validate(p.to_string().as_bytes()).unwrap();
    assert!(!check(&pattern).audio);
    let mut mixed = pattern;
    mixed["Pattern"][0] =
        json!({"Event":{"EventType":"AudioContinuous","Time":0,"EventDuration":0.2}});
    assert!(check(&mixed).audio);
    mixed["Pattern"][0] = json!({"Event":{"EventType":"AudioCustom","Time":0,
        "EventWaveformPath":"audio/chime.wav","EventWaveformUseVolumeEnvelope":false,
        "EventWaveformLoopEnabled":false,"EventParameters":[{"ParameterID":"AudioPan","ParameterValue":-1}]}});
    let result = check(&mixed);
    assert!(result.audio);
    assert_eq!(result.waveforms, ["audio/chime.wav"]);
}

#[test]
fn apple_ahap_trailing_commas_and_sustained_values() {
    let pattern = r#"{"Version":1, "Pattern":[
      {"Event":{"Time":0,"EventType":"AudioCustom","EventWaveformPath":"haptics/,].wav",
        "EventParameters":[{"ParameterID":"Sustained","ParameterValue":false,}],}},
    ]}"#;
    let result = validate(pattern.as_bytes()).unwrap();
    assert_eq!(result.waveforms, ["haptics/,].wav"]);
    for value in ["true", "0", "1"] {
        validate(pattern.replace("false", value).as_bytes()).unwrap();
    }
    for value in ["0.99999999", "1e-60", "-1e-60"] {
        let error = validate(pattern.replace("false", value).as_bytes()).unwrap_err();
        assert!(error.contains("Sustained"), "{error}");
    }
    assert!(validate(pattern.replace("Sustained", "AudioPan").as_bytes()).is_err());
    assert!(validate(pattern.replace("false,", "false,,").as_bytes()).is_err());
}

#[test]
fn ahap_optional_event_fields_reject_null() {
    for field in [
        "EventDuration",
        "EventWaveformPath",
        "EventWaveformLoopEnabled",
        "EventWaveformUseVolumeEnvelope",
    ] {
        let pattern = json!({"Version":1,"Pattern":[{"Event":{
            "Time":0,"EventType":"HapticTransient",field:null}}]});
        assert!(validate(pattern.to_string().as_bytes()).is_err(), "{field}");
    }
}

#[test]
fn ahap_checks_timing_at_input_and_playback_precision() {
    let curve = |time: f64, offset: f64| {
        json!({"ParameterCurve":{"Time":time,"ParameterID":"HapticIntensityControl",
            "ParameterCurveControlPoints":[{"Time":offset,"ParameterValue":1}]}})
    };
    for entry in [
        json!({"Event":{"Time":-1e-50,"EventType":"HapticTransient"}}),
        json!({"Event":{"Time":1e39,"EventType":"HapticTransient"}}),
        json!({"Event":{"Time":0,"EventType":"HapticContinuous","EventDuration":30.0000001}}),
        json!({"Event":{"Time":0,"EventType":"HapticContinuous","EventDuration":1e-50}}),
        json!({"Event":{"Time":0,"EventType":"AudioContinuous","EventDuration":1e-50}}),
        json!({"Event":{"Time":0,"EventType":"AudioCustom","EventDuration":1e-50,
            "EventWaveformPath":"loop.wav","EventWaveformLoopEnabled":true}}),
        json!({"Event":{"Time":0,"EventType":"AudioContinuous","EventDuration":1e39}}),
        json!({"Event":{"Time":2e38,"EventType":"AudioContinuous","EventDuration":2e38}}),
        json!({"Parameter":{"Time":1e39,"ParameterID":"HapticIntensityControl","ParameterValue":1}}),
        curve(1e39, 0.0),
        curve(0.0, 1e39),
        curve(2e38, 2e38),
    ] {
        let pattern = json!({"Version":1,"Pattern":[{"Event":{"Time":0,"EventType":"HapticTransient"}},entry]});
        assert!(
            validate(pattern.to_string().as_bytes()).is_err(),
            "accepted {entry}"
        );
    }
}

#[test]
fn seeded_ahap_invalid_patterns() {
    for (entry, field) in [
        (json!({"Event":{"Time":0,"EventType":"Tap"}}), "Tap"),
        (
            json!({"Event":{"Time":0,"EventType":"HapticTransient","EventParameter":[]}}),
            "EventParameter",
        ),
        (
            json!({"ParameterCurve":{"Time":0,"ParameterID":"AudioVolumeControl",
            "ParameterCurveControlPoints":[{"Time":0,"ParameterValue":0,"Bogus":1}]}}),
            "Bogus",
        ),
        (
            json!({"Event":{"Time":-1,"EventType":"HapticTransient"}}),
            "Time",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"HapticContinuous","EventDuration":31}}),
            "EventDuration",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"AudioContinuous"}}),
            "EventDuration",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"AudioCustom"}}),
            "EventWaveformPath",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"AudioCustom","EventWaveformPath":"loop.wav",
                "EventWaveformLoopEnabled":true}}),
            "EventDuration",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"HapticContinuous","EventDuration":1,
                "EventParameters":[{"ParameterID":"Sustained","ParameterValue":0.5}]}}),
            "Sustained",
        ),
        (
            json!({"Event":{"Time":0,"EventType":"HapticTransient","EventParameters":[
            {"ParameterID":"AudioVolume","ParameterValue":1}]}}),
            "AudioVolume",
        ),
        (
            json!({"Parameter":{"Time":0,"ParameterID":"HapticIntensity","ParameterValue":1}}),
            "HapticIntensity",
        ),
        (
            json!({"ParameterCurve":{"Time":0,"ParameterID":"AudioVolumeControl",
            "ParameterCurveControlPoints":[{"Time":1,"ParameterValue":0},{"Time":0,"ParameterValue":1}]}}),
            "Time",
        ),
    ] {
        let p = json!({"Version":1,"Pattern":[{"Event":{"Time":0,"EventType":"HapticTransient"}},entry]});
        let error = validate(p.to_string().as_bytes()).unwrap_err();
        assert!(error.contains(field), "{field} missing from {error}");
    }
    for bad in [
        "{",
        r#"{"Version":1,"Pattern":[]}"#,
        r#"{"Version":2,"Pattern":[{"Event":{"Time":0,"EventType":"HapticTransient"}}]}"#,
        r#"[1,[{"Event":{"Time":0,"EventType":"HapticTransient"}}]]"#,
        r#"{"Version":1,"Pattern":[{"Event":["HapticTransient",0,null,[],null,null,null]}]}"#,
        r#"{"Version":1,"Pattern":[{"Event":{"Time":0,"EventType":"AudioCustom","EventWaveformPath":"a","EventWaveformPath":"b"}}]}"#,
    ] {
        assert!(validate(bad.as_bytes()).is_err(), "accepted {bad}");
    }
}
