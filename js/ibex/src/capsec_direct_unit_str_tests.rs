use super::*;
use exact_library_carrier::Library;
use exact_plan::Value;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

extern "C" fn dummy_open(_: *const abi::Host) -> *mut c_void {
    core::ptr::dangling_mut()
}
extern "C" fn dummy_turn(_: *mut c_void, _: *const abi::Batch, _: *mut abi::Batch) -> i32 {
    0
}
extern "C" fn dummy_release(_: *mut c_void) {}
extern "C" fn dummy_close(_: *mut c_void) {}

#[test]
fn direct_unit_and_string_returns_and_drop_view_on_utf8_error() {
    static HITS: AtomicUsize = AtomicUsize::new(0);
    static DROPS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn drop_str(handle: u64) {
        if handle != 0 {
            drop(Box::from_raw(handle as *mut Vec<u8>));
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    unsafe extern "C" fn ping_fn(args: *const abi::DirectArg, _out: *mut c_void) -> i32 {
        HITS.fetch_add((*args).number as usize, Ordering::SeqCst);
        0
    }

    unsafe extern "C" fn greet_fn(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
        let b = (*args).bytes;
        let s = if b.length == 0 {
            ""
        } else {
            core::str::from_utf8(core::slice::from_raw_parts(b.data, b.length)).unwrap()
        };
        let view = if s == "empty" {
            abi::View {
                handle: 0,
                bytes: abi::Bytes {
                    data: core::ptr::null(),
                    length: 0,
                },
            }
        } else {
            let bytes = if s == "bad" {
                vec![0xffu8, 0xfe]
            } else {
                format!("héllo {s} 🚀").into_bytes()
            };
            let boxed = Box::new(bytes);
            let data = boxed.as_ptr();
            let length = boxed.len();
            abi::View {
                handle: Box::into_raw(boxed) as u64,
                bytes: abi::Bytes { data, length },
            }
        };
        out.cast::<abi::View>().write(view);
        0
    }

    let ping = DirectFunction {
        name: "ping".into(),
        params: vec![DirectParam::Number],
        ret: DirectReturn::Unit,
    };
    let greet = DirectFunction {
        name: "greet".into(),
        params: vec![DirectParam::String],
        ret: DirectReturn::String,
    };
    let trailer = DirectTrailer {
        tables: vec![],
        functions: vec![ping.clone(), greet.clone()],
    };
    let enc = Value::list(vec![
        Value::list(vec![
            Value::Number(f64::from(abi::export::FUNCTION)),
            Value::str(&ping.name),
            Value::str(&ping.digest()),
        ]),
        Value::list(vec![
            Value::Number(f64::from(abi::export::FUNCTION)),
            Value::str(&greet.name),
            Value::str(&greet.digest()),
        ]),
    ])
    .to_bytes();
    let exp: &'static [u8] = Box::leak(enc.into_boxed_slice());
    let fns: &'static [*const c_void] = Box::leak(Box::new([
        ping_fn as abi::DirectFn as *const c_void,
        greet_fn as abi::DirectFn as *const c_void,
    ]));
    let raw: &'static abi::Library = Box::leak(Box::new(abi::Library {
        version: abi::VERSION,
        size: core::mem::size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: exp.as_ptr(),
            length: exp.len(),
        },
        functions: fns.as_ptr(),
        function_count: fns.len(),
        open: dummy_open,
        turn: dummy_turn,
        release: dummy_release,
        close: dummy_close,
        drop_view: Some(drop_str),
    }));
    let lib = unsafe { Library::new(raw) }.unwrap();
    let (app_mint, _) = bind(&trailer, &[lib]).unwrap();

    let mut vm = Vm::new(Default::default()).unwrap();
    let app_obj = app_mint.unwrap()(&mut vm, "exact:app").unwrap();
    let h_app = vm.push_root(app_obj);

    let run_fn = super::tests::eval_module_fn(
        &mut vm,
        r#"export function run(a) {
            const u = a.ping(7);
            const g = a.greet("world");
            const e = a.greet("empty");
            let bad = false;
            try { a.greet("bad"); } catch (err) { bad = String(err).includes("UTF-8"); }
            return `${typeof u}|${g}|${e.length}|${bad}`;
        }"#,
        "run",
    );
    let live_app = vm.root_at(h_app);
    let out = vm
        .call_value(run_fn, JsValue::UNDEFINED, &[live_app])
        .unwrap();
    vm.pop_roots(h_app);

    assert_eq!(
        as_str_cow(&vm, out).unwrap(),
        "undefined|héllo world 🚀|0|true"
    );
    assert_eq!(HITS.load(Ordering::SeqCst), 7);
    assert_eq!(
        DROPS.load(Ordering::SeqCst),
        2,
        "drop_view must run for both valid and invalid-UTF-8 string returns"
    );
}
