use base64::Engine;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

// Measure the same script and check the same source in either delivery form.
// The inspector table has its own byte budget.
pub fn expand(html: &str, read: impl Fn(&str) -> String) -> String {
    let mut result = html.to_owned();
    for part in html.split(r#"<script src="/regions/"#).skip(1) {
        let (tag, _) = part.split_once("></script>").unwrap();
        let (hash, _) = tag.split_once(".js\"").unwrap();
        assert!(
            hash.len() == 43
                && hash
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        );
        let body = read(&format!("regions/{hash}.js"));
        let digest = Sha256::digest(body.as_bytes());
        assert_eq!(
            hash,
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
        );
        let sri = base64::engine::general_purpose::STANDARD.encode(digest);
        assert_eq!(tag, format!(r#"{hash}.js" integrity="sha256-{sri}""#));
        if !body.starts_with("document.currentScript.parentElement.exactInspector=") {
            let tag = format!(r#"<script src="/regions/{tag}></script>"#);
            result = result.replace(&tag, &format!("<script>{body}</script>"));
        }
    }
    result
}

pub fn document(root: &Path, file: &str) -> String {
    expand(&fs::read_to_string(root.join(file)).unwrap(), |asset| {
        fs::read_to_string(root.join(asset)).unwrap()
    })
}
