//! The release plan and the inputs a request cannot recover from its published documents
//! (LLP 1153.004 §10). Route policies and browser-only reads are derived again at load.
use super::*;
use crate::{build_record, diagnostic, Build};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Write};

const VERSION: &str = concat!("exact-request-2/", env!("CARGO_PKG_VERSION"));

/// Publish a release with a private request server beside the output directory.
/// Pass the returned `result.request_server.sha256` to [`load_public`] through trusted
/// deployment configuration. Only the contents of `options.out` may be served.
pub fn build_public(
    options: &Build,
    recording: Option<&build_record::Recording<'_>>,
    sources: &[&str],
) -> exact_op::Envelope {
    if options.development || options.fragment.is_some() {
        return crate::usage("Use --request-server with a standalone web release");
    }
    if options.app.to_str().is_none() || options.out.to_str().is_none() {
        return crate::usage(
            "Use UTF-8 paths for the app and output directories with --request-server",
        );
    }
    let mut census = Census::default();
    census.prepare_requests = Some(Preparation::for_export(sources));
    crate::build_for(
        options,
        recording,
        crate::ColdEntries::Automatic,
        crate::drawing::Transport::Worker,
        crate::Measure::RawOnly,
        &mut census,
    )
}

pub(super) fn names(sources: &[&str]) -> BTreeSet<String> {
    sources.iter().map(|name| name.to_string()).collect()
}

#[derive(Serialize, Deserialize)]
pub(super) struct Pages {
    pub routes: Vec<(String, String)>,
    pub shells: BTreeSet<String>,
    pub client_shell: bool,
    pub turn_candidate: bool,
    pub control_mode_css: Vec<((String, usize), String)>,
    pub control_sides: projection::styles::Sides,
    pub title: String,
    pub app_head: String,
    pub fonts: String,
    pub viewport: String,
    pub openers: native_route::Openers,
    pub keys: BTreeMap<String, crate::tab_keys::Selection>,
}

impl Pages {
    pub(super) fn new(
        shared: &route_documents::Shared,
        openers: native_route::Openers,
        keys: BTreeMap<String, crate::tab_keys::Selection>,
    ) -> Result<Self, Box<Diagnostic>> {
        Ok(Self {
            routes: shared.routes.to_vec(),
            shells: shared.shells.clone(),
            client_shell: shared.client_shell,
            turn_candidate: shared.turn_candidate,
            control_mode_css: shared.control_mode_css.clone().into_iter().collect(),
            control_sides: shared.control_sides,
            title: shared.title.into(),
            app_head: shared.app_head.into(),
            fonts: shared.fonts.into(),
            viewport: shared.viewport_meta.clone()?,
            openers,
            keys,
        })
    }
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Archive {
    version: String,
    files: BTreeMap<String, String>,
    plan: String,
    public: BTreeSet<String>,
    pages: Pages,
    options: crate::routes::codec::Options,
    app_module: crate::app_data::esm::AppModule,
    #[serde(default, skip_serializing_if = "is_default")]
    modules: crate::modules::Modules,
    #[serde(default, skip_serializing_if = "is_default")]
    motion: crate::motion::Motion,
    #[serde(default, skip_serializing_if = "is_default")]
    media: crate::media::Media,
    #[serde(skip_serializing_if = "Option::is_none")]
    kept_pictures: Option<crate::kept_pictures::KeptPictures>,
    #[serde(skip_serializing_if = "Option::is_none")]
    viewport: Option<crate::viewport_pointer::Published>,
    scheme_cookie: Option<crate::commands::SchemeCookie>,
    show_shortcuts: bool,
    fonts: bool,
    icons: BTreeSet<String>,
    frame_sizing: crate::preview::FrameSizing,
    asset_urls: BTreeMap<String, String>,
    asset_dims: BTreeMap<String, (u32, u32)>,
    templates: BTreeMap<String, projection::props::artwork::Symbol>,
    data_symbols: bool,
    classes: Vec<(String, String)>,
    control_paint: BTreeMap<usize, String>,
    control_aliases: BTreeMap<usize, usize>,
    scheme: String,
    lang: Option<String>,
    app_id: Option<String>,
    origin: Option<String>,
    shortcuts: Option<crate::shortcuts::Policy>,
    mounted_refs: bool,
    data_regions: bool,
    tx_split: bool,
    release_single_session: bool,
    route_launch: bool,
    mixed: bool,
    keeps_early: bool,
}

impl Server {
    // Source preparation can report a refusal on the individual request. A deployment
    // must discover a mismatched document before it starts serving any of the routes.
    fn check_documents(&self) -> Result<(), String> {
        for route in self.policies.keys() {
            match self.interactive.get(route) {
                Some((Policy::Shell, _)) | Some((Policy::Render(..), Some(_))) => {}
                Some((Policy::Refuse(why), _)) => return Err(why.clone()),
                _ => return Err("Missing request document. Rebuild the publication.".into()),
            }
        }
        Ok(())
    }

    pub(crate) fn archive(
        self,
        census: &Census,
        plan: &[u8],
    ) -> Result<Box<Archive>, Box<Diagnostic>> {
        let facts = (self.recipe.facts)();
        let refuse = |why: &str| {
            diagnostic::unsupported(why, "Serve the published page without --request-server")
        };
        if census.split_regions {
            return Err(refuse(
                "Deferred scalar regions have no reads to answer on a render=request route",
            ));
        }
        let unsupported = [
            (facts.replies.has_streams(), "event streams"),
            (facts.replies.atoms, "text fields with atoms"),
            (facts.replies.reads(), "live Markdown"),
            (census.sdui_document, "server-driven surfaces"),
            (census.worlds.enabled(), "game surfaces"),
            (facts.drawings.enabled(), "drawing surfaces"),
        ];
        for (present, feature) in unsupported {
            if present {
                return Err(refuse(&format!("--request-server cannot export {feature}")));
            }
        }
        if self.policies.is_empty() {
            return Err(refuse("A request server needs a render=request route. It cannot render a render=cached route"));
        }
        self.check_documents().map_err(|why| refuse(&why))?;
        if !self.interactive.values().any(|(_, shell)| shell.is_some()) {
            return Err(refuse(
                "No render=request route can take an answer from the server",
            ));
        }
        Ok(Box::new(Archive {
            version: VERSION.into(),
            files: BTreeMap::new(),
            plan: STANDARD.encode(plan),
            public: census
                .prepare_requests
                .as_ref()
                .expect("request preparation selected")
                .public
                .clone(),
            pages: self.pages,
            options: self.options,
            app_module: facts.app_module,
            modules: census.modules.clone(),
            motion: census.motion.clone(),
            media: census.media.clone(),
            kept_pictures: facts.kept_pictures.map(Arc::unwrap_or_clone),
            viewport: self.pointer.published(),
            scheme_cookie: census.scheme_cookie.clone(),
            show_shortcuts: census.tooltips.show_shortcuts,
            fonts: facts.replies.fonts,
            icons: facts.replies.icons,
            frame_sizing: census.frame_sizing.clone(),
            asset_urls: Arc::unwrap_or_clone(self.asset_urls),
            asset_dims: Arc::unwrap_or_clone(self.asset_dims),
            templates: Arc::unwrap_or_clone(self.templates),
            data_symbols: self.data_symbols,
            classes: census
                .css_sheet
                .classes()
                .map(|(name, css)| (name, css.to_string()))
                .collect(),
            control_paint: self.control_paint,
            control_aliases: self.control_aliases,
            scheme: self.scheme.into(),
            lang: self.lang,
            app_id: census.app_id.clone(),
            origin: census.webpage_origin.clone(),
            shortcuts: census.shortcuts.clone(),
            mounted_refs: census.mounted_refs,
            data_regions: census.data_regions,
            tx_split: census.tx_split,
            release_single_session: facts.release_single_session,
            route_launch: census.route_launch,
            mixed: census.mixed,
            keeps_early: census.keeps_early,
        }))
    }
}

pub(crate) struct Staged {
    file: tempfile::TempPath,
    path: String,
    sha256: String,
}

impl Staged {
    pub(crate) fn publish(mut self, outcome: &mut exact_op::Outcome) {
        self.file.disable_cleanup(true);
        outcome.text += &format!(
            "\nPrivate request server {}\nSHA-256 {}",
            self.path, self.sha256
        );
        outcome.result["request_server"] = json!({"path": self.path, "sha256": self.sha256});
    }
}

impl Archive {
    pub(crate) fn stage(
        mut self: Box<Self>,
        parent: &Path,
        files: &BTreeMap<String, String>,
    ) -> Result<Staged, Box<Diagnostic>> {
        self.files.clone_from(files);
        let write = || -> io::Result<_> {
            let bytes = serde_json::to_vec(&self)?;
            // Each build owns its file until the site is published. Identical releases can overlap.
            let mut temp = tempfile::Builder::new()
                .prefix("exact-request-")
                .suffix(".json")
                .tempfile_in(parent)?;
            let path = temp
                .path()
                .to_str()
                .ok_or_else(|| io::Error::other("the private file path is not UTF-8"))?
                .to_owned();
            temp.write_all(&bytes)?;
            Ok(Staged {
                file: temp.into_temp_path(),
                path,
                sha256: digest(&bytes),
            })
        };
        write().map_err(|e| {
            diagnostic::refusal(
                diagnostic::IO,
                format!("Cannot write the private request server: {e}"),
                "Choose a UTF-8 output path with a writable parent",
            )
            .into()
        })
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Open a release without application sources. Pin `sha256` independently from the two
/// artifacts. The host may answer a subset of the sources named at build time.
pub fn load_public(
    directory: &Path,
    private: &Path,
    sha256: &str,
    sources: &[&str],
) -> Result<Server, String> {
    load(directory, private, sha256, sources, None)
}

/// Like [load_public], with the serving origin from trusted deployment configuration.
/// Never derive the origin from request headers.
pub fn load_public_at(
    directory: &Path,
    private: &Path,
    sha256: &str,
    sources: &[&str],
    origin: &str,
) -> Result<Server, String> {
    let origin = serving_origin(origin).ok_or(ORIGIN_USAGE)?;
    load(directory, private, sha256, sources, Some(origin))
}

fn load(
    directory: &Path,
    private: &Path,
    sha256: &str,
    sources: &[&str],
    origin: Option<String>,
) -> Result<Server, String> {
    let bytes =
        fs::read(private).map_err(|e| format!("Cannot read the private request server: {e}"))?;
    if digest(&bytes) != sha256 {
        return Err(
            "The private request server changed. Restore the file with the build's SHA-256.".into(),
        );
    }
    let archive: Archive = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid request server. Rebuild it with this version of Exact.")?;
    if archive.version != VERSION {
        return Err(
            "The request server belongs to another version of Exact. Rebuild it with this version."
                .into(),
        );
    }
    let public = names(sources);
    if let Some(name) = public.difference(&archive.public).next() {
        return Err(format!(
            "The build did not allow {name}() as a public source. Remove it from the host's list."
        ));
    }
    let files = publication(directory, archive.files)?;
    let bytes = STANDARD
        .decode(archive.plan)
        .map_err(|_| "Invalid request plan encoding")?;
    let raw = exact_plan::Plan::decode(&bytes).map_err(|e| format!("Invalid request plan: {e}"))?;
    let cache = crate::plan::RouterCache::default();
    let mut plan = Plan::new(&raw);
    plan.router_cache = Some(&cache);
    let mut census = Census::default();
    census.prepare_requests = Some(Box::new(Preparation {
        public,
        origin,
        export: false,
    }));
    census.title = archive.pages.title.clone();
    census.lang = archive.lang;
    census.edit_scheme = match archive.scheme.as_str() {
        "light" => "light",
        "dark" => "dark",
        "light dark" => "light dark",
        _ => return Err("Invalid color scheme in the request server".into()),
    };
    census.modules = archive.modules;
    census.motion = archive.motion;
    census.media = archive.media;
    census.pointer = archive
        .viewport
        .map(|s| s.sheet())
        .transpose()?
        .unwrap_or_default();
    census.scheme_cookie = archive.scheme_cookie;
    census.tooltips.show_shortcuts = archive.show_shortcuts;
    census.frame_sizing = archive.frame_sizing;
    census.app_id = archive.app_id;
    census.webpage_origin = archive.origin;
    census.control_paint = archive.control_paint;
    census.control_aliases = archive.control_aliases;
    census.shortcuts = archive.shortcuts;
    census.mounted_refs = archive.mounted_refs;
    census.data_regions = archive.data_regions;
    census.tx_split = archive.tx_split;
    census.route_launch = archive.route_launch;
    census.mixed = archive.mixed;
    census.keeps_early = archive.keeps_early;
    let classes: Vec<_> = archive
        .classes
        .into_iter()
        .map(|(name, css)| (name, css.into()))
        .collect();
    census.css_sheet = crate::css_sheet::Sheet::of(&classes);
    plan.facts.app_id = census.app_id.clone();
    plan.facts.modules = census.modules.clone();
    plan.facts.app_module = archive.app_module;
    plan.facts.kept_pictures = archive.kept_pictures.map(Arc::new);
    plan.facts.replies.fonts = archive.fonts;
    plan.facts.replies.icons = archive.icons;
    plan.facts.motion = census.motion.clone();
    plan.facts.media = census.media.clone();
    plan.facts.route_options = archive.options;
    plan.facts.asset_urls = archive.asset_urls.into();
    plan.facts.asset_dims = archive.asset_dims.into();
    plan.facts.templates = archive.templates.into();
    plan.facts.data_symbols = archive.data_symbols;
    plan.facts.shortcuts = census.shortcuts.clone();
    plan.facts.mounted_refs = census.mounted_refs;
    plan.facts.release_single_session = archive.release_single_session;
    let server =
        Server::from_pages(&plan, &census, archive.pages, &files).map_err(|d| d.message)?;
    server.check_documents()?;
    Ok(server)
}

/// Read names from the directory. No path in the private file is opened.
fn publication(
    directory: &Path,
    mut expected: BTreeMap<String, String>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![(directory.to_owned(), String::new())];
    let read = |e: io::Error| format!("Cannot read the publication: {e}");
    while let Some((dir, prefix)) = dirs.pop() {
        for entry in fs::read_dir(dir).map_err(read)? {
            let entry = entry.map_err(read)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid publication filename")?;
            let name = format!("{prefix}{name}");
            let kind = entry.file_type().map_err(read)?;
            if kind.is_dir() {
                dirs.push((entry.path(), format!("{name}/")));
                continue;
            }
            let Some(hash) = expected.remove(&name).filter(|_| kind.is_file()) else {
                return Err(format!("Unexpected file {name}. Use the publication that belongs to this request server."));
            };
            let actual = if name.ends_with(".html") || name.ends_with(".js") {
                let bytes = fs::read(entry.path()).map_err(read)?;
                let actual = digest(&bytes);
                files.insert(name.clone(), bytes);
                actual
            } else {
                let mut input = fs::File::open(entry.path()).map_err(read)?;
                let mut hash = Sha256::new();
                io::copy(&mut input, &mut hash).map_err(read)?;
                format!("{:x}", hash.finalize())
            };
            if actual != hash {
                return Err(format!("{name} changed or belongs to another publication. Restore the files from this build."));
            }
        }
    }
    if let Some((name, _)) = expected.first_key_value() {
        return Err(format!(
            "The publication is missing {name}. Restore the files from this build."
        ));
    }
    Ok(files)
}
