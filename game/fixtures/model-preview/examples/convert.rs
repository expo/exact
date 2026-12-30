//! What an upload server does: reads each `NAME.glb` it is given and writes
//! `NAME.model`, the file that the app hands to the world.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use exact_game_glb::{convert, Budget};
    for file in std::env::args().skip(1) {
        let upload = std::fs::read(&file)?;
        let model = convert(&upload, &file, 60, &Budget::default()).map_err(|why| why.message)?;
        let bundle = model.bundle().map_err(|why| why.fix())?;
        std::fs::write(file.replace(".glb", ".model"), bundle)?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}
