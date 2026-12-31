use exact_apple_tool::{build, root, Result};

fn main() -> Result<()> {
    let out = root().join("target/tvos");
    std::fs::create_dir_all(&out)?;
    std::fs::write(
        out.join("WorldSession.h"),
        build::world_session_header("exact_session_"),
    )?;
    let (object, _) = build::build_target_world_archive_with_options(
        &root().join("apps/chronobounce"),
        &build::GivenToSurfaces::default(),
        "aarch64-apple-tvos-sim",
        &out,
        false,
        false,
    )?
    .expect("ChronoBounce declares a world");
    std::fs::copy(object, out.join("game.o"))?;
    Ok(())
}
