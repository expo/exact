//! Apple host integration test for compiled `app.swift` Step 5a services (LLP 1279 step 5).

use super::*;

#[cfg(target_os = "macos")]
#[test]
fn swift_apple_host_services_timers_life_secrets_files_blocking_and_background() {
    if !exact_library_build::test_compiler(exact_library_build::Language::Swift) {
        return;
    }
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("apple sits directly under repository root");
    let app_dir = tempfile::tempdir().unwrap();
    std::fs::write(
        app_dir.path().join("app.json"),
        r#"{
  "app": { "id": "dev.exact.test.swift.services", "name": "SwiftAppleServices" },
  "grants": ["secret.keep vault", "secret.keep hw_key", "secret.keep hw_peer", "background.sync"],
  "background_tasks": [{ "id": "sync", "kind": "refresh", "handler": "bgWake" }]
}"#,
    )
    .unwrap();
    std::fs::write(
        app_dir.path().join("app.contract"),
        r#"component App:
  resource t = timersCheck() as shape string else empty()
  resource l = lifeCheck() as shape string else empty()
  resource s = secretsCheck() as shape string else empty()
  resource f = filesCheck() as shape string else empty()
  resource b = bgCheck() as shape string else empty()
  resource w = bgWake() as shape string else empty()
  view:
    text t
"#,
    )
    .unwrap();
    std::fs::write(
        app_dir.path().join("app.swift"),
        r#"import ExactApp
import Foundation

final class SwiftServicesApp {
  func timersCheck() async throws -> String {
    let t0 = ExactInstant.now()
    try await sleep(milliseconds: 12)
    let elapsedOk = t0.elapsedMilliseconds >= 8
    var ticks = 0
    for try await _ in interval(milliseconds: 5) {
      ticks += 1
      if ticks == 2 { break }
    }
    var timedOut = false
    do {
      try await withTimeout(milliseconds: 5) {
        try await sleep(for: .seconds(10))
      }
    } catch is ExactTimeoutError {
      timedOut = true
    }
    let fastVal = try await withTimeout(milliseconds: 5000) { "fast" }
    let r1 = randomBytes(32)
    let r2 = randomBytes(32)
    let nowOk = nowMs() > 1_700_000_000_000
    return "ok:\(elapsedOk):\(ticks == 2):\(timedOut):\(fastVal == "fast"):\(r1 != r2):\(nowOk)"
  }

  func lifeCheck() async throws -> String {
    let s1 = try Life.events()
    let s2 = try Life.events()
    let task = try await Life.beginBackgroundTask(name: "flush")
    let rem = task.remainingMs ?? 0
    let a1 = await s1.next()
    let a2 = await s2.next()
    let b1 = await s1.next()
    let c1 = await s1.next()
    s1.stop()
    s2.stop()
    task.end()
    let broadcastOk = (a1 == .background && a2 == .background)
    let seqOk = (b1 == .memoryWarning && c1 == .taskExpiring(42) && Life.state() == .background)
    return "\(rem):\(broadcastOk):\(seqOk)"
  }

  func secretsCheck() async throws -> String {
    let big = [UInt8](repeating: 0xAB, count: 96 * 1024)
    let opts = Secrets.Options(
      accessible: .whenUnlockedThisDeviceOnly,
      unlock: .userPresence,
      prompt: "Confirm vault access",
      accessGroup: "TEAM.shared.vault"
    )
    try await Secrets.write("vault", bytes: big, options: opts)
    let got = try await Secrets.read("vault", options: opts) ?? []
    var denied = false
    do {
      _ = try await Secrets.read("ungranted")
    } catch let err as ExactError where err.code == "E_DENIED" {
      denied = true
    }
    let kopts = Secrets.Keys.KeyOptions(prompt: "Sign device challenge")
    let info = try await Secrets.Keys.make("hw_key", options: kopts)
    let sig = try await Secrets.Keys.sign("hw_key", data: Array("hello-swift".utf8), options: kopts)
    let peer = try await Secrets.Keys.make("hw_peer", options: kopts)
    let s1 = try await Secrets.Keys.agree("hw_key", peerPublicKey: peer.publicKey, options: kopts)
    let s2 = try await Secrets.Keys.agree("hw_peer", peerPublicKey: info.publicKey, options: kopts)
    try await Secrets.Keys.delete("hw_key", options: kopts)
    let gone = try await Secrets.Keys.publicKey("hw_key", options: kopts) == nil
    return "len=\(got.count):denied=\(denied):pub=\(info.publicKey.count):sig=\(!sig.isEmpty):ecdh=\(s1 == s2 && s1.count == 32):gone=\(gone)"
  }

  func filesCheck() async throws -> String {
    let dirs = try await Files.dirs()
    let asset = try await Files.assetString("hello.txt")
    let target = dirs.data + "/swift-native.txt"
    try await blocking {
      try "from-swift".write(toFile: target, atomically: true, encoding: .utf8)
    }
    let readBack = try await blocking {
      try String(contentsOfFile: target, encoding: .utf8)
    }
    // 6 concurrent blocking jobs prove no 4-thread pool ceiling.
    final class BarrierBox: @unchecked Sendable {
      let cond = NSCondition()
      var arrived = 0
      func arriveAndWait(total: Int) -> Bool {
        cond.lock()
        arrived += 1
        if arrived >= total { cond.broadcast() }
        let deadline = Date().addingTimeInterval(3.0)
        while arrived < total {
          if !cond.wait(until: deadline) { break }
        }
        let ok = arrived >= total
        cond.unlock()
        return ok
      }
    }
    let barrier = BarrierBox()
    let allSix = try await withThrowingTaskGroup(of: Bool.self) { group in
      for _ in 0..<6 {
        group.addTask { try await blocking { barrier.arriveAndWait(total: 6) } }
      }
      var ok = true
      for try await v in group { ok = ok && v }
      return ok
    }
    let watcher = try await Files.watch(dirs.data, recursive: false)
    let watchFile = dirs.data + "/swift-watched.txt"
    try await blocking {
      try "ping".write(toFile: watchFile, atomically: true, encoding: .utf8)
    }
    var changed = false
    do {
      changed = try await ExactApp.withTimeout(.seconds(3)) {
        await watcher.next() != nil
      }
    } catch is ExactTimeoutError {
      changed = false
    }
    watcher.stop()
    let picked = try await Files.pick()
    let handle = try await Files.openPicked(picked[0].token, writable: false)
    let pickedText = try String(contentsOfFile: handle.path ?? "", encoding: .utf8)
    handle.close()
    return "asset=\(asset):io=\(readBack):par6=\(allSix):watch=\(changed):picked=\(pickedText)"
  }

  func bgCheck() async throws -> String {
    let avail = try await Background.availability()
    let spec = Background.TaskSpec.refresh("bgWake", earliest: .seconds(60), requiresNetwork: true)
    try await Background.register("sync", spec: spec)
    try await Background.request("sync")
    try await Background.unregister("sync")
    return avail.lifetime
  }

  func bgWake() async throws -> String {
    try await sleep(milliseconds: 5)
    return "swift-bg-ran"
  }
}

let exactApp = exactExport(
  SwiftServicesApp.self,
  "timersCheck", "lifeCheck", "secretsCheck", "filesCheck", "bgCheck", "bgWake"
)
"#,
    )
    .unwrap();

    let plan = contract::compile_path(&app_dir.path().join("app.contract")).unwrap();
    let plans = contract::app_code_plans(app_dir.path(), Some(&plan), None).unwrap();
    let built = exact_library_build::build_host_libraries(app_dir.path(), repo_root, Some(&plans))
        .unwrap()
        .remove(0);
    let entry = exact_library_session::load_dynamic_entry_named(
        &built.library,
        built.language.entry_symbol(),
    )
    .unwrap();

    let tmp = tempfile::tempdir().unwrap();
    let assets_dir = tmp.path().join("assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(assets_dir.join("hello.txt"), "apple-swift-asset").unwrap();
    let picked_file = tmp.path().join("picked.txt");
    std::fs::write(&picked_file, "swift-scoped-data").unwrap();

    let released_leases = Arc::new(Mutex::new(Vec::new()));
    let ended_tasks = Arc::new(Mutex::new(Vec::new()));
    let bg_calls = Arc::new(Mutex::new(Vec::new()));
    let expire_slot: Arc<Mutex<Option<Box<dyn FnOnce(u64) + Send>>>> = Arc::default();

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

    let carrier = Carrier::start(entry.open().unwrap(), |replies| {
        compose_apple_services(
            NoNetwork(replies.clone()),
            replies.clone(),
            Some(life_hooks),
            Some((grants, bg_hooks)),
        )
        .with_secrets(NativeSecretBackend::new(granted))
        .with_files(NativeFileBackend::new(folders, assets, picker, replies))
    });

    assert_eq!(
        ask_text(&carrier, "timersCheck"),
        "ok:true:true:true:true:true:true"
    );
    assert_eq!(
        ask_text(&carrier, "secretsCheck"),
        "len=98304:denied=true:pub=65:sig=true:ecdh=true:gone=true"
    );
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
        ask_text(&carrier, "filesCheck"),
        "asset=apple-swift-asset:io=from-swift:par6=true:watch=true:picked=swift-scoped-data"
    );
    assert_eq!(ask_text(&carrier, "bgCheck"), "system-relaunch");
    assert!(released_leases.lock().unwrap().contains(&77));
    assert_eq!(
        *bg_calls.lock().unwrap(),
        vec![
            "reg:sync:refresh:bgWake:true".to_owned(),
            "req:sync".to_owned(),
            "unreg:sync".to_owned(),
        ]
    );

    let (tx, rx) = mpsc::channel();
    carrier.ask(
        "lifeCheck",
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
            "Swift beginBackgroundTask did not fire"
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
    on_expire(42);
    let life_ans = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let life_text = Value::from_bytes(life_ans.bytes())
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(life_text, "29000:true:true");
    carrier.close();
    assert!(ended_tasks.lock().unwrap().contains(&42));

    let entry2 = exact_library_session::load_dynamic_entry_named(
        &built.library,
        built.language.entry_symbol(),
    )
    .unwrap();
    let bg_out = run_background_task(
        entry2.open().unwrap(),
        |replies| compose_apple_services(NoNetwork(replies.clone()), replies, None, None),
        None,
        "bgWake",
        &[],
        Duration::from_secs(3),
        None,
    )
    .unwrap();
    assert_eq!(
        Value::from_bytes(bg_out.bytes()).unwrap().as_str(),
        Some("swift-bg-ran")
    );
}
