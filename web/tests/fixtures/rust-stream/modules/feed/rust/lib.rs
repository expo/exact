use super::api::{
    AddArgs, Context, FinishArgs, Operations, ReadersArgs, RecentArgs, Row, RowsArgs, Sender,
    TotalArgs,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

/// Each `add` sends to every stream that is open.
#[derive(Default)]
pub struct Provider {
    count: f64,
    readers: Arc<AtomicUsize>,
    rows: Vec<Sender<Row>>,
    recent: Vec<Sender<Vec<u8>>>,
    total: Vec<Sender<f64>>,
}

fn row(id: f64) -> Row {
    let note = (id == 2.0).then(|| "é\"".into());
    Row { id, note }
}

impl Operations for Provider {
    fn rows(&mut self, _: &Context, args: RowsArgs, sender: Sender<Row>) -> Result<(), String> {
        if args.first == -2.0 {
            sender.on_close(|| std::process::abort());
        } else if args.first < 0.0 {
            // The provider still holds the sender of a stream that it refuses.
            self.rows.push(sender);
            return Err("no such row".into());
        }
        self.readers.fetch_add(1, Ordering::Relaxed);
        let readers = self.readers.clone();
        sender.on_close(move || {
            readers.fetch_sub(1, Ordering::Relaxed);
        });
        for id in args.first as usize..self.count as usize {
            sender.send(row(id as f64))?;
        }
        self.rows.push(sender);
        Ok(())
    }

    fn recent(
        &mut self,
        _: &Context,
        args: RecentArgs,
        sender: Sender<Vec<u8>>,
    ) -> Result<(), String> {
        if args.first < 0.0 {
            sender.on_close(|| std::process::abort());
            if args.first < -1.0 {
                return Err("no recent rows".into());
            }
        }
        self.recent.push(sender);
        Ok(())
    }

    fn total(&mut self, _: &Context, _: TotalArgs, sender: Sender<f64>) -> Result<(), String> {
        sender.send(self.count)?;
        self.total.push(sender);
        Ok(())
    }

    fn add(&mut self, _: &Context, args: AddArgs) -> Result<f64, String> {
        for _ in 0..args.count as usize {
            let id = self.count;
            self.rows.retain(|sender| sender.send(row(id)).is_ok());
            self.recent
                .retain(|sender| sender.send(vec![id as u8, 255]).is_ok());
            self.count += 1.0;
            self.total.retain(|sender| sender.send(self.count).is_ok());
        }
        Ok(self.count)
    }

    fn finish(&mut self, _: &Context, args: FinishArgs) -> Result<(), String> {
        match &*args.how {
            "end" => self.rows.clear(),
            "infinite" => self
                .rows
                .retain(|sender| sender.send(row(f64::INFINITY)).is_ok()),
            "panic" => panic!("a provider's bug"),
            other => return Err(other.into()),
        }
        Ok(())
    }

    fn readers(&mut self, _: &Context, _: ReadersArgs) -> Result<f64, String> {
        Ok(self.readers.load(Ordering::Relaxed) as f64)
    }
}
