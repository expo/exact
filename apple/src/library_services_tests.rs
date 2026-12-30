//! Host integration tests for Apple compiled app-code Step 5a services (LLP 1279 step 5).

use super::*;
use exact_app::{Error, Instant, State, background, files, life, secrets};
use exact_library_session::{
    Carrier, Library, NoNetwork,
    services::{NativeFileBackend, NativeSecretBackend},
};
use exact_service_files::{
    AppFolders, DirAssetBackend, FileError, PickRequest, PickedBackend, PickedItem,
};
use exact_service_secrets::memory_keys::{MemoryHardwareKeys, ecies_encrypt};
use exact_service_secrets::native::{
    GrantedSecrets, NativeSecretStore, SecretError, SecretOptions,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

#[derive(Default)]
struct MemNativeSecrets {
    items: Mutex<BTreeMap<String, (Vec<u8>, SecretOptions)>>,
}

impl NativeSecretStore for MemNativeSecrets {
    fn read(&self, name: &str, options: &SecretOptions) -> Result<Option<Vec<u8>>, SecretError> {
        let map = self.items.lock().unwrap();
        Ok(map.get(name).map(|(v, stored)| {
            if stored.access_group == options.access_group {
                v.clone()
            } else {
                Vec::new()
            }
        }))
    }

    fn write(&self, name: &str, value: &[u8], options: &SecretOptions) -> Result<(), SecretError> {
        self.items
            .lock()
            .unwrap()
            .insert(name.to_owned(), (value.to_vec(), options.clone()));
        Ok(())
    }

    fn delete(&self, name: &str, _: &SecretOptions) -> Result<(), SecretError> {
        self.items.lock().unwrap().remove(name);
        Ok(())
    }
}

struct TestPicker {
    path: PathBuf,
    released: Arc<Mutex<Vec<u64>>>,
}

impl PickedBackend for TestPicker {
    fn pick(&self, _: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        Ok(vec![PickedItem {
            lease_id: 0,
            bookmark: "bm-apple-1".into(),
            name: "picked.txt".into(),
            is_dir: false,
            path: Some(self.path.clone()),
            fd: None,
        }])
    }

    fn open_picked(&self, bookmark: &str, _: bool) -> Result<PickedItem, FileError> {
        if bookmark != "bm-apple-1" {
            return Err(FileError::new("E_NOT_FOUND", "unknown bookmark"));
        }
        Ok(PickedItem {
            lease_id: 77,
            bookmark: bookmark.into(),
            name: "picked.txt".into(),
            is_dir: false,
            path: Some(self.path.clone()),
            fd: None,
        })
    }

    fn release_picked(&self, lease_id: u64) {
        self.released.lock().unwrap().push(lease_id);
    }
}

#[derive(Default)]
struct AppleServicesApp {
    life_log: Rc<State<String>>,
}

impl exact_app::__private::App for AppleServicesApp {
    fn call(
        self: Rc<Self>,
        source: &str,
        args: Vec<exact_app::__private::Value>,
        _: Vec<exact_app::__private::RawTable>,
    ) -> exact_app::__private::Answering {
        let source = source.to_owned();
        let this = self.clone();
        Box::pin(async move {
            match source.as_str() {
                "timers_check" => {
                    let t0 = Instant::now();
                    exact_app::sleep(Duration::from_millis(12)).await;
                    let elapsed = t0.elapsed();
                    let mut iv = exact_app::interval(Duration::from_millis(5));
                    let _ = iv.tick().await;
                    let _ = iv.tick().await;
                    let timed_out = exact_app::timeout(
                        Duration::from_millis(5),
                        exact_app::sleep(Duration::from_secs(10)),
                    )
                    .await
                    .is_err();
                    let r1 = exact_app::random_bytes(32);
                    let r2 = exact_app::random_bytes(32);
                    let now_ok = exact_app::now_ms() > 1_700_000_000_000;
                    Ok(exact_app::__private::Value::Text(format!(
                        "ok:{}:{}:{}:{}",
                        elapsed >= Duration::from_millis(8),
                        timed_out,
                        r1 != r2,
                        now_ok
                    ))
                    .into())
                }
                "life_check" => {
                    let mut stream = exact_app::life();
                    let task = life::begin_background_task("flush").await?;
                    let rem = task.remaining().map(|d| d.as_millis()).unwrap_or(0);
                    let ev1 = stream.next().await.unwrap();
                    let ev2 = stream.next().await.unwrap();
                    let ev3 = stream.next().await.unwrap();
                    task.end();
                    Ok(exact_app::__private::Value::Text(format!(
                        "{rem}:{ev1:?}:{ev2:?}:{ev3:?}:{:?}",
                        life::state()
                    ))
                    .into())
                }
                "secrets_check" => {
                    // 96 KiB secret (> app.ts's 64 KiB cap) + options + denied key + hardware keys.
                    let big = vec![0xABu8; 96 * 1024];
                    let opts = secrets::Options::new()
                        .accessible(secrets::Accessible::WhenUnlockedThisDeviceOnly)
                        .unlock(secrets::UnlockPolicy::UserPresence)
                        .prompt("Confirm vault access")
                        .access_group("TEAM.shared.vault");
                    secrets::write_with("vault", &big, &opts).await?;
                    let got = secrets::read_with("vault", &opts).await?.unwrap();
                    let denied = secrets::read("ungranted").await.is_err();
                    let kopts = secrets::keys::KeyOptions::new().prompt("Sign device challenge");
                    let info = secrets::keys::make("hw_key", &kopts).await?;
                    let sig = secrets::keys::sign("hw_key", b"hello-apple", &kopts).await?;
                    let ct = ecies_encrypt(&info.public_key, b"enclave-secret").unwrap();
                    let pt = secrets::keys::decrypt("hw_key", &ct, &kopts).await?;
                    let peer = secrets::keys::make("hw_peer", &kopts).await?;
                    let s1 = secrets::keys::agree("hw_key", &peer.public_key, &kopts).await?;
                    let s2 = secrets::keys::agree("hw_peer", &info.public_key, &kopts).await?;
                    secrets::keys::delete("hw_key", &kopts).await?;
                    let gone = secrets::keys::public_key("hw_key").await?.is_none();
                    Ok(exact_app::__private::Value::Text(format!(
                        "len={}:denied={denied}:pub={}:sig={}:pt={}:ecdh={}:gone={gone}",
                        got.len(),
                        info.public_key.len(),
                        !sig.is_empty(),
                        String::from_utf8_lossy(&pt),
                        s1 == s2 && s1.len() == 32
                    ))
                    .into())
                }
                "files_check" => {
                    let dirs = files::dirs().await?;
                    let asset = files::asset_string("hello.txt").await?;
                    let target = dirs.data.join("native.txt");
                    let target_w = target.clone();
                    exact_app::blocking(move || std::fs::write(&target_w, b"from-rust").unwrap())
                        .await?;
                    let read_back =
                        exact_app::blocking(move || std::fs::read_to_string(&target).unwrap())
                            .await?;
                    let mut watcher = files::watch(&dirs.data, false).await?;
                    let watch_file = dirs.data.join("watched.txt");
                    exact_app::blocking(move || std::fs::write(&watch_file, b"ping").unwrap())
                        .await?;
                    let changed = exact_app::timeout(Duration::from_secs(3), watcher.next())
                        .await
                        .ok()
                        .flatten()
                        .is_some();
                    let picked = files::pick(&files::PickOptions::default()).await?;
                    let handle = files::open_picked(&picked[0].token, false).await?;
                    let picked_text = std::fs::read_to_string(handle.path.as_ref().unwrap())
                        .map_err(|e| Error::code("E_IO", e.to_string()))?;
                    handle.close();
                    Ok(exact_app::__private::Value::Text(format!(
                        "asset={asset}:io={read_back}:watch={changed}:picked={picked_text}"
                    ))
                    .into())
                }
                "bg_check" => {
                    let avail = background::availability().await?;
                    background::register(
                        "sync",
                        &background::TaskSpec::refresh("bg_wake")
                            .earliest(Duration::from_secs(60))
                            .requires_network(true),
                    )
                    .await?;
                    background::request("sync", &background::RequestSpec::default()).await?;
                    background::unregister("sync").await?;
                    Ok(exact_app::__private::Value::Text(avail.lifetime).into())
                }
                "bg_wake" => {
                    exact_app::sleep(Duration::from_millis(5)).await;
                    Ok(exact_app::__private::Value::Text("bg-ran".into()).into())
                }
                "bg_hang" => {
                    exact_app::sleep(Duration::from_secs(60)).await;
                    Ok(exact_app::__private::Value::Text("never".into()).into())
                }
                _ => {
                    let _ = (args, this.life_log.get());
                    Err(Error::code("E_UNKNOWN", source))
                }
            }
        })
    }
}

fn test_library() -> Library {
    static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
    let lib = LIB.get_or_init(|| {
        exact_app::__private::library::<AppleServicesApp>(
            exact_app::__private::exports(&[
                "timers_check",
                "life_check",
                "secrets_check",
                "files_check",
                "bg_check",
                "bg_wake",
                "bg_hang",
            ]),
            &[],
        )
    });
    // SAFETY: static library table produced by `exact_app`.
    unsafe { Library::new(lib) }.unwrap()
}

fn ask_text(carrier: &Carrier, source: &str) -> String {
    let (tx, rx) = mpsc::channel();
    carrier.ask(
        source,
        Value::list(Vec::new()).to_bytes(),
        Vec::new(),
        move |ans| {
            let _ = tx.send(ans);
        },
    );
    let bytes = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    Value::from_bytes(bytes.bytes())
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn apple_host_services_timers_life_secrets_files_and_headless_background() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_dir = tmp.path().join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(assets_dir.join("hello.txt"), "apple-asset").unwrap();
    let picked_file = tmp.path().join("picked.txt");
    std::fs::write(&picked_file, "scoped-data").unwrap();

    let released_leases = Arc::new(Mutex::new(Vec::new()));
    let ended_tasks = Arc::new(Mutex::new(Vec::new()));
    let bg_calls = Arc::new(Mutex::new(Vec::new()));
    let expire_slot: Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>> = Arc::default();

    let grants = "secret.keep vault\nsecret.keep hw_key\nsecret.keep hw_peer\nbackground.sync";
    let mem_secrets = Arc::new(MemNativeSecrets::default());
    let mem_keys = Arc::new(MemoryHardwareKeys::new());
    let granted = Arc::new(
        GrantedSecrets::new(grants, BTreeSet::new(), mem_secrets.clone(), mem_keys).unwrap(),
    );

    let expire_c = expire_slot.clone();
    let ended_c = ended_tasks.clone();
    let life_hooks = AppleLifeHooks {
        begin_task: Some(Arc::new(move |_name, on_expire| {
            *expire_c.lock().unwrap() = Some(on_expire);
            Ok((42, Some(29_000)))
        })),
        end_task: Some(Arc::new(move |id| {
            ended_c.lock().unwrap().push(id);
        })),
    };

    let bg_reg = bg_calls.clone();
    let bg_req = bg_calls.clone();
    let bg_unreg = bg_calls.clone();
    let bg_hooks = AppleBackgroundHooks {
        is_ios: true,
        register: Some(Arc::new(move |id, kind, src, _, net, _| {
            bg_reg
                .lock()
                .unwrap()
                .push(format!("reg:{id}:{kind}:{src}:{net}"));
            Ok(())
        })),
        request: Some(Arc::new(move |id, _, _, _| {
            bg_req.lock().unwrap().push(format!("req:{id}"));
            Ok(())
        })),
        unregister: Some(Arc::new(move |id| {
            bg_unreg.lock().unwrap().push(format!("unreg:{id}"));
            Ok(())
        })),
    };

    let folders = AppFolders {
        data: tmp.path().join("data"),
        caches: tmp.path().join("caches"),
        temp: tmp.path().join("temp"),
        shared: Some(tmp.path().join("shared")),
        assets: Some(assets_dir.clone()),
    };
    let picker = Arc::new(TestPicker {
        path: picked_file,
        released: released_leases.clone(),
    });
    let assets = Arc::new(DirAssetBackend::new(Some(assets_dir)));

    let carrier = Carrier::start(test_library(), |replies| {
        compose_apple_services(
            NoNetwork(replies.clone()),
            replies.clone(),
            Some(life_hooks),
            Some((grants, bg_hooks)),
        )
        .with_secrets(NativeSecretBackend::new(granted))
        .with_files(NativeFileBackend::new(folders, assets, picker, replies))
    });

    assert_eq!(ask_text(&carrier, "timers_check"), "ok:true:true:true:true");
    assert_eq!(
        ask_text(&carrier, "secrets_check"),
        "len=98304:denied=true:pub=65:sig=true:pt=enclave-secret:ecdh=true:gone=true"
    );
    // Verify custom prompt and access_group reached the native Apple store.
    let (_, stored_opts) = mem_secrets
        .items
        .lock()
        .unwrap()
        .get("vault")
        .unwrap()
        .clone();
    assert_eq!(stored_opts.prompt.as_deref(), Some("Confirm vault access"));
    assert_eq!(
        stored_opts.access_group.as_deref(),
        Some("TEAM.shared.vault")
    );

    assert_eq!(
        ask_text(&carrier, "files_check"),
        "asset=apple-asset:io=from-rust:watch=true:picked=scoped-data"
    );
    // Give close_picked message a moment to be processed by the carrier thread.
    let _ = ask_text(&carrier, "bg_check");
    assert!(released_leases.lock().unwrap().contains(&77));
    assert_eq!(
        *bg_calls.lock().unwrap(),
        vec![
            "reg:sync:refresh:bg_wake:true".to_owned(),
            "req:sync".to_owned(),
            "unreg:sync".to_owned(),
        ]
    );

    // Life stream + begin_background_task + TaskExpiring delivery.
    let (tx, rx) = mpsc::channel();
    carrier.ask(
        "life_check",
        Value::list(Vec::new()).to_bytes(),
        Vec::new(),
        move |ans| {
            let _ = tx.send(ans);
        },
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let on_expire = loop {
        if let Some(cb) = expire_slot.lock().unwrap().take() {
            break cb;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "begin_background_task did not fire"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    carrier.push_life(LifeEvent {
        kind: abi::life_kind::BACKGROUND,
        task_id: 0,
    });
    carrier.push_life(LifeEvent {
        kind: abi::life_kind::MEMORY_WARNING,
        task_id: 0,
    });
    on_expire();
    let life_ans = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let life_text = Value::from_bytes(life_ans.bytes())
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        life_text,
        "29000:Background:MemoryWarning:TaskExpiring(42):Background"
    );
    carrier.close();
    assert!(ended_tasks.lock().unwrap().contains(&42));

    // Headless screenless background task execution + expiration cancellation.
    let bg_out = run_background_task(
        test_library(),
        |replies| compose_apple_services(NoNetwork(replies.clone()), replies, None, None),
        "bg_wake",
        Duration::from_secs(3),
        None,
    )
    .unwrap();
    assert_eq!(
        Value::from_bytes(bg_out.bytes()).unwrap().as_str(),
        Some("bg-ran")
    );

    let cancel = BackgroundCancel::new();
    let cancel_t = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        cancel_t.cancel();
    });
    let expired = run_background_task(
        test_library(),
        |replies| compose_apple_services(NoNetwork(replies.clone()), replies, None, None),
        "bg_hang",
        Duration::from_secs(10),
        Some(cancel),
    );
    assert!(expired.is_err());
}
