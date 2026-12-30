//! Original pictures for native file and HTML transfers and for `writeImage`.
use super::{fs, BindingKind, Path, Plan, PropId};
use std::{collections::BTreeMap, io::Read, sync::Arc};

const MIB: usize = 1024 * 1024;
const MAX_COUNT: usize = 4096;
const MAX_BYTES: usize = 64 * MIB;
const MAX_FILE: usize = 32 * MIB;

/// Outstanding offers retain their original resources across window updates.
#[derive(Clone, Default, Debug)]
pub struct Photos(Arc<Album>);

/// Whether the app calls `writeImage`.
fn copies(plan: &Plan) -> bool {
    use exact_core_plan::clipboard_identity::{PACKAGE_ID, WRITE_IMAGE};
    plan.modules.iter().any(|m| {
        plan.str(m.package).trim_start_matches("local/") == PACKAGE_ID
            && plan.str(m.declared) == WRITE_IMAGE
    })
}

fn transfers(plan: &Plan) -> bool {
    plan.bindings.iter().any(|b| {
        b.kind == BindingKind::Prop
            && matches!(
                PropId::from_wire(b.id),
                Some(PropId::TransferFiles | PropId::TransferPictures)
            )
    })
}

fn requested(plan: &Plan) -> bool {
    copies(plan) || transfers(plan)
}

/// Whether Contract names a file, or one in this folder.
fn named(plan: &Plan, key: &str) -> bool {
    let mut names = plan.strings.iter();
    names.any(|name| {
        let below = name.trim_start_matches("./").strip_prefix(key);
        below.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

pub fn mime(path: &str) -> Option<&'static str> {
    let (_, ext) = path.rsplit_once('.')?;
    if ext.eq_ignore_ascii_case("png") {
        Some("image/png")
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        Some("image/jpeg")
    } else {
        None
    }
}

/// Only `writeImage` takes a WebP.
fn webp(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("webp"))
}

fn valid(path: &str, bytes: &[u8]) -> bool {
    if !path.starts_with("assets/")
        || path.len() > 4096
        || path.contains(['\\', '\0'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return false;
    }
    let input = std::io::Cursor::new(bytes);
    match mime(path) {
        Some("image/png") => png::Decoder::new(input).read_info().is_ok(),
        Some("image/jpeg") => image::ImageReader::with_format(input, image::ImageFormat::Jpeg)
            .into_dimensions()
            .is_ok_and(|(w, h)| w > 0 && h > 0),
        _ => webp(path) && image::codecs::webp::WebPDecoder::new(input).is_ok(),
    }
}

/// Why a drag or a copy cannot carry this file.
fn fault(name: &str, data: &[u8]) -> Result<(), &'static str> {
    if data.len() > MAX_FILE {
        return Err("it is larger than 32 MiB");
    }
    if !valid(name, data) {
        return Err("it is damaged, or not the kind of picture that its name says");
    }
    Ok(())
}

#[derive(Default, Debug)]
struct Album {
    files: BTreeMap<String, Arc<[u8]>>,
    bytes: usize,
    /// What the packager left out, each with its reason. A package does not hold it.
    left: Vec<String>,
}
impl Album {
    fn add(&mut self, name: String, data: &[u8]) -> Result<(), String> {
        fault(&name, data).map_err(|why| format!("Linux cannot drag or copy `{name}`: {why}."))?;
        if self.files.len() >= MAX_COUNT || data.len() > MAX_BYTES - self.bytes {
            return Err("Linux transfer assets exceed 4,096 files or 64 MiB in total".into());
        }
        self.bytes += data.len();
        self.files.insert(name, Arc::from(data));
        Ok(())
    }
    /// Leaves out a file that cannot be carried, unless Contract names it.
    fn collect(&mut self, root: &Path, dir: &Path, plan: &Plan) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let key = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .ok_or("expected a UTF-8 asset name")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if kind.is_dir() {
                self.collect(root, &path, plan)?;
                continue;
            }
            let picture = mime(&key).is_some() || copies(plan) && webp(&key);
            // A link to a folder, or to nothing, can stand for pictures below its name.
            if !picture && !(kind.is_symlink() && !path.is_file()) {
                continue;
            }
            let mut bytes = Vec::new();
            let carried = if kind.is_symlink() {
                Err("it is a symbolic link")
            } else if !kind.is_file() {
                Err("it is not a regular file")
            } else {
                fs::File::open(&path)
                    .and_then(|f| f.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
                    .map_err(|e| format!("{key}: {e}"))?;
                fault(&key, &bytes)
            };
            match carried {
                Ok(()) => self.add(key, &bytes)?,
                Err(why) if named(plan, &key) => {
                    return Err(format!("Linux cannot drag or copy `{key}`: {why}."));
                }
                Err(why) => self
                    .left
                    .push(format!("Linux drags and copies leave out `{key}`: {why}.")),
            }
        }
        Ok(())
    }
}
impl Photos {
    pub fn get(&self, path: &str) -> Option<Arc<[u8]>> {
        self.0.files.get(path).cloned()
    }
    /// The pictures below `assets/` that the package does not hold, each with its reason.
    pub fn left_out(&self) -> &[String] {
        &self.0.left
    }
    pub(super) fn collect(root: &Path, p: &Plan) -> Result<Self, String> {
        if !requested(p) {
            return Ok(Self::default());
        }
        let base = root.canonicalize().map_err(|e| e.to_string())?;
        let dir = base.join("assets");
        let mut album = Album::default();
        match dir.symlink_metadata() {
            Ok(m) if m.is_dir() => album.collect(&base, &dir, p)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("expected a real assets directory for Linux transfers".into()),
        }
        album.left.sort_unstable();
        Ok(Self(Arc::new(album)))
    }
    pub(super) fn check(&self, plan: &Plan) -> Result<(), String> {
        if !self.0.files.is_empty() && !requested(plan) {
            return Err("unexpected Linux transfer photos".into());
        }
        Ok(())
    }
    pub(super) fn index(&self) -> Vec<(String, usize)> {
        self.0
            .files
            .iter()
            .map(|(path, data)| (path.clone(), data.len()))
            .collect()
    }
    pub(super) fn append(&self, bytes: &mut Vec<u8>) {
        for data in self.0.files.values() {
            bytes.extend_from_slice(data)
        }
    }
    pub(super) fn install<'a>(
        &mut self,
        rows: Vec<(String, usize)>,
        mut payload: &'a [u8],
    ) -> Result<&'a [u8], String> {
        let mut album = Album::default();
        for (key, len) in rows {
            if album
                .files
                .last_key_value()
                .is_some_and(|(last, _)| *last >= key)
            {
                return Err("unordered Linux transfer photos".into());
            }
            let (data, tail) = payload
                .split_at_checked(len)
                .ok_or("truncated Linux transfer photo")?;
            album.add(key, data)?;
            payload = tail;
        }
        *self = Self(Arc::new(album));
        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAG: &str = r#"component App:
  view:
    link href="/" draggable=true dataTransfer=DataTransfer(files=["assets/badge.png"], names=["Badge"]):
      text "Badge"
"#;

    #[test]
    fn only_a_picture_that_the_app_names_stops_the_build() {
        let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../modules/packages/clipboard/tests/image");
        let app = tempfile::tempdir().unwrap();
        let app = app.path().canonicalize().unwrap();
        let assets = app.join("assets");
        fs::create_dir(&assets).unwrap();
        for file in ["app.json", "app.contract", "assets/badge.png"] {
            fs::copy(sample.join(file), app.join(file)).unwrap();
        }
        fs::write(assets.join("damaged.png"), b"Tea").unwrap();
        fs::File::create(assets.join("large.png"))
            .and_then(|file| file.set_len(33 << 20))
            .unwrap();
        #[cfg(unix)]
        {
            let link = |to: &str, name: &str| {
                std::os::unix::fs::symlink(sample.join(to), assets.join(name)).unwrap();
            };
            link("assets", "linked");
            link("assets/badge.png", "other.png");
            link("app.json", "notes.txt");
            link("gone", "missing");
        }
        let entry = app.join("app.contract");
        let copy = fs::read_to_string(&entry).unwrap();
        for source in [copy.as_str(), DRAG] {
            let build = |named: &str| {
                fs::write(&entry, source.replace("assets/badge.png", named)).unwrap();
                Photos::collect(&app, &contract::compile_path(&entry).unwrap())
            };
            let held = build("assets/badge.png").unwrap();
            assert_eq!(
                held.0.files.keys().collect::<Vec<_>>(),
                ["assets/badge.png"]
            );
            let left = [
                ("assets/damaged.png", "damaged"),
                ("assets/large.png", "32 MiB"),
                #[cfg(unix)]
                ("assets/linked", "symbolic link"),
                #[cfg(unix)]
                ("assets/missing", "symbolic link"),
                #[cfg(unix)]
                ("assets/other.png", "symbolic link"),
            ];
            assert_eq!(held.left_out().len(), left.len(), "{:?}", held.left_out());
            for (told, (name, why)) in held.left_out().iter().zip(left) {
                assert!(told.contains(&format!("`{name}`")) && told.contains(why));
                for spelled in [name.to_owned(), format!("./{name}")] {
                    let spelled = match name {
                        "assets/linked" | "assets/missing" => format!("{spelled}/badge.png"),
                        _ => spelled,
                    };
                    let refused = build(&spelled).unwrap_err();
                    assert!(refused.contains(&format!("`{name}`")) && refused.contains(why));
                }
            }
        }
    }
}
