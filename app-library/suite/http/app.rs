use exact_app::{http, Error};

#[derive(Default)]
struct HttpApp;

exact_app::export!(HttpApp: loadProfile, saveItem);

impl HttpApp {
    async fn load_profile(&self) -> Result<String, Error> {
        let reply = http::get("https://api.example.test/profile").send().await?;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }

    async fn save_item(&self, kind: String) -> Result<String, Error> {
        if kind == "denied" {
            let reply = http::get("https://denied.example.test/nope").send().await?;
            return Ok(String::from_utf8_lossy(&reply.body).into_owned());
        }
        let reply = http::post("https://api.example.test/items")
            .header("X-Client", "suite")
            .json(&"tea")
            .send()
            .await?;
        let tag = reply.header("x-tag").unwrap_or("").to_owned();
        let body = String::from_utf8_lossy(&reply.body).into_owned();
        Ok(format!("{}:{tag}:{body}", reply.status))
    }
}
