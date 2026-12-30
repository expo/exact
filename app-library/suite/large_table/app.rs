use exact_app::{Error, Table, TableBuilder};
use exact_types::Chunk;

const ONE_MIB: usize = 1024 * 1024;

#[derive(Default)]
struct LargeTableApp;

exact_app::export!(LargeTableApp: makeLarge, measureLarge);

impl LargeTableApp {
    async fn make_large(&self, count: f64) -> Result<Table<Chunk>, Error> {
        let n = count as usize;
        let mut builder = TableBuilder::<Chunk>::with_capacity(n);
        for i in 0..n {
            let ch = (b'A' + (i % 26) as u8) as char;
            let body = std::iter::repeat_n(ch, ONE_MIB).collect::<String>();
            builder.push(Chunk {
                id: i as f64,
                body,
            })?;
        }
        Ok(builder.finish())
    }

    async fn measure_large(&self, chunks: Table<Chunk>) -> Result<String, Error> {
        let mut id_sum = 0i64;
        let mut bytes = 0usize;
        for (i, row) in chunks.iter().enumerate() {
            id_sum += row.id() as i64;
            let body = row.body().as_bytes();
            bytes += body.len();
            let want = b'A' + (i % 26) as u8;
            if body.first() != Some(&want) || body.last() != Some(&want) {
                return Ok("bad".into());
            }
        }
        Ok(format!("{id_sum}:{bytes}:ok"))
    }
}
