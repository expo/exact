use super::*;

#[test]
fn seeded_collection_pickers_validate_ranges_and_consume_each_selection_once() {
    let saved = saved_by_controls(
        r#"  action remember(v: string):
    write notes.add(Note(title=v, updatedAt=1))"#,
        r#"input type="date" value="2028-02-01" min="2028-02-01" change=remember aria-label="Date"
        input type="time" value="22:00" min="21:00" max="02:00" change=remember aria-label="Time"
        input type="date" min="2028-02-01" change=remember aria-label="Later""#,
        |list, input| {
            for (name, value) in [
                ("Date", "2028-02-29"),
                ("Time", "01:30"),
                ("Later", "2028-01-31"),
            ] {
                let control = list.controls.iter().find(|c| c.name == name).unwrap();
                let picker = control.picker.as_ref().unwrap();
                for _ in 0..2 {
                    input
                        .send(Action::Pick(control.target, picker.clone(), value.into()))
                        .unwrap();
                }
            }
        },
    );
    assert_eq!(saved, ["01:30", "2028-02-29"]);
}

#[test]
fn seeded_collection_pickers_write_only_the_choices_on_a_step() {
    let choices = [
        ("Off the quarter", "09:15"),
        ("On the quarter", "09:20"),
        ("Tuesday", "2026-12-08"),
        ("Monday", "2026-12-14"),
        ("Named color", "red"),
        ("Color", "#cc3366"),
    ];
    let time = r#"type="time" value="09:05" min="09:05" step="900""#;
    let date = r#"type="date" value="2026-12-07" min="2026-12-07" step="7""#;
    let color = r##"type="color" value="#336699""##;
    let inputs = choices.iter().zip([time, time, date, date, color, color]);
    let inputs: Vec<_> = inputs
        .map(|((name, _), kind)| format!(r#"input {kind} change=remember aria-label="{name}""#))
        .collect();
    let saved = saved_by_controls(
        r#"  action remember(v: string):
    write notes.add(Note(title=v, updatedAt=1))"#,
        &inputs.join("\n        "),
        |list, input| {
            for (name, value) in choices {
                let control = list.controls.iter().find(|c| c.name == name).unwrap();
                let picker = control.picker.clone().unwrap();
                input
                    .send(Action::Pick(control.target, picker, value.into()))
                    .unwrap();
            }
        },
    );
    assert_eq!(saved, ["#cc3366", "09:20", "2026-12-14"]);
}
