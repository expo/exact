#[derive(Default)]
struct Score;
exact_app::export!(Score: points);
impl Score {
    async fn points(&self, args: exact_types::PointsOptions) -> Result<f64, exact_app::Error> {
        Ok(args.n * 2.)
    }
}
