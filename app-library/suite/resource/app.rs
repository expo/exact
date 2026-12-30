use exact_app::Error;

#[derive(Default)]
struct ResourceApp;

exact_app::export!(ResourceApp: greet);

impl ResourceApp {
    async fn greet(&self, key: String) -> Result<String, Error> {
        if key == "bad" {
            return Err(Error::code("E_REFUSED", "bad key"));
        }
        Ok(format!("hello:{key}"))
    }
}
