use super::verify;

#[test]
fn wake_needs_both_sides_of_the_reader_only_when_selected() {
    for held in [false, true] {
        let prop = if held { " wakelock=\"screen\"" } else { "" };
        let plan =
            contract::compile(&format!("component App:\n  view:\n    column{prop}\n")).unwrap();
        for class in [false, true] {
            let classes = class
                .then(|| "exact.android.power.WakeNative".to_owned())
                .into_iter()
                .collect();
            for kind in ["T", "U"] {
                let symbol =
                    format!("00000100 {kind} Java_exact_android_power_WakeNative_takeDelta");
                assert_eq!(
                    verify(&plan, false, &classes, &symbol).is_ok(),
                    held == class && held == (kind == "T")
                );
            }
        }
    }
}

#[test]
fn only_date_apps_ship_the_native_picker() {
    for (control, required) in [
        ("text \"Hello\"", false),
        ("input type=\"text\" aria-label=\"Name\"", false),
        ("input type=\"date\" aria-label=\"Date\"", true),
        ("input type=\"time\" aria-label=\"Time\"", false),
    ] {
        let plan = contract::compile(&format!("component App:\n  view:\n    {control}\n")).unwrap();
        let stub = ["exact.android.ExactPickerHostStubKt".to_owned()].into();
        assert!(verify(&plan, false, &stub, "").is_err());
        for present in [false, true] {
            let classes = present
                .then(|| "exact.android.ExactPickerHost".to_owned())
                .into_iter()
                .collect();
            assert_eq!(
                verify(&plan, false, &classes, "").is_ok(),
                required == present,
                "{control}, present={present}"
            );
        }
    }
}
