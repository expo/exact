use super::*;
use resvg::tiny_skia::Color;
use serde_json::json;

fn opaque(size: u32) -> Pixmap {
    let mut image = Pixmap::new(size, size).unwrap();
    image.fill(Color::BLACK);
    image
}

fn assert_rejected(image: Pixmap, mut icon: Value) {
    let app = tempfile::tempdir().unwrap();
    image.save_png(app.path().join("alt.png")).unwrap();
    icon["src"] = "alt.png".into();
    let manifest = json!({"alternate_icons":[{"name":"Alt","icons":[icon]}]});
    let Err(error) = catalog(app.path(), &manifest, true) else {
        panic!("invalid alternate icon was selected");
    };
    assert!(
        error.contains("opaque 1024x1024 PNG") && error.contains("Alt"),
        "{error}"
    );
}

#[test]
fn seeded_one_translucent_pixel() {
    let mut image = opaque(1024);
    *image.data_mut().last_mut().unwrap() = 254;
    assert_rejected(image, json!({}));
}

#[test]
fn seeded_dimensions_disagree_with_sizes() {
    assert_rejected(opaque(48), json!({"sizes":"1024x1024"}));
}

#[test]
fn seeded_non_png_type() {
    assert_rejected(opaque(1024), json!({"type":"image/jpeg"}));
}

#[test]
fn seeded_monochrome_among_purposes() {
    assert_rejected(opaque(1024), json!({"purpose":"any monochrome"}));
}

#[test]
fn seeded_names_differ_only_in_case() {
    let app = tempfile::tempdir().unwrap();
    opaque(1024).save_png(app.path().join("alt.png")).unwrap();
    let set = |name: &str| json!({"name":name,"icons":[{"src":"alt.png"}]});
    let manifest = json!({"alternate_icons":[set("Alt"),set("alt")]});
    let Err(error) = catalog(app.path(), &manifest, true) else {
        panic!("duplicate name was accepted");
    };
    assert!(error.contains("unique alternate_icons"), "{error}");
}
