//! What an upload server does: reads each `.glb` it is given and writes beside it
//! a file with the extension `.model`, the file that the app hands to the world.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use exact_game_glb::{convert, Budget};
    for file in std::env::args().skip(1) {
        let to = std::path::Path::new(&file).with_extension("model");
        if to.as_os_str() == file.as_str() {
            return Err(format!("{file} has the name of its result; fix: rename it").into());
        }
        let upload = std::fs::read(&file)?;
        let model = convert(&upload, &file, 60, &Budget::default()).map_err(|why| why.message)?;
        let bundle = model.bundle().map_err(|why| why.fix())?;
        std::fs::write(to, bundle)?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}
