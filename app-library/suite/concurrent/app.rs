use exact_app::{http, Error};

#[derive(Default)]
struct ConcurrentApp;

exact_app::export!(ConcurrentApp: fastCall, slowCall);

impl ConcurrentApp {
    async fn fast_call(&self, n: f64) -> Result<String, Error> {
        Ok(format!("fast:{}", n as i64))
    }

    async fn slow_call(&self, kind: String) -> Result<String, Error> {
        if kind == "bad" {
            return Err(Error::code("E_REFUSED", "bad call"));
        }
        let reply = http::get("https://api.example.test/slow").send().await?;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }
}
