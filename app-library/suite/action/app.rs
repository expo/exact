use exact_app::Error;

#[derive(Default)]
struct ActionApp;

exact_app::export!(ActionApp: saveItem);

impl ActionApp {
    async fn save_item(&self, item: String) -> Result<String, Error> {
        if item == "bad" {
            return Err(Error::code("E_REFUSED", "bad item"));
        }
        Ok(format!("saved:{item}"))
    }
}
