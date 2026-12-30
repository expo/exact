//! Test fixture exercising SDK edge cases on wasm32 (mirrors `Careless` & `Waiting` in `library.rs`).
use exact_app::__private::{library, Answer, Answering, App, RawTable as Table, Value};
use exact_app::{abi, http, Error};
use std::{
    cell::{Cell, RefCell},
    future::{poll_fn, Future},
    mem::{offset_of, size_of},
    rc::Rc,
    sync::OnceLock,
    task::Poll,
};

struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the test asked for it");
    }
}

#[derive(Default)]
struct Careless {
    table: Cell<Option<Table>>,
    lent: RefCell<Option<Answering>>,
    polls: Cell<u32>,
}

impl App for Careless {
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            let number = |n: usize| Ok(Answer::Value(Value::Number(n as f64)));
            match source.as_str() {
                "keep twice" => {
                    let (one, two) = (tables[0].keep(), tables[0].keep());
                    let (one, two) = (one.await?, two.await?);
                    drop(one);
                    let _ = http::get("https://notes.test/").send().await;
                    let read: usize = two.read(|b| b.iter().map(|byte| usize::from(*byte)).sum());
                    drop(two);
                    number(read)
                }
                "send" => {
                    for _ in 0..3 {
                        drop(http::get("https://notes.test/").send().await);
                    }
                    number(3)
                }
                "keep and drop" => {
                    let (one, two) = (tables[0].keep(), tables[0].keep());
                    drop(one);
                    let two = two.await?;
                    drop(http::get("https://notes.test/").send().await);
                    let read: usize = two.read(|b| b.iter().map(|byte| usize::from(*byte)).sum());
                    number(read)
                }
                "sign out" => {
                    exact_app::reopen();
                    number(0)
                }
                "bomb" => {
                    let _bomb = Bomb;
                    std::future::pending().await
                }
                "spin" => {
                    poll_fn(|context| {
                        context.waker().wake_by_ref();
                        Poll::<()>::Pending
                    })
                    .await;
                    number(0)
                }
                "large" => Ok(Answer::Value(Value::Text(
                    "x".repeat(abi::wasm_limit::BYTES),
                ))),
                "large post" => {
                    let body = vec![0; abi::wasm_limit::BYTES];
                    let sent = http::post("https://notes.test/").body(body).send().await;
                    number(usize::from(sent.is_err()))
                }
                "lend" => {
                    let mut reply: Answering = Box::pin(async {
                        let reply = http::get("https://notes.test/").send().await;
                        reply
                            .map(|_| Answer::Value(Value::Unit))
                            .map_err(Into::into)
                    });
                    poll_fn(|context| Poll::Ready(reply.as_mut().poll(context).is_ready())).await;
                    *self.lent.borrow_mut() = Some(reply);
                    std::future::pending().await
                }
                "borrow" => {
                    let lent = self.lent.take().expect("a call lent its request");
                    lent.await
                }
                "flood" => {
                    let send = |_| Box::pin(http::get("https://notes.test/").send());
                    let mut sent: Vec<_> = (0..40_000).map(send).collect();
                    poll_fn(|context| {
                        for sent in &mut sent {
                            let _ = sent.as_mut().poll(context);
                        }
                        Poll::<()>::Pending
                    })
                    .await;
                    number(0)
                }
                "burst" => {
                    let mut sent: Vec<_> = (0..5)
                        .map(|_| Box::pin(http::get("https://notes.test/").send()))
                        .collect();
                    poll_fn(|context| {
                        sent.retain_mut(|sent| sent.as_mut().poll(context).is_pending());
                        if sent.is_empty() {
                            Poll::Ready(())
                        } else {
                            Poll::Pending
                        }
                    })
                    .await;
                    number(5)
                }
                "wait" => {
                    let mut reply = Box::pin(http::get("https://notes.test/").send());
                    let polls = self.clone();
                    poll_fn(move |context| {
                        polls.polls.set(polls.polls.get() + 1);
                        reply.as_mut().poll(context)
                    })
                    .await?;
                    Ok(Answer::Value(Value::Unit))
                }
                "polls" => {
                    let count = self.polls.replace(0);
                    number(count as usize)
                }
                "read range" => {
                    let start = args[0].number().unwrap() as usize;
                    let end = args[1].number().unwrap() as usize;
                    let sum: usize = tables[0]
                        .read_range(start..end, |b| b.iter().map(|&x| usize::from(x)).sum());
                    number(sum)
                }
                "kept range" => {
                    let start = args[0].number().unwrap() as usize;
                    let end = args[1].number().unwrap() as usize;
                    let kept = tables[0].keep().await?;
                    let sum: usize =
                        kept.read_range(start..end, |b| b.iter().map(|&x| usize::from(x)).sum());
                    number(sum)
                }
                "read late" => {
                    let t = tables[0];
                    let _ = http::get("https://notes.test/").send().await;
                    number(t.read(<[u8]>::len))
                }
                "grow" => {
                    let buf = vec![42u8; 2 << 20];
                    number(buf.len())
                }
                "layout" => {
                    let values = [
                        size_of::<abi::Bytes>(),
                        offset_of!(abi::Bytes, length),
                        size_of::<abi::View>(),
                        offset_of!(abi::View, bytes),
                        size_of::<abi::Batch>(),
                        offset_of!(abi::Batch, views),
                        offset_of!(abi::Batch, view_count),
                        size_of::<abi::Host>(),
                        offset_of!(abi::Host, context),
                        offset_of!(abi::Host, wake),
                        size_of::<abi::Library>(),
                        offset_of!(abi::Library, exports),
                        offset_of!(abi::Library, functions),
                        offset_of!(abi::Library, function_count),
                        offset_of!(abi::Library, open),
                        offset_of!(abi::Library, turn),
                        offset_of!(abi::Library, release),
                        offset_of!(abi::Library, close),
                        offset_of!(abi::Library, drop_view),
                        abi::wasm_limit::RECORDS,
                        abi::wasm_limit::BYTES,
                    ];
                    Ok(Answer::Value(Value::List(
                        values
                            .into_iter()
                            .map(|n| Value::Number(n as f64))
                            .collect(),
                    )))
                }
                "hold" => {
                    self.table.set(Some(tables[0]));
                    number(0)
                }
                "put" => {
                    let url = args[0].text().unwrap();
                    let method = args[1].text().unwrap();
                    let name = args[2].text().unwrap();
                    let value = args[3].text().unwrap();
                    let body = args[4].text().unwrap();
                    let reply = http::request(method, url)
                        .header(name, value)
                        .header("X-Tag", "a")
                        .header("X-Tag", "b")
                        .body(body)
                        .send()
                        .await?;
                    let etag = reply.header("etag").unwrap_or("").to_owned();
                    let body = String::from_utf8_lossy(&reply.body).into_owned();
                    let headers = reply
                        .headers
                        .into_iter()
                        .map(|(k, v)| Value::List(vec![Value::Text(k), Value::Text(v)]))
                        .collect();
                    Ok(Answer::Value(Value::Record(vec![
                        Value::Number(f64::from(reply.status)),
                        Value::Text(body),
                        Value::Text(etag),
                        Value::List(headers),
                    ])))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

impl Drop for Careless {
    fn drop(&mut self) {
        if let Some(table) = self.table.take() {
            // Traps on wasm32 because the turn has ended.
            let _ = table.read(<[u8]>::len);
        }
    }
}

fn careless_library() -> *const abi::Library {
    static LIBRARY: OnceLock<abi::Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let mut exports = Vec::new();
        Value::List(Vec::new()).encode(&mut exports);
        library::<Careless>(exports.leak(), &[])
    })
}

exact_app::export_wasm!(Careless, careless_library);
