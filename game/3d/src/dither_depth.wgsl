// Keep the same fragments as lit_shade, including the model's distance fade.
fn fx_depth_discard(in: LitOut) -> bool {
    return fx_dither_discard(in.position.xy, in.world, lit_payloads[in.material].v, FX_OVER);
}

@fragment
fn fx_opaque_depth(in: LitOut) {
    if (fx_depth_discard(in)) {
        discard;
    }
}

@fragment
fn fx_cutout_depth(in: LitOut) {
    if (!lit_kept(in) || fx_depth_discard(in)) {
        discard;
    }
}
