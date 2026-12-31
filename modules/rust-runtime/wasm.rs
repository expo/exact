//! The calls that a worker of the page makes to an app's Rust provider (LLP 1172.008.003 D3). The
//! build compiles this file into the provider's own crate, so it uses only `std`. The page makes an
//! instance for each session, so what is static here belongs to one session.
#![allow(unexpected_cfgs)] // As in `module.rs`.
use super::{
    json,
    module::{Context, Module, Service},
};
use std::{cell::RefCell, panic, path::Path, sync::atomic::AtomicBool};

thread_local! {
    /// The answer of the last call or its error, or the panic that ended the module.
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

pub struct Session<P> {
    module: Option<Module<P>>,
    input: Vec<u8>,
}

impl<P: Service + Default> Session<P> {
    pub const fn new() -> Self {
        Self {
            module: None,
            input: Vec::new(),
        }
    }

    /// Where the worker writes the operation's name and, after it, the arguments.
    pub fn input(&mut self, length: usize) -> *mut u8 {
        // Without room for the arguments, the module ends with no text.
        OUTPUT.take();
        self.input.clear();
        self.input.resize(length, 0);
        self.input.as_mut_ptr()
    }

    /// Whether the call has an answer. A panic traps here, and its text is then the output.
    pub fn call(&mut self, name: usize) -> bool {
        self.call_with(name, |context| context)
    }

    /// Make a call whose context `lend` completes.
    pub(super) fn call_with(
        &mut self,
        name: usize,
        lend: impl FnOnce(Context<'_>) -> Context<'_>,
    ) -> bool {
        let module = self.module.get_or_insert_with(|| {
            panic::set_hook(Box::new(|panic| {
                OUTPUT.set(panic.to_string());
            }));
            Module::default()
        });
        let (name, fields) = self.input.split_at(name);
        let fields = std::str::from_utf8(fields).ok().and_then(json::read);
        let cancelled = AtomicBool::new(false);
        let context = lend(Context::new(Path::new(""), &cancelled));
        let answer = module
            .call(&context, &String::from_utf8_lossy(name), fields)
            .and_then(|value| json::write(&value));
        let answered = answer.is_ok();
        OUTPUT.set(answer.unwrap_or_else(|error| error));
        answered
    }
}

#[cfg(exact_streams)]
pub(super) fn set_output(text: String) {
    OUTPUT.set(text);
}

pub fn output() -> (*const u8, usize) {
    OUTPUT.with_borrow(|text| (text.as_ptr(), text.len()))
}
