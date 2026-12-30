#![allow(warnings)]
fn main() {
    exact_engine_carrier::serve_drawing({ use exact_engine_carrier::source::*; const Caltrain: () = (); (&Of::<app_data::Caltrain>::new()).make({ use app_data::*; Caltrain }) });
}
