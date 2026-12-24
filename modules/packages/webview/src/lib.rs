//! `@exact/webview`: Partitioned embedded browser hosting enforcing
//! `1172.008.000/webview-partition-identity` (LLP 1172.008.000 §3.1, LLP 1172.017 E11).
//!
//! Persistent partitions carry stable `(app_id, partition_id)` identity checked by
//! exact app-handle equality plus `webview.partition.attach` / `webview.partition.admin`
//! grants. Live WebView handles stay `(session_id, generation, view_id)`-scoped;
//! ephemeral partitions are session-owned and refuse all disk administration.
//! Embedded painted views on Windows and Linux remain declared refusals gated on
//! LLP 1185.003 E1.
#![forbid(unsafe_code)]

pub mod artifact_jail;

#[cfg(test)]
mod adapter_tests;
pub mod native;
#[cfg(test)]
mod tests;

use exact_module_door::SessionGrants;
use exact_module_doubles::{L1Reducer, ReducerEffect, ReducerInput, ReducerState, StepEnv};
use exact_module_schema::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const PACKAGE_ID: &str = "@exact/webview";

/// Implementation files of each native slice, relative to the package directory and
/// declared in the slice's `AdapterSources`. Both slices of a target share its profile
/// helpers, so a standalone build of either slice compiles them.
pub const ANDROID_EMBED_SOURCES: [&str; 2] = [
    "android/ExactWebView.kt",
    "android/ExactWebViewProfileHelpers.kt",
];
pub const ANDROID_PARTITIONED_SOURCES: [&str; 2] = [
    "android/ExactWebViewPartitioned.kt",
    "android/ExactWebViewProfileHelpers.kt",
];
pub const IOS_EMBED_SOURCES: [&str; 3] = [
    "swift/ExactWebView.swift",
    "swift/ExactWebViewEmbed.swift",
    "swift/ExactWebViewProfileHelpers.swift",
];
pub const IOS_PARTITIONED_SOURCES: [&str; 2] = [
    "swift/ExactWebViewPartitioned.swift",
    "swift/ExactWebViewProfileHelpers.swift",
];

fn adapter_sources(target: Target, paths: &[&str]) -> BundleContribution {
    BundleContribution::AdapterSources {
        target,
        paths: paths.iter().map(|p| (*p).into()).collect(),
    }
}
pub const GRANT_ATTACH: &str = "webview.partition.attach";
pub const GRANT_ADMIN: &str = "webview.partition.admin";

/// Declared refusal of the `partitioned` slice on Web (LLP 1209.003 D1 row 8,
/// LLP 1172.008.000 §3.1). The `embed` slice stays supported there.
pub const WEB_PARTITIONED_REFUSAL: &str = "Web sandboxed iframes expose no persistent storage partitions or partition administration (LLP 1209.003 D1).";

/// Stable persistent partition identity surviving relaunch (LLP 1172.008.000 §3.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PartitionKey {
    pub app_id: String,
    pub partition_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartitionKind {
    Persistent(PartitionKey),
    Ephemeral { session_id: u64, ephemeral_id: u64 },
}

/// Session- and generation-scoped live WebView handle (prevents multi-window ID collisions).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WebViewHandle {
    pub session_id: u64,
    pub generation: u64,
    pub view_id: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsolatedMessage {
    pub origin: String,
    pub channel: String,
    pub payload: Json,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewError {
    CrossAppPartitionRefused {
        caller_app: String,
        target_app: String,
    },
    GrantDenied(&'static str),
    EphemeralAdminRefused,
    InvalidIdentifier(String),
    UnknownHandle(WebViewHandle),
    MessageOriginRefused {
        expected: String,
        actual: String,
    },
    NavigationBlocked(String),
    DeclaredRefusal(String),
    Destroyed,
    Io(String),
}

impl From<std::io::Error> for WebViewError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

fn validate_segment(label: &str, value: &str) -> Result<(), WebViewError> {
    if value.is_empty()
        || value.len() > 128
        || value.starts_with('.')
        || value.ends_with('.')
        || value.contains("..")
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(WebViewError::InvalidIdentifier(format!(
            "invalid {label}: {value:?}"
        )));
    }
    Ok(())
}

/// On-disk persistent partition store scoped strictly by `(app_id, partition_id)`.
/// Cross-session administration works across launches without any mounted WebView.
pub struct PartitionStore {
    root: PathBuf,
}

impl PartitionStore {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    fn authorize(
        caller_app: &str,
        target_app: &str,
        grants: &SessionGrants,
        capability: &'static str,
    ) -> Result<(), WebViewError> {
        if caller_app != target_app {
            return Err(WebViewError::CrossAppPartitionRefused {
                caller_app: caller_app.into(),
                target_app: target_app.into(),
            });
        }
        if !grants.capabilities.contains(capability) {
            return Err(WebViewError::GrantDenied(capability));
        }
        Ok(())
    }

    fn partition_dir(&self, key: &PartitionKey) -> Result<PathBuf, WebViewError> {
        validate_segment("app_id", &key.app_id)?;
        validate_segment("partition_id", &key.partition_id)?;
        Ok(self.root.join(&key.app_id).join(&key.partition_id))
    }

    /// Ensures the persistent partition directory exists for `(app_id, partition_id)`.
    /// Requires exact app-handle equality AND `webview.partition.attach`.
    pub fn ensure_persistent_for_attach(
        &self,
        caller_app: &str,
        grants: &SessionGrants,
        key: &PartitionKey,
    ) -> Result<PathBuf, WebViewError> {
        Self::authorize(caller_app, &key.app_id, grants, GRANT_ATTACH)?;
        let dir = self.partition_dir(key)?;
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Lists persistent partition IDs on disk for `target_app`.
    /// Requires exact app-handle equality AND `webview.partition.admin`.
    pub fn list_partitions(
        &self,
        caller_app: &str,
        grants: &SessionGrants,
        target_app: &str,
    ) -> Result<Vec<String>, WebViewError> {
        Self::authorize(caller_app, target_app, grants, GRANT_ADMIN)?;
        validate_segment("app_id", target_app)?;
        let app_dir = self.root.join(target_app);
        if !app_dir.exists() {
            return Ok(vec![]);
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&app_dir)? {
            let entry = entry?;
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                if let Some(name) = entry.file_name().to_str() {
                    names.push(name.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }

    fn admin_dir(
        &self,
        caller_app: &str,
        grants: &SessionGrants,
        partition: &PartitionKind,
    ) -> Result<PathBuf, WebViewError> {
        let key = match partition {
            PartitionKind::Persistent(k) => k,
            PartitionKind::Ephemeral { .. } => return Err(WebViewError::EphemeralAdminRefused),
        };
        Self::authorize(caller_app, &key.app_id, grants, GRANT_ADMIN)?;
        self.partition_dir(key)
    }

    /// Clears stored site data inside a persistent partition (keeping the partition itself).
    /// Refuses ephemeral partitions, cross-app callers, and missing `webview.partition.admin`.
    pub fn clear_partition_data(
        &self,
        caller_app: &str,
        grants: &SessionGrants,
        partition: &PartitionKind,
    ) -> Result<(), WebViewError> {
        let dir = self.admin_dir(caller_app, grants, partition)?;
        if dir.exists() {
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                } else {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        Ok(())
    }

    /// Deletes a persistent partition directory on disk.
    /// Refuses ephemeral partitions, cross-app callers, and missing `webview.partition.admin`.
    pub fn delete_partition(
        &self,
        caller_app: &str,
        grants: &SessionGrants,
        partition: &PartitionKind,
    ) -> Result<(), WebViewError> {
        let dir = self.admin_dir(caller_app, grants, partition)?;
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        Ok(())
    }
}

struct LiveWebView {
    partition: PartitionKind,
    current_origin: String,
    inbox: Vec<IsolatedMessage>,
}

/// Session-scoped WebView host owning live `(session_id, generation, view_id)` instances
/// and ephemeral partitions destroyed cleanly on `destroy()`.
pub struct WebViewSession {
    app_id: String,
    session_id: u64,
    generation: u64,
    destroyed: bool,
    next_view_id: u64,
    next_ephemeral_id: u64,
    views: BTreeMap<WebViewHandle, LiveWebView>,
}

impl WebViewSession {
    pub fn new(app_id: impl Into<String>, session_id: u64, generation: u64) -> Self {
        Self {
            app_id: app_id.into(),
            session_id,
            generation,
            destroyed: false,
            next_view_id: 0,
            next_ephemeral_id: 0,
            views: BTreeMap::new(),
        }
    }

    fn check_live(&self) -> Result<(), WebViewError> {
        if self.destroyed {
            Err(WebViewError::Destroyed)
        } else {
            Ok(())
        }
    }

    /// Creates a live WebView attached to a persistent `(app_id, partition_id)` partition.
    pub fn attach_persistent(
        &mut self,
        store: &PartitionStore,
        grants: &SessionGrants,
        key: PartitionKey,
        initial_origin: &str,
    ) -> Result<WebViewHandle, WebViewError> {
        self.check_live()?;
        store.ensure_persistent_for_attach(&self.app_id, grants, &key)?;
        Ok(self.mount(PartitionKind::Persistent(key), initial_origin))
    }

    /// Creates a live WebView with a session-owned ephemeral partition.
    pub fn create_ephemeral(
        &mut self,
        initial_origin: &str,
    ) -> Result<(WebViewHandle, PartitionKind), WebViewError> {
        self.check_live()?;
        self.next_ephemeral_id += 1;
        let partition = PartitionKind::Ephemeral {
            session_id: self.session_id,
            ephemeral_id: self.next_ephemeral_id,
        };
        Ok((self.mount(partition.clone(), initial_origin), partition))
    }

    fn mount(&mut self, partition: PartitionKind, initial_origin: &str) -> WebViewHandle {
        self.next_view_id += 1;
        let handle = WebViewHandle {
            session_id: self.session_id,
            generation: self.generation,
            view_id: self.next_view_id,
        };
        self.views.insert(
            handle,
            LiveWebView {
                partition,
                current_origin: initial_origin.into(),
                inbox: Vec::new(),
            },
        );
        handle
    }

    fn view_mut(&mut self, handle: WebViewHandle) -> Result<&mut LiveWebView, WebViewError> {
        self.views
            .get_mut(&handle)
            .ok_or(WebViewError::UnknownHandle(handle))
    }

    /// Updates the current frame origin after an allowed navigation commits.
    pub fn set_current_origin(
        &mut self,
        handle: WebViewHandle,
        origin: &str,
    ) -> Result<(), WebViewError> {
        let view = self.view_mut(handle)?;
        view.current_origin = origin.into();
        Ok(())
    }

    /// Delivers an isolated-world `postMessage` only when the frame origin matches `expected_origin`.
    pub fn post_isolated_message(
        &mut self,
        handle: WebViewHandle,
        expected_origin: &str,
        channel: &str,
        payload: Json,
    ) -> Result<(), WebViewError> {
        let view = self.view_mut(handle)?;
        if view.current_origin != expected_origin {
            return Err(WebViewError::MessageOriginRefused {
                expected: expected_origin.into(),
                actual: view.current_origin.clone(),
            });
        }
        view.inbox.push(IsolatedMessage {
            origin: expected_origin.into(),
            channel: channel.into(),
            payload,
        });
        Ok(())
    }

    pub fn live_count(&self) -> usize {
        self.views.len()
    }

    pub fn partition_of(&self, handle: WebViewHandle) -> Option<&PartitionKind> {
        self.views.get(&handle).map(|v| &v.partition)
    }

    pub fn messages(&self, handle: WebViewHandle) -> Option<&[IsolatedMessage]> {
        self.views.get(&handle).map(|v| v.inbox.as_slice())
    }

    /// Destroys all live WebView instances and their ephemeral partitions cleanly.
    pub fn destroy(&mut self) {
        self.destroyed = true;
        self.views.clear();
    }
}

fn support(target: Target) -> TargetSupport {
    let binding = match target {
        Target::Ios | Target::Macos => Some("WKWebView"),
        Target::Android => Some("AndroidXWebViewProfileStore"),
        Target::Web => Some("SandboxedIframe"),
        _ => None,
    };
    let reason = match target {
        Target::Windows => {
            Some("Embedded WebView2 cell is gated on LLP 1185.003 E1 DirectComposition settlement.")
        }
        Target::Linux => Some(
            "Embedded WebKitGTK cell is gated on LLP 1185.003 E1 GTK 4 Ink composition settlement.",
        ),
        Target::Tvos => Some("WKWebView is unavailable on tvOS."),
        Target::Web => Some(WEB_PARTITIONED_REFUSAL),
        _ => None,
    };
    let allowed = match target {
        Target::Web => vec!["embed".into()],
        _ => vec![],
    };
    TargetSupport {
        target,
        supported: binding.is_some(),
        binding: binding.map(String::from),
        min_os: None,
        refusal_reason: reason.map(String::from),
        predicates: if allowed.is_empty() {
            vec![]
        } else {
            vec![SupportPredicate {
                field: SLICE_PREDICATE.into(),
                allowed_values: allowed,
            }]
        },
        receipt_class: ReceiptClass::Unattended,
    }
}

fn string(max: u32) -> TypeRef {
    TypeRef::String {
        max_bytes: Some(max),
    }
}

fn field(name: &str, max: u32, doc: &str) -> FieldDecl {
    FieldDecl {
        name: name.into(),
        ty: string(max),
        optional: false,
        doc: doc.into(),
    }
}

fn grant(name: &str) -> GrantSpec {
    GrantSpec::Capability { name: name.into() }
}

pub fn schema() -> ModuleSchema {
    let list = OperationDecl {
        name: "listPartitions".into(),
        slice: "partitioned".into(),
        affinity: ExecutionAffinity::Pool,
        sync_from_owner: false,
        args: vec![],
        result: TypeRef::List {
            item: Box::new(TypeRef::Named {
                name: "PartitionSummary".into(),
            }),
            max_len: Some(1024),
        },
        errors: vec!["GrantDenied".into()],
        resources: vec![],
        coordinators: vec![],
        contention: ContentionPolicy::Queue,
        retain_lease_across_callbacks: false,
        callbacks: vec![],
        durable: None,
        grants: vec![grant(GRANT_ADMIN)],
        read_only: false,
        requires_user_activation: false,
        requires_foreground: false,
        doc: "List persistent partitions owned by calling appId on disk.".into(),
    };
    let delete = OperationDecl {
        name: "deletePartition".into(),
        args: vec![field(
            "partitionId",
            128,
            "Persistent partition ID to remove.",
        )],
        result: TypeRef::Unit,
        errors: vec![
            "GrantDenied".into(),
            "EphemeralAdminRefused".into(),
            "PartitionDeleteRefused".into(),
        ],
        resources: vec![ResourceKey::new(PACKAGE_ID, "partition-store")],
        doc: "Delete a persistent partition owned by calling appId.".into(),
        ..list.clone()
    };
    let targets = [
        Target::Ios,
        Target::Macos,
        Target::Android,
        Target::Web,
        Target::Windows,
        Target::Linux,
        Target::Tvos,
    ];
    ModuleSchema {
        package_id: PACKAGE_ID.into(),
        kind: ModuleKind::FirstParty,
        version: "0.1.0".into(),
        doc: "Partitioned embedded WebView with stable (appId, partitionId) persistence and isolated messaging.".into(),
        allowed_profiles: vec![],
        coordinators: vec![],
        shapes: vec![ShapeDecl {
            name: "PartitionSummary".into(),
            fields: vec![field("partitionId", 128, "Stable partition identifier scoped to calling appId.")],
            doc: "Persistent WebView partition summary.".into(),
        }],
        enums: vec![],
        slices: vec![
            SliceDecl {
                name: "embed".into(),
                link_unit: "exact_pkg_webview_embed".into(),
                shared_rust_core: Some("exact-pkg-webview".into()),
                host_services: vec![],
                grants: vec![],
                contributions: vec![
                    BundleContribution::AndroidPermission {
                        name: "android.permission.INTERNET".into(),
                    },
                    adapter_sources(Target::Android, &ANDROID_EMBED_SOURCES),
                    adapter_sources(Target::Ios, &IOS_EMBED_SOURCES),
                ],
                required_config_keys: vec![],
                doc: "Basic embedded WebView surface.".into(),
            },
            SliceDecl {
                name: "partitioned".into(),
                link_unit: "exact_pkg_webview_partitioned".into(),
                shared_rust_core: Some("exact-pkg-webview".into()),
                host_services: vec![],
                grants: vec![
                    grant(GRANT_ATTACH),
                    grant(GRANT_ADMIN),
                ],
                contributions: vec![
                    adapter_sources(Target::Android, &ANDROID_PARTITIONED_SOURCES),
                    adapter_sources(Target::Ios, &IOS_PARTITIONED_SOURCES),
                ],
                required_config_keys: vec![],
                doc: "Persistent (appId, partitionId) storage and cross-session partition admin."
                    .into(),
            },
        ],
        providers: vec![ProviderDecl {
            name: "default".into(),
            default_for_targets: vec![Target::Ios, Target::Macos, Target::Android, Target::Web],
            targets: targets.into_iter().map(support).collect(),
            contributions: vec![],
            required_config_keys: vec![],
        }],
        operations: vec![
            list, delete,
        ],
        published_values: vec![],
        streams: vec![],
        views: vec![ViewDecl {
            name: "WebView".into(),
            slice: "embed".into(),
            props: vec![
                field("src", 4096, "Initial URL to navigate to."),
                FieldDecl {
                    name: "partition".into(),
                    ty: TypeRef::Option {
                        inner: Box::new(string(128)),
                    },
                    optional: true,
                    doc: "Optional persistent partition ID (ephemeral when omitted).".into(),
                },
            ],
            commands: vec![
                ViewCommandDecl {
                    name: "navigate".into(),
                    args: vec![field("url", 4096, "Destination URL.")],
                    replay: ViewReplayPolicy::CoalesceLatest,
                    doc: "Navigate WebView to a URL.".into(),
                },
                ViewCommandDecl {
                    name: "postMessage".into(),
                    args: vec![field("channel", 128, "Isolated-world message channel.")],
                    replay: ViewReplayPolicy::Once,
                    doc: "Send an isolated-world message to the guest frame.".into(),
                },
            ],
            events: vec![ViewEventDecl {
                name: "load".into(),
                payload: string(4096),
                doc: "Fired when navigation commits or finishes loading.".into(),
            }],
            grants: vec![],
            doc: "Embedded native WebView element.".into(),
        }],
        activation_roots: vec![],
    }
}

#[derive(Clone, Default)]
pub struct WebViewReducer;

impl L1Reducer for WebViewReducer {
    fn initial_state(&self) -> ReducerState {
        ReducerState {
            session: json!({ "ephemeral": [] }),
            durable: json!({ "partitions": [] }),
        }
    }

    fn step(
        &self,
        state: &ReducerState,
        input: &ReducerInput,
        env: &StepEnv,
    ) -> (ReducerState, Vec<ReducerEffect>) {
        let mut next = state.clone();
        let ReducerInput::Call {
            request_id,
            operation,
            args,
        } = input
        else {
            return (next, vec![]);
        };
        let result = match operation.as_str() {
            _ if env.target == Target::Web => Err(WEB_PARTITIONED_REFUSAL.into()),
            "listPartitions" => Ok(partition_list(
                next.durable["partitions"].as_array().into_iter().flatten(),
            )),
            "deletePartition" => {
                let id = partition_arg(args);
                if let Some(arr) = next.durable["partitions"].as_array_mut() {
                    arr.retain(|v| v.as_str() != Some(id));
                }
                Ok(Json::Null)
            }
            _ => return (next, vec![]),
        };
        (
            next,
            vec![ReducerEffect::Reply {
                request_id: *request_id,
                result,
            }],
        )
    }
}

fn partition_list(ids: impl IntoIterator<Item = impl Serialize>) -> Json {
    Json::Array(
        ids.into_iter()
            .map(|id| json!({ "partitionId": id }))
            .collect(),
    )
}
fn partition_arg(args: &BTreeMap<String, Json>) -> &str {
    args.get("partitionId").and_then(Json::as_str).unwrap_or("")
}
