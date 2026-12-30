use exact_app::{http, join_all, spawn, Error, Rows, Table};
use exact_types::Order;

#[derive(Default)]
struct DesktopFixture;

exact_app::export!(
    DesktopFixture: greeting,
    slow,
    fast,
    burst,
    spawnBg,
    writeThenPanic,
    sumOrders,
    denied;
    best
);

impl DesktopFixture {
    async fn greeting(&self) -> Result<String, Error> {
        Ok("hello from app.rs".into())
    }

    async fn fast(&self) -> Result<String, Error> {
        Ok("fast-ok".into())
    }

    async fn burst(&self, base_url: String, count: f64) -> Result<f64, Error> {
        let n = count as usize;
        let replies =
            join_all((0..n).map(|i| http::get(format!("{base_url}/burst/{i}")).send())).await;
        let mut ok = 0usize;
        for reply in replies {
            if reply?.status == 200 {
                ok += 1;
            }
        }
        Ok(ok as f64)
    }

    async fn spawn_bg(&self, url: String) -> Result<String, Error> {
        spawn(async move {
            let _ = http::get(url).send().await;
        });
        Ok("spawned".into())
    }

    async fn slow(&self, url: String) -> Result<String, Error> {
        let reply = http::get(url).send().await?;
        let text =
            String::from_utf8(reply.body).map_err(|e| Error::code("E_UTF8", e.to_string()))?;
        Ok(format!("{}:{text}", reply.status))
    }

    async fn write_then_panic(&self, url: String, body: String) -> Result<String, Error> {
        let _ = http::post(url)
            .header("Content-Type", "text/plain")
            .body(body.as_bytes())
            .send()
            .await?;
        panic!("seeded failure after write");
    }

    async fn sum_orders(&self, table: Table<Order>) -> Result<f64, Error> {
        Ok(table.rows(|rows| {
            let mut sum = 0.0;
            for row in rows {
                if row.active() {
                    sum += row.price() * row.qty();
                }
            }
            sum
        }))
    }

    async fn denied(&self, url: String) -> Result<f64, Error> {
        let reply = http::get(url).send().await?;
        Ok(f64::from(reply.status))
    }
}

fn best(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    let mut sum = 0.0;
    for row in orders {
        if row.active() && row.price() >= min_price {
            sum += row.price() * row.qty();
        }
    }
    sum
}
