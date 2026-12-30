use exact_app::{http, join_all, spawn, Error, State};
use std::rc::Rc;

#[derive(Default)]
struct ConcurrentApp {
    bg: Rc<State<String>>,
}

exact_app::export!(ConcurrentApp: fastCall, slowCall, fanOut, startBg, bgState);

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

    async fn fan_out(&self, count: f64) -> Result<String, Error> {
        let total = count as usize;
        let replies = join_all((0..total).map(|i| {
            let group = if i < 17 {
                0
            } else if i < 34 {
                1
            } else {
                2
            };
            let url = format!("https://api.example.test/fan/{group}/{i}");
            async move {
                let reply = http::get(url).send().await?;
                Ok::<String, Error>(String::from_utf8_lossy(&reply.body).into_owned())
            }
        }))
        .await;
        let mut bodies = Vec::with_capacity(total);
        for reply in replies {
            bodies.push(reply?);
        }
        if bodies.len() < 35 {
            return Ok(format!("{}", bodies.len()));
        }
        let (a, b, c) = (&bodies[0], &bodies[17], &bodies[34]);
        let ok = bodies[..17].iter().all(|s| s == a)
            && bodies[17..34].iter().all(|s| s == b)
            && bodies[34..].iter().all(|s| s == c);
        if !ok {
            return Ok("mismatch".into());
        }
        Ok(format!("{total}:{a}:{b}:{c}"))
    }

    async fn start_bg(&self) -> Result<String, Error> {
        let bg = Rc::clone(&self.bg);
        spawn(async move {
            if let Ok(reply) = http::post("https://api.example.test/bg")
                .json(&"audit")
                .send()
                .await
            {
                bg.set(String::from_utf8_lossy(&reply.body).into_owned());
            }
        });
        Ok("started".into())
    }

    async fn bg_state(&self, _n: f64) -> Result<String, Error> {
        let value = self.bg.get();
        Ok(if value.is_empty() {
            "idle".into()
        } else {
            value
        })
    }
}
