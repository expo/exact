// The targets of one vertex, added before skinning. The storage word `table`
// holds the matrix row of the instance's first weight; the first delta word of
// each vertex and the end of the last follow it. A delta is five words: its
// position, then half the normal's change and its weight in four 16-bit lanes.
struct MorphedVertex { position: vec3f, normal: vec3f, }

fn animated_weight(at: u32) -> AnimatedWeight {
    let first = at * 5u;
    return AnimatedWeight(animated_weights.values[first],
        bitcast<f32>(animated_weights.values[first + 1u]), bitcast<f32>(animated_weights.values[first + 2u]),
        bitcast<f32>(animated_weights.values[first + 3u]), bitcast<f32>(animated_weights.values[first + 4u]));
}

fn morph_vertex(first: u32, table: u32, vertex: u32, position: vec3f, normal: vec3f) -> MorphedVertex {
    var out = MorphedVertex(position, normal);
    if (table == 0u) { return out; }
    let weights = first + animated_weights.values[table];
    let end = animated_weights.values[table + vertex + 2u];
    for (var at = animated_weights.values[table + vertex + 1u]; at < end; at += 5u) {
        let turn = vec2u(animated_weights.values[at + 3u], animated_weights.values[at + 4u]);
        let place = turn.y >> 16u;
        let row = animated_rows[weights + place / 12u];
        let lanes = select(select(row.z, row.y, place % 12u < 8u), row.x, place % 12u < 4u);
        let weight = lanes[place & 3u];
        out.position += weight * vec3f(bitcast<f32>(animated_weights.values[at]),
            bitcast<f32>(animated_weights.values[at + 1u]), bitcast<f32>(animated_weights.values[at + 2u]));
        out.normal += weight * 2.0 * vec3f(unpack2x16snorm(turn.x), unpack2x16snorm(turn.y).x);
    }
    let size = length(out.normal);
    out.normal = select(normal, out.normal / max(size, 1e-6), size > 1e-6);
    return out;
}
