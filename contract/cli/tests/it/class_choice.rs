//! LLP 1017 P6: `class=` chooses among several styles and `none`.
use crate::exact_runner::Kernel;
use crate::exact_runner::{DataError, DataSource, Event, Runner};
use exact_kernel_style::{Dimension, StyleProps};
use exact_plan::Value;

#[derive(Default)]
struct NoData;

impl DataSource for NoData {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }
}

fn boot(src: &str) -> Runner<NoData> {
    let plan = contract::bake(contract::compile(src).unwrap(), NoData).unwrap();
    Runner::boot(
        plan,
        NoData,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap()
}

fn style_of(r: &Runner<NoData>, id: &str) -> StyleProps {
    let k = r.kernel();
    k.node_by_key(k.find_by_test_id(id)[0])
        .unwrap()
        .style
        .clone()
}

#[test]
fn a_class_chooses_among_several_styles_and_none_by_state() {
    let src = "style Small\n  padding-top=4\n  opacity=0.25\nstyle Medium\n  padding-top=8\n  opacity=0.5\nstyle Large\n  padding-top=16\n\ncomponent App\n  state n = 0\n  action next\n    n = n + 1\n  view\n    column\n      button \"Next\" press=next testId=\"next\"\n      text \"a\" class=(n == 0 ? Small : n == 1 ? Medium : n == 2 ? Large : none) testId=\"a\"\n      text \"b\" class=(\"md\" == \"sm\" ? Small : \"md\" == \"md\" ? Medium : Large) testId=\"b\"\n";
    let mut r = boot(src);
    let next = {
        let k = r.kernel();
        k.node_by_key(k.find_by_test_id("next")[0]).unwrap().id
    };
    let mut seen = Vec::new();
    for _ in 0..4 {
        let a = style_of(&r, "a");
        seen.push((a.padding_top.clone(), a.opacity));
        r.dispatch(next, Event::Press).unwrap();
    }
    // `Large` sets no opacity and `none` sets nothing: the kernel's defaults.
    assert_eq!(
        seen,
        [
            (Dimension::Points(4.0), 0.25),
            (Dimension::Points(8.0), 0.5),
            (Dimension::Points(16.0), 1.0),
            (Dimension::Points(0.0), 1.0),
        ]
    );
    assert_eq!(style_of(&r, "b").padding_top, Dimension::Points(8.0));
    // A style an arm names is checked where a literal condition never takes it.
    let dead = src.replace("? Small : \"md\"", "? Smal : \"md\"");
    assert_eq!(
        contract::compile(&dead).unwrap_err().id,
        "lower-unknown-class"
    );
}
