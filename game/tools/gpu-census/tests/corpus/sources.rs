use super::Module;
use std::collections::BTreeSet;

/// The optional pieces of a module, one a line: text that only the piece adds, then the
/// file that holds that text and any others that write or assemble the piece. A module's
/// own text says which it holds, whichever case or game registered it. The text is as the
/// module has it: comments are gone, and an effect with no steps has its functions renamed.
const PIECES: &str = "\
const LIT_CASCADES | 3d/src/cascade.rs
fn lit_filtered( | 3d/src/shadow.wgsl
fn lit_sun_matrix( | 3d/src/shadow_high.wgsl
fn lit_ign( | 3d/src/shadow_high_core.wgsl 3d/src/shadow_quality.rs
fn lit_local( | 3d/src/clusters.wgsl 3d/src/lamps.rs
fn lit_local_shadow( | 3d/src/local_shadows.wgsl 3d/src/local_shadows.rs
fn lit_pane( | 3d/src/pane.wgsl 3d/src/panes.rs
fn model_material( | 3d/src/model.wgsl 3d/src/model_draw.rs
fn model_texel( | 3d/src/model_sampling.wgsl
let mip_s = | 3d/src/models.rs
fn animated_deform( | 3d/src/animate.wgsl 3d/src/animate_draw.rs
fn socket_row( | 3d/src/sockets.wgsl 3d/src/socket_draw.rs
fn lit_glow( | 3d/src/glow.rs core/src/sampling.rs render-core/src/time.rs
fn lit_ibl_decode( | 3d/src/ibl.wgsl 3d/src/ibl.rs
fn lit_bounce( | 3d/src/bounce.wgsl 3d/src/bounce.rs
const LIT_CLOUD_SHADOW | 3d/src/cloud_shadow.rs render-core/src/time.rs
fn fx_tick( | 3d/src/effects.wgsl 3d/src/effects.rs render-core/src/time.rs
fn fx_bayer( | 3d/src/dither_depth.wgsl
fn fx_translucency( | 3d/src/translucency.wgsl
fn fx_timber( | 3d/src/timber.wgsl
let pat_scale = | 3d/src/patterns/apply.wgsl
struct FxPatternSample | 3d/src/patterns/sample.wgsl 3d/src/patterns/project.wgsl
vec2f(uv.x * 0.95, uv.y * 1.9) | 3d/src/patterns/stone.wgsl
vec2f(uv.x * 1.45, uv.y * 3.8) | 3d/src/patterns/brick.wgsl
vec2f(uv.x * 0.65, uv.y * 3.4) | 3d/src/patterns/planks.wgsl
vec2f(uv.x * 2.2, uv.y * 2.8) | 3d/src/patterns/shingles.wgsl
fx_fbm2(uv * 2.4) | 3d/src/patterns/stucco.wgsl
var nearest_v = | 3d/src/patterns/cobble.wgsl
fx_fbm2(uv * 0.28) | 3d/src/patterns/grass.wgsl
if (pat == 8u) { | 3d/src/patterns/water.wgsl
var post_extra_0 | post/src/lib.rs post/src/steps.rs
fn bloom_extract( | post/src/bloom.wgsl post/src/bloom.rs
fn ao_eval( | post/src/ao.wgsl post/src/ao.rs
fn cs_eval( | post/src/contact_shadows.wgsl post/src/contact_shadows.rs
aerial_hg( | post/src/aerial.wgsl post/src/aerial.rs
fn post_world_at( | post/src/world.wgsl
fn post_world_ray( | post/src/world_ray.wgsl
fn post_world_camera( | post/src/bilateral.wgsl
fn upscale( | post/src/scale.wgsl post/src/scale.rs";

fn pieces(table: &str) -> impl Iterator<Item = (&str, Vec<&str>)> {
    table.lines().map(|line| {
        let (text, files) = line.split_once(" | ").unwrap();
        (text, files.split(' ').collect())
    })
}

/// Paths below game/ that supply the WGSL or assemble the selected pieces.
pub fn paths(m: &Module) -> String {
    let mut paths = BTreeSet::new();
    if m.renderers.contains("pixel-clear") {
        return "render-core/src/pixel.rs".into();
    }
    paths.extend(["render-core/src/shader.rs", "math/src/mix.rs"]);
    for name in &m.renderers {
        match name.as_str() {
            "meshes" => {
                paths.insert("mesh/src/lib.rs");
            }
            "post" => {
                paths.extend([
                    "post/src/lib.rs",
                    "post/src/post.wgsl",
                    "render-core/src/snippet.rs",
                ]);
            }
            "particles3d" => {
                paths.extend([
                    "3d/src/particles.rs",
                    "3d/src/particles.wgsl",
                    "3d/src/text.rs",
                    "render-core/src/time.rs",
                ]);
            }
            "sprites" | "tiles" => {
                paths.extend(["2d/src/lib.rs", "2d/src/shader.rs"]);
                if name == "tiles" {
                    paths.insert("tiles/src/picture.rs");
                }
                for case in &m.cases {
                    // Kept glyph dimensions come from Easel's catalogue alongside its text stage.
                    let flags = if case == "easel" {
                        4
                    } else if let Some(bits) = case.strip_prefix("sprites-") {
                        u8::from_str_radix(bits.split('-').next().unwrap(), 16).unwrap()
                    } else {
                        continue;
                    };
                    for (bit, path) in [
                        (1, "2d/src/shapes.rs"),
                        (2, "2d/src/numbers.rs"),
                        (4, "2d/src/text.rs"),
                        (8, "2d/src/pixel.rs"),
                    ] {
                        if flags & bit != 0 {
                            paths.insert(path);
                        }
                    }
                }
                let entries = m.variants.values().map(|v| v.entry(v.desc.vertex_entry));
                if entries.clone().any(|e| e == "particle_vertex") {
                    paths.extend([
                        "2d/src/particles.rs",
                        "fx/src/lib.rs",
                        "fx/src/definition.rs",
                        "fx/src/minify.rs",
                        "core/src/sampling.rs",
                        "render-core/src/time.rs",
                    ]);
                }
                let arrays = m.variants.values().any(|v| {
                    v.layouts
                        .values()
                        .flat_map(|l| l.groups.iter())
                        .flatten()
                        .any(|b| b.kind == exact_gpu_device::BindingKind::TextureArray)
                });
                if arrays
                    || m.cases
                        .iter()
                        .any(|c| c.starts_with("sprites-") && c.split('-').nth(2) == Some("4"))
                {
                    paths.extend(["2d/src/layers.rs", "2d/src/pictures.rs"]);
                }
            }
            "solids" => {
                paths.extend(["3d/src/producer.rs", "3d/src/lit.wgsl", "3d/src/text.rs"]);
            }
            "screen_hud" => {
                paths.insert("2d/src/hud.rs");
            }
            other => panic!("identify shader sources for {other}"),
        }
    }
    for (_, files) in pieces(PIECES).filter(|(text, _)| m.text.contains(text)) {
        paths.extend(files);
    }
    paths.into_iter().collect::<Vec<_>>().join("+")
}

/// Refuses a piece whose text its file does not hold or another shader file does, and a
/// shader file no piece names.
fn held(table: &str) -> Result<(), String> {
    let game = std::path::Path::new("../..");
    // The files `paths` names for every module of their renderer.
    let mut named = vec![
        "3d/src/lit.wgsl",
        "3d/src/particles.wgsl",
        "post/src/post.wgsl",
    ];
    for (text, files) in pieces(table) {
        let file = files[0];
        let source =
            std::fs::read_to_string(game.join(file)).map_err(|e| format!("{file}: {e}"))?;
        if !source.contains(text) {
            return Err(format!(
                "{file} does not hold `{text}`; fix: name text it adds"
            ));
        }
        named.extend(files);
    }
    for dir in ["3d/src", "3d/src/patterns", "post/src"] {
        for entry in std::fs::read_dir(game.join(dir)).unwrap() {
            let file = format!("{dir}/{}", entry.unwrap().file_name().display());
            if !file.ends_with(".wgsl") {
                continue;
            }
            if !named.contains(&file.as_str()) {
                return Err(format!("no piece names {file}; fix: add it to PIECES"));
            }
            let source = std::fs::read_to_string(game.join(&file)).unwrap();
            let other =
                |(text, files): &(&str, Vec<&str>)| files[0] != file && source.contains(text);
            if let Some((text, _)) = pieces(table).find(other) {
                return Err(format!("{file} holds another piece's `{text}`"));
            }
        }
    }
    Ok(())
}

#[test]
fn the_pieces_hold_the_engine_s_shader_files() {
    held(PIECES).unwrap();
    // The seeds: a function the engine renamed, a shader file it gained and a text that
    // more than one file holds.
    assert_eq!(
        held(&PIECES.replace("fn ao_eval(", "fn _ao_world(")).unwrap_err(),
        "post/src/ao.wgsl does not hold `fn _ao_world(`; fix: name text it adds"
    );
    assert_eq!(
        held(&PIECES.replace("fn fx_bayer( | 3d/src/dither_depth.wgsl\n", "")).unwrap_err(),
        "no piece names 3d/src/dither_depth.wgsl; fix: add it to PIECES"
    );
    let shared = held(&PIECES.replace("fn fx_tick(", "fx_noise2(")).unwrap_err();
    assert!(
        shared.contains("holds another piece's `fx_noise2(`"),
        "{shared}"
    );
}

/// A case's name says nothing about its sources: an option case and a game that hold the
/// same text have the same ones.
#[test]
fn a_module_s_text_names_its_sources() {
    let module = |case: &str, text: &str| Module {
        text: text.into(),
        renderers: ["solids".to_string()].into(),
        cases: [case.to_string()].into(),
        games: Default::default(),
        variants: Default::default(),
    };
    let text = "fn lit_local(\nfn lit_local_shadow(\n";
    let named = paths(&module("solids-local-shadows-c0", text));
    assert_eq!(named, paths(&module("starter-3d", text)));
    let plain = paths(&module("solids-local-shadows-c0", ""));
    let added = named
        .split('+')
        .filter(|p| !plain.contains(p))
        .collect::<Vec<_>>();
    let expected = [
        "clusters.wgsl",
        "lamps.rs",
        "local_shadows.rs",
        "local_shadows.wgsl",
    ];
    assert_eq!(added, expected.map(|f| format!("3d/src/{f}")));
}
