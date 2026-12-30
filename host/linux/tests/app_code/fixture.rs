use exact_app::{http, Answering, App, Error, Rows, Table, Value};
use exact_types::Order;
use std::rc::Rc;

struct DesktopFixture;

exact_app::export!(
    DesktopFixture: greeting,
    slow,
    fast,
    writeThenPanic,
    sumOrders,
    denied;
    best
);

impl App for DesktopFixture {
    fn open(_after_failure: bool) -> Self {
        Self
    }

    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..], &tables[..]) {
                ("greeting", [], []) => Ok(Value::Text("hello from app.rs".into())),
                ("fast", [], []) => Ok(Value::Text("fast-ok".into())),
                ("slow", [Value::Text(url)], []) => {
                    let reply = http::get(url).send().await?;
                    let text = String::from_utf8(reply.body)
                        .map_err(|e| Error::code("E_UTF8", e.to_string()))?;
                    Ok(Value::Text(format!("{}:{text}", reply.status)))
                }
                ("writeThenPanic", [Value::Text(url), Value::Text(body)], []) => {
                    let _ = http::post(url, body.as_bytes())
                        .header("Content-Type", "text/plain")
                        .send()
                        .await?;
                    panic!("seeded failure after write");
                }
                ("sumOrders", [], [table]) => {
                    let total = table.rows::<Order, _>(|rows| {
                        let mut sum = 0.0;
                        for row in rows.iter() {
                            if row.active() {
                                sum += row.price() * row.qty();
                            }
                        }
                        sum
                    })?;
                    Ok(Value::Number(total))
                }
                ("denied", [Value::Text(url)], []) => {
                    let reply = http::get(url).send().await?;
                    Ok(Value::Number(f64::from(reply.status)))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

fn best(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    let mut sum = 0.0;
    for row in orders.iter() {
        if row.active() && row.price() >= min_price {
            sum += row.price() * row.qty();
        }
    }
    sum
}
