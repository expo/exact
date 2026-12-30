use exact_app::{Error, State, Table, TableBuilder};
use exact_types::Item;

#[derive(Default)]
struct KeepTableApp {
    held: State<Option<Table<Item>>>,
}

exact_app::export!(KeepTableApp: makeItems, rememberItems, readKept);

impl KeepTableApp {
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
        Ok(builder.finish())
    }

    async fn remember_items(&self, items: Table<Item>) -> Result<String, Error> {
        let len = items.len();
        self.held.set(Some(items));
        Ok(format!("kept:{len}"))
    }

    async fn read_kept(&self, _tick: f64) -> Result<String, Error> {
        self.held.with(|slot| match slot {
            None => Ok("empty".into()),
            Some(table) if table.is_empty() => Ok("empty".into()),
            Some(table) => {
                let sum: f64 = table.iter().map(|r| r.id()).sum();
                let first = table.get(0).unwrap().label();
                let last = table.get(table.len() - 1).unwrap().label();
                Ok(format!("{}:{}:{first}:{last}", table.len(), sum as i64))
            }
        })
    }
}
