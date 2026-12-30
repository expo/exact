use super::*;

#[test]
fn shared_hosts_refuse_sequences_transport_and_midi() {
    let app = TempDir::new().unwrap();
    write_hello_app(
        app.path(),
        serde_json::json!({"app":{"id":"org.example.click","name":"Click"}}),
    );
    for (name, source) in [
        ("sendMIDI", "component App:\n  action hit:\n    sendMIDI(\"\", [144, 60, 100])\n  view:\n    button \"Hit\" press=hit\n"),
        ("exactTransport", "type Status = { state: string }\ncomponent App:\n  resource status = exactTransport() as shape Status\n  view:\n    text status.state\n"),
        ("exactMIDI", "type Status = { state: string }\ncomponent App:\n  resource status = exactMIDI() as shape Status\n  view:\n    text status.state\n"),
        ("requestMIDIAccess", "component App:\n  action connect:\n    requestMIDIAccess()\n  view:\n    button \"Connect\" press=connect\n"),
        ("sequence", "component App:\n  sequence click when true:\n    play([], bpm=120)\n  view:\n    text \"Ready\"\n"),
    ] {
        fs::write(app.path().join("app.contract"), source).unwrap();
        for sdk in [SdkTarget::Simulator, SdkTarget::Device] {
            let plan =
                classify_template(app.path(), sdk, &HostPackManifest::default_for(sdk));
            assert!(!plan.stampable && !plan.module_link, "{sdk:?}: {source}");
            let expected = match sdk {
                SdkTarget::Simulator => "music_unlinked",
                SdkTarget::Device => "core_engine_unsupported",
            };
            let reason = plan.native_reasons.iter().find(|r| r.kind == expected)
                .unwrap_or_else(|| panic!("{sdk:?} {name}: {:?}", plan.native_reasons));
            if sdk == SdkTarget::Simulator {
                assert!(reason.detail.contains(name), "{}", reason.detail);
            }
        }
    }
}
