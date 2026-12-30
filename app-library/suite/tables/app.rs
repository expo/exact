use exact_app::{Error, Table, TableBuilder};
use exact_types::Item;

#[derive(Default)]
struct TablesApp;

exact_app::export!(TablesApp: makeItems, echoItems, sumItems);

impl TablesApp {
    async fn make_items(&self, count: f64, tag: String) -> Result<Table<Item>, Error> {
        let n = count as usize;
        let mut builder = TableBuilder::<Item>::with_capacity(n);
        for i in 0..n {
            builder.push(Item {
                id: i as f64,
                active: i % 2 == 0,
                label: format!("{tag}-{i}"),
            })?;
        }
        // Exercise sole-owner in-place edit before returning.
        let mut ed = builder.finish().edit();
        if n > 0 {
            ed.set(
                0,
                &Item {
                    id: 0.0,
                    active: true,
                    label: format!("{tag}-0"),
                },
            )?;
        }
        Ok(ed.finish())
    }

    async fn echo_items(&self, items: Table<Item>) -> Result<Table<Item>, Error> {
        Ok(items)
    }

    async fn sum_items(&self, items: Table<Item>) -> Result<String, Error> {
        if items.is_empty() {
            return Ok("empty".into());
        }
        let sum: f64 = items.iter().map(|r| r.id()).sum();
        let first = items.get(0).unwrap().label();
        let last = items.get(items.len() - 1).unwrap().label();
        Ok(format!("{}:{}:{first}:{last}", items.len(), sum as i64))
    }
}
