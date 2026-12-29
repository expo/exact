//! The grants that a host reads from a Rust data crate before it builds one.
use contract::{data_grants, kept_secret_names};

#[test]
fn a_data_crate_names_its_grants_in_one_literal_of_any_file() {
    let root = std::env::temp_dir().join(format!("contract-data-grants-{}", std::process::id()));
    let grants = |files: &[(&str, &str)]| {
        std::fs::create_dir_all(root.join("data/src")).unwrap();
        std::fs::write(root.join("data/Cargo.toml"), "").unwrap();
        for (name, text) in files {
            std::fs::write(root.join("data/src").join(name), text).unwrap();
        }
        let read = (data_grants(&root), kept_secret_names(&root));
        std::fs::remove_dir_all(&root).unwrap();
        read
    };
    let source = |body: &str| {
        format!("impl DataSource for Account {{\n    fn grants(&self) -> &str {{\n        {body}\n    }}\n}}\n")
    };
    let written = source("\"net.fetch https://example.com\\nsecret.keep token\"");
    assert_eq!(
        grants(&[("lib.rs", "mod account;"), ("account.rs", &written)]),
        (Ok("secret.keep token".into()), vec!["token".into()])
    );
    let files = source("\"fs.write app:/data/notes\\nfs.read app:/cache\\nsecret.keep token\"");
    let served = "secret.keep token\nfs.write app:/data/notes\nfs.read app:/cache";
    assert_eq!(grants(&[("lib.rs", &files)]).0, Ok(served.into()));
    assert_eq!(grants(&[("lib.rs", "")]), (Ok(String::new()), vec![]));
    for refused in [
        vec![("lib.rs", source("GRANTS"))],
        vec![("lib.rs", source("concat!(\"secret.keep \", NAME)"))],
        vec![("lib.rs", source("\"secret.kept token\""))],
        vec![("lib.rs", written.clone()), ("other.rs", written.clone())],
    ] {
        let files: Vec<_> = refused.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let (read, names) = grants(&files);
        assert!(read.is_err() && names.is_empty(), "{files:?}: {read:?}");
    }
    for outside in ["fs.read /etc", "fs.write app:/other", "fs.read home:/notes"] {
        let read = grants(&[("lib.rs", &source(&format!("\"{outside}\"")))]).0;
        assert!(read.unwrap_err().contains(outside));
    }
}
