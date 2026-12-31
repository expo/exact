//! An app call's table answer reaches the scene, also in the engine of a release app
//! (`exact_core_product`) that links compiled app code (`exact_app_library`).
use exact_core_engine::{CoreEngine, HostInputs};
use exact_engine_api::{Calls, Engine, Metrics, Reply, SharedBytes, Verdict, Viewport};
use exact_scene::{text::StyledPlatform, Snapshot};
use exact_slab::{flat_list_layout, SlabWriter};

struct FixedMeasure;
impl StyledPlatform for FixedMeasure {
    fn measure(&self, _: &exact_scene::text::Measurement<'_>) -> Metrics {
        Metrics::new(40., 16., 12.)
    }
}

#[test]
fn a_table_answer_is_shown() {
    let source = "type Trip = { name: string, km: number }\n\
        component App:\n\
        \x20 resource trips = trips() as shape Trip[] else empty()\n\
        \x20 view:\n\
        \x20   text `${trips.length} trips`\n";
    let plan = contract::compile(source).unwrap();
    let mut engine = CoreEngine::new(
        &plan,
        1,
        HostInputs {
            viewport: Viewport {
                width: 390.,
                height: 844.,
                font: 16.,
            },
            platform: Box::new(FixedMeasure),
            column: exact_kernel_style::style::metrics::Column::Web,
        },
    )
    .unwrap();
    engine.open("/").unwrap();
    let calls = engine.take_calls();
    let row = plan.sources.iter().find(|s| plan.str(s.name) == "trips");
    let layout = flat_list_layout(&plan, row.unwrap().ty).unwrap();
    let mut table = SlabWriter::new(&layout, 2).unwrap();
    for (row, (name, km)) in [("Harbor", 4.), ("Forest", 18.)].into_iter().enumerate() {
        table.begin_row(row);
        assert!(table.write_str_bytes(row, layout.cols[0].offset, name.as_bytes()));
        assert!(table.write_f64(row, layout.cols[1].offset, km));
    }
    let (words, total) = table.finish_words();
    let mut bytes: Vec<u8> = words.into_iter().flat_map(u64::to_le_bytes).collect();
    bytes.truncate(total);

    let answer = Reply::CalledTable(SharedBytes::new(bytes));
    assert_eq!(
        engine.deliver(&calls[0].capability, answer),
        Verdict::Accepted
    );
    let mut scene = Snapshot::default();
    scene
        .apply(&engine.take_revision().unwrap().unwrap())
        .unwrap();
    let shown = format!("{:?}", scene.tables());
    assert!(shown.contains("2 trips"), "{shown}");
}
