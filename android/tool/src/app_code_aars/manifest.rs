use super::DepArtifact;
use crate::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";
const TOOLS_NS: &str = "http://schemas.android.com/tools";

pub(super) struct MergedManifest {
    pub(super) xml: String,
    pub(super) changed: bool,
    pub(super) keep_classes: BTreeSet<String>,
    pub(super) extra_packages: Vec<String>,
}

#[derive(Clone, Debug)]
struct XmlNode {
    tag: String,
    attrs: BTreeMap<String, String>,
    children: Vec<XmlNode>,
    origin: String,
}

impl XmlNode {
    fn from_roxml(
        node: roxmltree::Node<'_, '_>,
        aar_pkg: &str,
        app_pkg: &str,
        origin: &str,
    ) -> Option<Self> {
        let tag = node.tag_name().name().to_owned();
        let mut attrs = BTreeMap::new();
        let mut tools_node = None;
        for a in node.attributes() {
            let ns = a.namespace();
            let name = a.name();
            if ns == Some(TOOLS_NS) {
                if name == "node" {
                    tools_node = Some(a.value().to_owned());
                }
                continue;
            }
            let key = match ns {
                Some(ANDROID_NS) => format!("android:{name}"),
                Some(other) => format!("{{{other}}}{name}"),
                None => name.to_owned(),
            };
            let mut val = a.value().replace("${applicationId}", app_pkg);
            if key == "android:name"
                && matches!(
                    tag.as_str(),
                    "activity" | "activity-alias" | "service" | "receiver" | "provider"
                )
            {
                val = expand_class_name(&val, aar_pkg);
            }
            attrs.insert(key, val);
        }
        if tools_node.as_deref() == Some("remove") {
            attrs.insert("__tools_node".into(), "remove".into());
        } else if let Some(tn) = tools_node {
            attrs.insert("__tools_node".into(), tn);
        }

        let mut children = Vec::new();
        for ch in node.children().filter(|c| c.is_element()) {
            if let Some(child) = Self::from_roxml(ch, aar_pkg, app_pkg, origin) {
                children.push(child);
            }
        }
        Some(Self {
            tag,
            attrs,
            children,
            origin: origin.to_owned(),
        })
    }

    fn key(&self) -> (String, String) {
        let name = self
            .attrs
            .get("android:name")
            .or_else(|| self.attrs.get("name"))
            .cloned()
            .unwrap_or_default();
        (self.tag.clone(), name)
    }

    fn render(&self, indent: usize, out: &mut String) {
        let pad = " ".repeat(indent);
        out.push_str(&pad);
        out.push('<');
        out.push_str(&self.tag);
        for (k, v) in &self.attrs {
            if k.starts_with("__") {
                continue;
            }
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            out.push_str(&xml_escape(v));
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str(" />\n");
        } else {
            out.push_str(">\n");
            for ch in &self.children {
                ch.render(indent + 4, out);
            }
            out.push_str(&pad);
            out.push_str("</");
            out.push_str(&self.tag);
            out.push_str(">\n");
        }
    }
}

fn expand_class_name(name: &str, aar_pkg: &str) -> String {
    if name.starts_with('.') && !aar_pkg.is_empty() {
        format!("{aar_pkg}{name}")
    } else if !name.contains('.') && !aar_pkg.is_empty() {
        format!("{aar_pkg}.{name}")
    } else {
        name.to_owned()
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn read_manifest_text(path: &Path) -> Result<String> {
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let utf16 = |decode: fn([u8; 2]) -> u16| {
        let (units, tail) = data.as_chunks::<2>();
        let units: Vec<u16> = units.iter().copied().map(decode).collect();
        String::from_utf16(&units).ok().filter(|_| tail.is_empty())
    };
    let text = match data.as_slice() {
        [0xff, 0xfe, ..] | [b'<', 0, ..] => utf16(u16::from_le_bytes),
        [0xfe, 0xff, ..] | [0, b'<', ..] => utf16(u16::from_be_bytes),
        _ => String::from_utf8(data).ok(),
    };
    text.ok_or_else(|| format!("{}: invalid UTF-8/UTF-16 Android manifest.", path.display()))
}

pub(super) fn merge_manifests(
    base_xml: &str,
    artifacts: &[DepArtifact],
    app_pkg: &str,
    api_level: u32,
) -> Result<MergedManifest> {
    let mut root_extras: BTreeMap<(String, String), XmlNode> = BTreeMap::new();
    let mut queries_children: Vec<XmlNode> = Vec::new();
    let mut app_components: BTreeMap<(String, String), XmlNode> = BTreeMap::new();
    let mut app_attrs: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut keep_classes: BTreeSet<String> = BTreeSet::new();
    let mut extra_packages: BTreeSet<String> = BTreeSet::new();

    // Parse existing root permissions / components from `base_xml` to avoid duplicates.
    let mut existing_root_keys: BTreeSet<(String, String)> = BTreeSet::new();
    if let Ok(base_doc) = roxmltree::Document::parse(base_xml) {
        for ch in base_doc
            .root_element()
            .children()
            .filter(|c| c.is_element())
        {
            let tag = ch.tag_name().name();
            if let Some(name) = ch.attribute((ANDROID_NS, "name")) {
                existing_root_keys.insert((tag.to_owned(), name.to_owned()));
            }
        }
    }

    for art in artifacts {
        let Some(manifest_str) = &art.manifest else {
            continue;
        };
        let manifest_path = Path::new(manifest_str);
        let xml_text = read_manifest_text(manifest_path)?;
        let mut opts = roxmltree::ParsingOptions::default();
        opts.allow_dtd = true;
        let doc = roxmltree::Document::parse_with_options(&xml_text, opts)
            .map_err(|e| format!("{} AndroidManifest.xml: {e}", art.coordinate))?;
        let root = doc.root_element();
        if !root.has_tag_name("manifest") {
            bail!(
                "{} AndroidManifest.xml: expected `<manifest>` root element.",
                art.coordinate
            );
        }
        let aar_pkg = root.attribute("package").unwrap_or("").trim();
        if !aar_pkg.is_empty() && art.res_dir.is_some() {
            extra_packages.insert(aar_pkg.to_owned());
        }

        for child in root.children().filter(|c| c.is_element()) {
            let tag = child.tag_name().name();
            match tag {
                "uses-sdk" => {
                    if let Some(min_str) = child.attribute((ANDROID_NS, "minSdkVersion")) {
                        if let Ok(min_api) = min_str.trim().parse::<u32>() {
                            if min_api > api_level {
                                bail!(
                                    "{} requires Android API {min_api}, but this app targets API {api_level}. Raise host.android.minSdkVersion or select a compatible version.",
                                    art.coordinate
                                );
                            }
                        }
                    }
                }
                "uses-permission" | "uses-permission-sdk-23" | "permission" | "uses-feature" => {
                    let Some(node) = XmlNode::from_roxml(child, aar_pkg, app_pkg, &art.coordinate)
                    else {
                        continue;
                    };
                    let key = node.key();
                    if node.attrs.get("__tools_node").map(String::as_str) == Some("remove") {
                        root_extras.remove(&key);
                        continue;
                    }
                    if existing_root_keys.contains(&key) {
                        continue;
                    }
                    merge_root_node(&mut root_extras, key, node)?;
                }
                "queries" => {
                    for qch in child.children().filter(|c| c.is_element()) {
                        if let Some(qnode) =
                            XmlNode::from_roxml(qch, aar_pkg, app_pkg, &art.coordinate)
                        {
                            let mut rendered = String::new();
                            qnode.render(0, &mut rendered);
                            let dup = queries_children.iter().any(|existing| {
                                let mut s = String::new();
                                existing.render(0, &mut s);
                                s == rendered
                            });
                            if !dup {
                                queries_children.push(qnode);
                            }
                        }
                    }
                }
                "application" => {
                    for attr in child.attributes() {
                        if attr.namespace() != Some(ANDROID_NS) {
                            continue;
                        }
                        let aname = attr.name();
                        let aval = attr.value().replace("${applicationId}", app_pkg);
                        match aname {
                            "supportsRtl" => {}
                            "appComponentFactory" => {
                                if let Some((prev_val, prev_orig)) = app_attrs.get(aname) {
                                    if prev_val != &aval {
                                        bail!(
                                            "Android manifest conflict on application android:{aname}: `{prev_val}` ({prev_orig}) vs `{aval}` ({}).",
                                            art.coordinate
                                        );
                                    }
                                } else {
                                    keep_classes.insert(aval.clone());
                                    app_attrs
                                        .insert(aname.to_owned(), (aval, art.coordinate.clone()));
                                }
                            }
                            "name" => {
                                bail!(
                                    "{} declares a custom `<application android:name=\"{aval}\">`, which Exact's Android host cannot merge automatically.",
                                    art.coordinate
                                );
                            }
                            _ => {}
                        }
                    }
                    for comp in child.children().filter(|c| c.is_element()) {
                        let Some(cnode) =
                            XmlNode::from_roxml(comp, aar_pkg, app_pkg, &art.coordinate)
                        else {
                            continue;
                        };
                        merge_application_child(&mut app_components, cnode, &mut keep_classes)?;
                    }
                }
                _ => {}
            }
        }
    }

    let changed = !root_extras.is_empty()
        || !queries_children.is_empty()
        || !app_components.is_empty()
        || !app_attrs.is_empty();
    if !changed {
        return Ok(MergedManifest {
            xml: base_xml.to_owned(),
            changed: false,
            keep_classes,
            extra_packages: extra_packages.into_iter().collect(),
        });
    }

    let mut xml = base_xml.to_owned();
    let mut root_insert = String::new();
    for node in root_extras.values() {
        node.render(4, &mut root_insert);
    }
    if !queries_children.is_empty() {
        root_insert.push_str("    <queries>\n");
        for q in &queries_children {
            q.render(8, &mut root_insert);
        }
        root_insert.push_str("    </queries>\n");
    }
    if !root_insert.is_empty() {
        xml = xml.replacen("<application", &format!("{root_insert}    <application"), 1);
    }
    for (aname, (aval, _)) in &app_attrs {
        let attr_key = format!("android:{aname}=");
        if !xml.contains(&attr_key) {
            xml = xml.replacen(
                "<application",
                &format!("<application android:{aname}=\"{}\"", xml_escape(aval)),
                1,
            );
        }
    }
    if !app_components.is_empty() {
        let mut comp_insert = String::new();
        for node in app_components.values() {
            node.render(8, &mut comp_insert);
        }
        xml = xml.replacen(
            "</application>",
            &format!("{comp_insert}    </application>"),
            1,
        );
    }
    Ok(MergedManifest {
        xml,
        changed: true,
        keep_classes,
        extra_packages: extra_packages.into_iter().collect(),
    })
}

fn merge_root_node(
    map: &mut BTreeMap<(String, String), XmlNode>,
    key: (String, String),
    node: XmlNode,
) -> Result<()> {
    if let Some(existing) = map.get_mut(&key) {
        if key.0 == "uses-feature" {
            // `required="true"` wins over `required="false"`.
            if node.attrs.get("android:required").map(String::as_str) == Some("true") {
                existing
                    .attrs
                    .insert("android:required".into(), "true".into());
            }
            return Ok(());
        }
        if key.0 == "permission" {
            let p1 = existing.attrs.get("android:protectionLevel");
            let p2 = node.attrs.get("android:protectionLevel");
            if p1 != p2 {
                bail!(
                    "Android manifest conflict on `<permission android:name=\"{}\">`: protectionLevel `{:?}` ({}) vs `{:?}` ({}).",
                    key.1,
                    p1,
                    existing.origin,
                    p2,
                    node.origin
                );
            }
        }
        for (k, v) in node.attrs {
            if k.starts_with("__") {
                continue;
            }
            existing.attrs.entry(k).or_insert(v);
        }
        return Ok(());
    }
    map.insert(key, node);
    Ok(())
}

fn merge_application_child(
    map: &mut BTreeMap<(String, String), XmlNode>,
    node: XmlNode,
    keep_classes: &mut BTreeSet<String>,
) -> Result<()> {
    let key = node.key();
    let tn = node.attrs.get("__tools_node").cloned();
    if tn.as_deref() == Some("remove") {
        map.remove(&key);
        return Ok(());
    }

    // Record R8 keep rules for component classes, androidx.startup initializers, and Firebase/MLKit
    // ComponentRegistrars so release R8 builds never strip dynamically-instantiated classes.
    if matches!(
        node.tag.as_str(),
        "activity" | "service" | "receiver" | "provider"
    ) {
        if let Some(cls) = node.attrs.get("android:name") {
            if looks_like_class_name(cls) {
                keep_classes.insert(cls.clone());
            }
        }
    }
    collect_metadata_keep_classes(&node, keep_classes);

    if let Some(existing) = map.get_mut(&key) {
        // Merge attributes: identical values merge; `tools:node="replace"` overwrites; conflicts fail loudly.
        let replace = tn.as_deref() == Some("replace");
        for (k, v) in &node.attrs {
            if k.starts_with("__") {
                continue;
            }
            if let Some(prev) = existing.attrs.get(k) {
                if prev != v && !replace {
                    bail!(
                        "Android manifest conflict on `<{} android:name=\"{}\">` attribute `{k}`: `{prev}` ({}) vs `{v}` ({}).",
                        node.tag,
                        key.1,
                        existing.origin,
                        node.origin
                    );
                }
            }
            existing.attrs.insert(k.clone(), v.clone());
        }
        // Merge children (e.g. `<meta-data>` inside `InitializationProvider` or
        // `ComponentDiscoveryService`, or `<intent-filter>`), honoring `tools:node="remove"`.
        for ch in node.children {
            let ch_tn = ch.attrs.get("__tools_node").cloned();
            let ch_key = ch.key();
            if ch_tn.as_deref() == Some("remove") {
                existing.children.retain(|e| e.key() != ch_key);
                continue;
            }
            let mut ch_rendered = String::new();
            ch.render(0, &mut ch_rendered);
            let exists = existing.children.iter().any(|e| {
                let mut s = String::new();
                e.render(0, &mut s);
                s == ch_rendered
            });
            if !exists {
                if ch.tag == "meta-data" && !ch_key.1.is_empty() {
                    if let Some(pos) = existing.children.iter().position(|e| e.key() == ch_key) {
                        if existing.children[pos].attrs.get("android:value")
                            != ch.attrs.get("android:value")
                        {
                            bail!(
                                "Android manifest conflict on `<meta-data android:name=\"{}\">` inside `{}` ({} vs {}).",
                                ch_key.1,
                                key.1,
                                existing.children[pos].origin,
                                ch.origin
                            );
                        }
                        continue;
                    }
                }
                existing.children.push(ch);
            }
        }
        return Ok(());
    }

    // Strip any `tools:node="remove"` children from a newly-added component.
    let mut clean = node;
    clean
        .children
        .retain(|c| c.attrs.get("__tools_node").map(String::as_str) != Some("remove"));
    map.insert(key, clean);
    Ok(())
}

fn collect_metadata_keep_classes(node: &XmlNode, keep_classes: &mut BTreeSet<String>) {
    for ch in &node.children {
        if ch.tag == "meta-data" {
            let name = ch
                .attrs
                .get("android:name")
                .map(String::as_str)
                .unwrap_or("");
            let value = ch
                .attrs
                .get("android:value")
                .map(String::as_str)
                .unwrap_or("");
            if value == "androidx.startup" && looks_like_class_name(name) {
                keep_classes.insert(name.to_owned());
            } else if let Some(cls) = name.strip_prefix("backend:") {
                if looks_like_class_name(cls) {
                    keep_classes.insert(cls.to_owned());
                }
            } else if value == "com.google.firebase.components.ComponentRegistrar"
                || value == "com.google.mlkit.common.internal.MlKitComponentRegistrar"
            {
                let cls = name.strip_prefix("backend:").unwrap_or(name);
                if looks_like_class_name(cls) {
                    keep_classes.insert(cls.to_owned());
                }
            }
        }
        collect_metadata_keep_classes(ch, keep_classes);
    }
}

pub(super) fn looks_like_class_name(s: &str) -> bool {
    s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'$'))
}

// --- Assets, Services, JNI ---
