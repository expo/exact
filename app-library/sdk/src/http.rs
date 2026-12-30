use crate::{json, runtime, timeout::Timeout};
use std::fmt;

/// Why an HTTP request failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl Error {
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    pub(crate) timeout: Timeout,
    is_json: bool,
    json_error: Option<json::Error>,
}

pub fn request(method: impl Into<String>, url: impl Into<String>) -> Request {
    Request {
        method: method.into(),
        url: url.into(),
        headers: Vec::new(),
        body: None,
        timeout: Timeout::Idle,
        is_json: false,
        json_error: None,
    }
}

pub fn get(url: impl Into<String>) -> Request {
    request("GET", url)
}

pub fn post(url: impl Into<String>) -> Request {
    request("POST", url)
}

pub fn put(url: impl Into<String>) -> Request {
    request("PUT", url)
}

pub fn patch(url: impl Into<String>) -> Request {
    request("PATCH", url)
}

pub fn delete(url: impl Into<String>) -> Request {
    request("DELETE", url)
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    /// Finds the first header whose name matches without regard to ASCII case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Decodes the reply body as JSON into `T`.
    pub fn json<T: json::Decode>(&self) -> Result<T, crate::Error> {
        json::decode(&self.body).map_err(crate::Error::from)
    }
}

impl Request {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn bearer(self, token: impl AsRef<str>) -> Self {
        self.header("Authorization", format!("Bearer {}", token.as_ref()))
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = Some(body.into());
        self.is_json = false;
        self.json_error = None;
        self
    }

    pub fn json<T: json::Encode + ?Sized>(mut self, value: &T) -> Self {
        match json::encode(value) {
            Ok(bytes) => {
                self.body = Some(bytes);
                self.is_json = true;
                self.json_error = None;
            }
            Err(err) => {
                self.body = None;
                self.is_json = false;
                self.json_error = Some(err);
            }
        }
        self
    }

    pub async fn send(mut self) -> Result<Reply, Error> {
        if let Some(err) = self.json_error {
            return Err(Error {
                code: "E_JSON",
                message: err.to_string(),
            });
        }
        if self.is_json
            && !self
                .headers
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case("content-type"))
        {
            self.headers
                .push(("Content-Type".into(), "application/json".into()));
        }
        let reply = runtime::current(|runtime| {
            runtime.send(self.method, self.url, self.headers, self.body, self.timeout)
        });
        reply.await.map_err(|reason| Error {
            code: "E_NETWORK",
            message: reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{post, Reply};

    #[test]
    fn header_lookup_ignores_case_and_keeps_first() {
        let reply = Reply {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "text/plain".into()),
                ("ETag".into(), "\"first\"".into()),
                ("etag".into(), "\"second\"".into()),
            ],
            body: b"\"ok\"".to_vec(),
        };
        assert_eq!(reply.header("content-type"), Some("text/plain"));
        assert_eq!(reply.header("ETAG"), Some("\"first\""));
        assert_eq!(reply.header("Location"), None);
        assert_eq!(reply.json::<String>().unwrap(), "ok");
    }

    #[test]
    fn bearer_and_json_builders_set_headers_and_body() {
        let req = post("https://notes.example/notes")
            .bearer("tok")
            .json(&"hello");
        assert_eq!(
            req.headers,
            vec![("Authorization".into(), "Bearer tok".into())]
        );
        assert_eq!(req.body.as_deref(), Some(&b"\"hello\""[..]));
        assert!(req.is_json && req.json_error.is_none());

        let bad = post("https://notes.example/notes").json(&f64::NAN);
        assert!(bad.json_error.is_some());
    }
}
