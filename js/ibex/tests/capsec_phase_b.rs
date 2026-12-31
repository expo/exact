//! End-to-end VM CapSec Phase B integration tests: Gate 1 deploy approval and frozen
//! `globalThis`, Gate 2 binding, Gate 3 live session narrowing without recompilation,
//! per-package method confinement, and coordinated VM + session revocation.

use exact_grants::policy::{
    AppGrantPolicy, ApprovedDeployRecord, ModuleGraphInput, ResolvedPolicy,
};
use exact_grants::{GrantSet, HttpMethod, Operation, Origin};
use exact_js_ibex::capsec::{revoke_all, CapSecResolver, JsHttpTransport};
use exact_service_authority::{BudgetDebit, CapSecSession, DenialReason};
use exact_service_http::{CarrierError, HttpRequest, HttpResponse, HttpTransport};
use ibex_compile::{
    compile_with_resolver, CompileOptions, ModuleFormat, ModuleResolver, PackagePolicy,
    ResolveError, ResolveRequest, ResolvedModule,
};
use ibex_value::Value as JsValue;
use ibex_vm::modules_rt::RuntimeProfile;
use ibex_vm::{Vm, VmConfig};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const POLICY_JSON: &str = r#"{
    "version": 1,
    "app": [
        {
            "cap": "net.fetch",
            "target": { "kind": "origin", "origin": "https://api.example.com" },
            "methods": ["GET", "POST"]
        }
    ],
    "packages": {
        "sdk-a@1.0.0": {
            "allowImporters": ["app"],
            "grants": [
                {
                    "cap": "net.fetch",
                    "target": { "kind": "origin", "origin": "https://api.example.com" },
                    "methods": ["GET"]
                }
            ]
        }
    }
}"#;

fn build_resolved_policy() -> Arc<ResolvedPolicy> {
    let policy = AppGrantPolicy::parse_json(POLICY_JSON).expect("valid policy");
    let mut graph = ModuleGraphInput::default();
    graph
        .packages
        .insert("sdk-a@1.0.0".into(), "sha256-a".into());
    graph
        .edges
        .insert("app".into(), ["sdk-a@1.0.0".into()].into_iter().collect());
    Arc::new(policy.resolve(&graph).expect("resolves cleanly"))
}

struct MockApi;

impl HttpTransport for MockApi {
    fn resolve_ips(&self, _host: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }

    fn send_hop(
        &self,
        req: &HttpRequest,
        _resolved_ip: IpAddr,
        _: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, CarrierError> {
        let body = format!("{}:{}", req.method.as_str(), req.url);
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Box::new(std::io::Cursor::new(body.into_bytes())),
        })
    }
}

impl JsHttpTransport for MockApi {}

struct MapResolver {
    files: HashMap<String, (String, String)>,
}

impl ModuleResolver for MapResolver {
    fn resolve(&mut self, req: ResolveRequest<'_>) -> Result<ResolvedModule, ResolveError> {
        let key = req.specifier;
        if key.starts_with("exact:") {
            return Ok(ResolvedModule {
                id: key.to_string(),
                source: String::new(),
                format: ModuleFormat::VirtualCap,
                side_effects: false,
                package_id: String::new(),
                inject_globals: Vec::new(),
            });
        }
        let Some((pkg, src)) = self.files.get(key) else {
            return Err(ResolveError::new(format!("missing {key}")));
        };
        Ok(ResolvedModule {
            id: key.to_string(),
            source: src.clone(),
            format: ModuleFormat::Esm,
            side_effects: true,
            package_id: pkg.clone(),
            inject_globals: Vec::new(),
        })
    }
}

fn compile_capsec_bundle(policy: &ResolvedPolicy) -> Vec<u8> {
    let mut allowed_imports = HashMap::new();
    for (imp, targets) in policy.allowed_imports() {
        allowed_imports.insert(imp.clone(), targets.iter().cloned().collect::<HashSet<_>>());
    }
    let mut allowed_capabilities = HashMap::new();
    allowed_capabilities.insert(
        "app".to_string(),
        policy
            .policy()
            .app
            .capability_specifiers()
            .into_iter()
            .collect::<HashSet<_>>(),
    );
    for (pkg, cfg) in &policy.policy().packages {
        allowed_capabilities.insert(
            pkg.clone(),
            cfg.grants
                .capability_specifiers()
                .into_iter()
                .collect::<HashSet<_>>(),
        );
    }

    let mut files = HashMap::new();
    files.insert(
        "app.js".into(),
        (
            "app".into(),
            r#"
            import { fetch } from "exact:http";
            import { sdkGet, sdkPost } from "sdk-a";
            export function readApp() { return fetch("https://api.example.com/app", "POST"); }
            export { sdkGet, sdkPost };
            export function checkDeniedApp() {
                try { fetch("https://api.example.com/app"); return "unexpected-ok"; }
                catch (e) { return `${e.code}:${e.reason}:${Object.isFrozen(e)}`; }
            }
            export function checkDeniedSdk() {
                try { sdkGet(); return "unexpected-ok"; }
                catch (e) { return `${e.code}:${e.reason}:${Object.isFrozen(e)}`; }
            }
            "#
            .into(),
        ),
    );
    files.insert(
        "sdk-a".into(),
        (
            "sdk-a@1.0.0".into(),
            r#"
            import { fetch } from "exact:http";
            export function sdkGet() { return fetch("https://api.example.com/sdk"); }
            export function sdkPost() { return fetch("https://api.example.com/sdk", "POST"); }
            "#
            .into(),
        ),
    );

    let mut resolver = MapResolver { files };
    let opts = CompileOptions {
        is_typescript: false,
        filename: "app.js".into(),
        return_module_namespace: true,
        package_policy: Some(PackagePolicy {
            allowed_imports,
            allowed_capabilities,
            default_deny_imports: true,
            default_deny_capabilities: true,
            freeze_cjs_exports: true,
        }),
        ..CompileOptions::default()
    };
    compile_with_resolver("app.js", &mut resolver, &opts).expect("compiles with PackagePolicy")
}

#[test]
fn engine_calls_honor_the_configured_policy_on_each_fresh_evaluation() {
    use exact_js_api::{BytecodeFormat, CompiledModule, EngineConfig, JsEngine};
    use exact_js_ibex::IbexEngine;
    use exact_plan::Value;

    let policy = build_resolved_policy();
    let bytes = compile_capsec_bundle(&policy);
    let approval = ApprovedDeployRecord::from_artifacts(&bytes, &policy);
    let session = CapSecSession::new(policy).with_approval_record(approval);
    let resolver = CapSecResolver::new(session.clone()).with_http(Arc::new(MockApi));
    let mut engine = IbexEngine::new(EngineConfig::default())
        .unwrap()
        .with_runtime_profile(RuntimeProfile::CORE.with(ibex_bc::PROFILE_FETCH));
    engine.set_capability_resolver(resolver);
    let module = CompiledModule {
        name: "app".into(),
        format: BytecodeFormat::Ibex,
        bytes,
    };
    let first = engine
        .call_stateless(&module, "readApp", &[], None)
        .unwrap();
    assert_eq!(
        Value::from_bytes(&first.value_bytes).unwrap().as_str(),
        Some("POST:https://api.example.com/app")
    );

    session.set_session_grant(GrantSet::none()).unwrap();
    let denied = engine
        .call_stateless(&module, "checkDeniedApp", &[], None)
        .unwrap();
    assert_eq!(
        Value::from_bytes(&denied.value_bytes).unwrap().as_str(),
        Some("CAP_DENIED:outside_grant:true")
    );
    assert_eq!(engine.template_captures(), 0);
}

#[test]
fn three_gate_lifecycle_live_http_narrowing_and_coordinated_revocation() {
    let policy = build_resolved_policy();
    let ibc = compile_capsec_bundle(&policy);
    let approval = ApprovedDeployRecord::from_artifacts(&ibc, &policy);

    let fetch_profile = RuntimeProfile::CORE.with(ibex_bc::PROFILE_FETCH);

    // Seeded Gate 1 refusal: tampered .ibc bytes fail before any bytecode executes.
    {
        let mut bad_ibc = ibc.clone();
        let last = bad_ibc.len() - 1;
        bad_ibc[last] ^= 0xff;
        let session = CapSecSession::new(policy.clone()).with_approval_record(approval.clone());
        let mut vm = Vm::new(VmConfig::default()).unwrap();
        vm.set_runtime_profile(fetch_profile);
        vm.set_cap_resolver(Box::new(CapSecResolver::new(session)));
        assert!(
            vm.load_module_id(bad_ibc).is_err(),
            "tampered .ibc must fail Gate 1 approval check"
        );
    }

    // Seeded Gate 1 refusal: multi-package bundle without frozen globalThis fails closed.
    {
        let session = CapSecSession::new(policy.clone()).with_approval_record(approval.clone());
        let mut vm = Vm::new(VmConfig::default()).unwrap();
        vm.set_runtime_profile(fetch_profile);
        vm.set_cap_resolver(Box::new(CapSecResolver::new(session)));
        assert!(
            vm.load_module_id(ibc.clone()).is_err(),
            "multi-package bundle without frozen globalThis must fail closed"
        );
    }

    // Gate 1 loads even when session_grant is already narrowed to empty `{}` (zero-recompile).
    let session = CapSecSession::new(policy.clone()).with_approval_record(approval);
    session.set_session_grant(GrantSet::none()).unwrap();

    let mut vm = Vm::new(VmConfig::default()).unwrap();
    vm.set_runtime_profile(fetch_profile);
    vm.lockdown_intrinsics_with_options(true);
    vm.set_cap_resolver(Box::new(
        CapSecResolver::new(session.clone()).with_http(Arc::new(MockApi)),
    ));
    let ns = vm
        .run_module(ibc)
        .expect("Gate 1 + Gate 2 bind cleanly even while session is narrowed");
    let ns_root = vm.push_root(ns);

    let export_fn = |vm: &mut Vm, name: &str| {
        let atom = vm.roots.atoms.intern(name);
        let ns_live = vm.root_at(ns_root);
        ibex_vm::object::get_prop_result(vm, ns_live, atom, None).unwrap()
    };

    // Gate 3: while narrowed to empty `{}`, already-bound closures fail with frozen CAP_DENIED.
    let check_app = export_fn(&mut vm, "checkDeniedApp");
    let check_app_root = vm.push_root(check_app);
    let check_sdk = export_fn(&mut vm, "checkDeniedSdk");
    let check_sdk_root = vm.push_root(check_sdk);
    let app_res = vm
        .call_value(vm.root_at(check_app_root), JsValue::UNDEFINED, &[])
        .unwrap();
    let app_str =
        unsafe { ibex_vm::string::heap_string_to_rust(&vm.heap, app_res.as_ptr().unwrap()) };
    let sdk_res = vm
        .call_value(vm.root_at(check_sdk_root), JsValue::UNDEFINED, &[])
        .unwrap();
    let sdk_str =
        unsafe { ibex_vm::string::heap_string_to_rust(&vm.heap, sdk_res.as_ptr().unwrap()) };
    assert_eq!(app_str, "CAP_DENIED:outside_grant:true");
    assert_eq!(sdk_str, "CAP_DENIED:outside_grant:true");

    // Restore session grant to full app ceiling: already-bound closures succeed with zero recompile.
    session
        .set_session_grant(policy.policy().app.clone())
        .unwrap();
    let read_app = export_fn(&mut vm, "readApp");
    let read_app_root = vm.push_root(read_app);
    let sdk_get = export_fn(&mut vm, "sdkGet");
    let sdk_get_root = vm.push_root(sdk_get);
    let sdk_post = export_fn(&mut vm, "sdkPost");
    let sdk_post_root = vm.push_root(sdk_post);

    let v_app = vm
        .call_value(vm.root_at(read_app_root), JsValue::UNDEFINED, &[])
        .unwrap();
    let v_app_str =
        unsafe { ibex_vm::string::heap_string_to_rust(&vm.heap, v_app.as_ptr().unwrap()) };
    let v_sdk = vm
        .call_value(vm.root_at(sdk_get_root), JsValue::UNDEFINED, &[])
        .unwrap();
    let v_sdk_str =
        unsafe { ibex_vm::string::heap_string_to_rust(&vm.heap, v_sdk.as_ptr().unwrap()) };
    assert_eq!(v_app_str, "POST:https://api.example.com/app");
    assert_eq!(v_sdk_str, "GET:https://api.example.com/sdk");
    // Disallowed method (POST for sdk-a, which only holds GET) fails closed at Gate 3.
    assert!(vm
        .call_value(vm.root_at(sdk_post_root), JsValue::UNDEFINED, &[])
        .is_err());

    // Coordinated revocation advances LiveSessionState + Vm::revoke_all_caps + transport teardown.
    let torn_down = Arc::new(AtomicBool::new(false));
    let td_clone = torn_down.clone();
    let report = revoke_all(&session, &mut vm, move || {
        td_clone.store(true, Ordering::SeqCst);
    });
    assert!(torn_down.load(Ordering::SeqCst));
    assert!(report.session_epoch >= 2);
    // Previously minted HostCap closures now fail at the VM CapTable epoch check.
    assert!(vm
        .call_value(vm.root_at(read_app_root), JsValue::UNDEFINED, &[])
        .is_err());
    // Direct carrier authorization also refuses with Revoked.
    let rev_err = session
        .authorize_op(
            "app",
            &Operation::FetchMethod {
                origin: Origin::new("https", "api.example.com", 443),
                method: HttpMethod::Get,
            },
            BudgetDebit::one_call(),
        )
        .err()
        .expect("revoked session refuses");
    assert_eq!(rev_err.reason, DenialReason::Revoked);
}
