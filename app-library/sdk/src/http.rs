use crate::{abi, runtime, Error, Value};

pub struct Request {
    method: &'static str,
    url: String,
    body: Option<Vec<u8>>,
}

pub fn get(url: impl Into<String>) -> Request {
    Request {
        method: "GET",
        url: url.into(),
        body: None,
    }
}

pub fn post(url: impl Into<String>, body: impl Into<Vec<u8>>) -> Request {
    Request {
        method: "POST",
        url: url.into(),
        body: Some(body.into()),
    }
}

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Request {
    pub async fn send(self) -> Result<Reply, Error> {
        let reply = runtime::current(|runtime| {
            let (number, reply) = runtime.request();
            let body = self.body.map(|body| Value::some(runtime.view(body)));
            let fields = [
                Value::Number(runtime.call() as f64),
                Value::Number(number as f64),
                self.method.into(),
                Value::Text(self.url),
                body.unwrap_or(Value::Option(None)),
            ];
            runtime.work(abi::work::SEND, fields);
            reply
        });
        reply
            .await
            .map_err(|reason| Error::code("E_NETWORK", reason))
    }
}
