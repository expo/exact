use crate::{runtime, timeout::Timeout, Error};

pub struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    pub(crate) timeout: Timeout,
}

pub fn request(method: impl Into<String>, url: impl Into<String>) -> Request {
    Request {
        method: method.into(),
        url: url.into(),
        headers: Vec::new(),
        body: None,
        timeout: Timeout::Idle,
    }
}

pub fn get(url: impl Into<String>) -> Request {
    request("GET", url)
}

pub fn post(url: impl Into<String>, body: impl Into<Vec<u8>>) -> Request {
    request("POST", url).body(body)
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
}

impl Request {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = Some(body.into());
        self
    }

    pub async fn send(self) -> Result<Reply, Error> {
        let reply = runtime::current(|runtime| {
            runtime.send(self.method, self.url, self.headers, self.body, self.timeout)
        });
        reply
            .await
            .map_err(|reason| Error::code("E_NETWORK", reason))
    }
}

#[cfg(test)]
mod tests {
    use super::Reply;

    #[test]
    fn header_lookup_ignores_case_and_keeps_first() {
        let reply = Reply {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "text/plain".into()),
                ("ETag".into(), "\"first\"".into()),
                ("etag".into(), "\"second\"".into()),
            ],
            body: Vec::new(),
        };
        assert_eq!(reply.header("content-type"), Some("text/plain"));
        assert_eq!(reply.header("ETAG"), Some("\"first\""));
        assert_eq!(reply.header("Location"), None);
    }
}
