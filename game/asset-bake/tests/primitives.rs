//! Triangle primitives without indices or normals, strips and fans, and the
//! text of a refusal.

mod models;

use exact_game_asset::animation::AnimatedModel;
use exact_game_asset::model::ModelRecord;
use exact_game_asset_bake::gltf;

const FLOAT: usize = 5126;
const SHORT: usize = 5123;

/// One skinned or rigid primitive, written with one buffer view per accessor.
#[derive(Clone, Default)]
struct Mesh {
    mode: Option<u32>,
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    tangents: bool,
    indices: Option<Vec<u16>>,
    /// The second joint's share of each vertex.
    bend: Option<Vec<f32>>,
    node: &'static str,
}

impl Mesh {
    fn glb(&self) -> Vec<u8> {
        let (mut bin, mut views, mut accessors) = (Vec::new(), Vec::new(), Vec::new());
        let mut add = |kind: usize, shape: &str, count: usize, bytes: Vec<u8>| {
            views.push(format!(
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                bin.len(),
                bytes.len()
            ));
            accessors.push(format!(
                r#"{{"bufferView":{},"componentType":{kind},"count":{count},"type":"{shape}"}}"#,
                accessors.len()
            ));
            bin.extend(bytes);
            bin.resize(bin.len().next_multiple_of(4), 0);
            accessors.len() - 1
        };
        let count = self.positions.len();
        let floats = |v: Vec<f32>| v.into_iter().flat_map(f32::to_le_bytes).collect::<Vec<_>>();
        let shorts = |v: Vec<u16>| v.into_iter().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        // The colour and the texture coordinate number each vertex.
        let colours = (0..count).flat_map(|i| [i as f32 / 16.0, 0.5, 1.0]);
        let mut attributes = vec![
            (
                "POSITION",
                add(FLOAT, "VEC3", count, floats(self.positions.concat())),
            ),
            (
                "COLOR_0",
                add(FLOAT, "VEC3", count, floats(colours.collect())),
            ),
        ];
        if let Some(normals) = &self.normals {
            let bytes = floats(normals.concat());
            attributes.push(("NORMAL", add(FLOAT, "VEC3", normals.len(), bytes)));
        }
        if self.tangents {
            let bytes = floats([1.0, 0.0, 0.0, 1.0].repeat(count));
            attributes.push(("TANGENT", add(FLOAT, "VEC4", count, bytes)));
        }
        let (mut skins, mut skin) = ("", "");
        if let Some(bend) = &self.bend {
            let joints = shorts([0, 1, 0, 0].repeat(count));
            attributes.push(("JOINTS_0", add(SHORT, "VEC4", count, joints)));
            let weights = floats(bend.iter().flat_map(|b| [1.0 - b, *b, 0.0, 0.0]).collect());
            attributes.push(("WEIGHTS_0", add(FLOAT, "VEC4", count, weights)));
            (skins, skin) = (r#""skins":[{"joints":[1,2]}],"#, r#","skin":0"#);
        }
        let mut rest = String::new();
        if let Some(indices) = &self.indices {
            let index = add(SHORT, "SCALAR", indices.len(), shorts(indices.clone()));
            rest += &format!(r#","indices":{index}"#);
        }
        if let Some(mode) = self.mode {
            rest += &format!(r#","mode":{mode}"#);
        }
        let uv = (0..count).flat_map(|i| [i as f32, 0.5]).collect();
        attributes.push(("TEXCOORD_0", add(FLOAT, "VEC2", count, floats(uv))));
        let attributes: Vec<_> = attributes
            .iter()
            .map(|(name, index)| format!(r#""{name}":{index}"#))
            .collect();
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}],
            "meshes":[{{"primitives":[{{"attributes":{{{}}}{rest}}}]}}],{skins}
            "nodes":[{{"mesh":0{skin}{}}},{{"children":[2]}},{{"translation":[1,0,0]}}],"scenes":[{{"nodes":[0,1]}}]}}"#,
            bin.len(),
            views.join(","),
            accessors.join(","),
            attributes.join(","),
            self.node,
        );
        models::glb(&json, bin)
    }

    fn record(&self) -> Vec<u8> {
        gltf::bake_at(&self.glb(), "mesh.glb", 60)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .record
    }

    /// The same surface with every corner written out, sequential indices and
    /// flat normals.
    fn written_out(&self, corners: &[usize], normals: &[[f32; 3]]) -> Mesh {
        let normals = normals.iter().flat_map(|n| [*n; 3]).collect();
        Mesh {
            mode: None,
            positions: corners.iter().map(|i| self.positions[*i]).collect(),
            normals: Some(normals),
            tangents: false,
            indices: Some((0..corners.len() as u16).collect()),
            bend: (self.bend.as_ref()).map(|b| corners.iter().map(|i| b[*i]).collect()),
            node: self.node,
        }
    }
}

fn geometry(record: &[u8]) -> ModelRecord<'_> {
    AnimatedModel::read(record).unwrap().geometry
}

/// The positions and normals: `written_out` numbers its vertices afresh.
fn surface(record: &[u8]) -> Vec<Vec<u8>> {
    let rows = geometry(record).vertices();
    let rows = rows.as_chunks::<36>().0;
    rows.iter().map(|r| r[..24].to_vec()).collect()
}

fn indices(record: &[u8]) -> Vec<u32> {
    let bytes = geometry(record).indices();
    let words = bytes.as_chunks::<4>().0;
    words.iter().map(|w| u32::from_le_bytes(*w)).collect()
}

/// The number of the source vertex, which colour and texture coordinate share.
fn sources(record: &[u8]) -> Vec<usize> {
    let rows = geometry(record).vertices();
    let rows = rows.as_chunks::<36>().0;
    rows.iter()
        .map(|r| {
            let colour = (f32::from(r[24]) / 255.0 * 16.0).round();
            let uv = f32::from_le_bytes(r[28..32].try_into().unwrap());
            assert_eq!(colour, uv);
            uv as usize
        })
        .collect()
}

const FOLD: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [2.0, 0.0, 0.0],
    [0.0, 3.0, 0.0],
    [2.0, 3.0, -4.0],
];

#[test]
fn a_skinned_list_without_indices_or_normals_bakes_as_if_both_were_written() {
    let plain = Mesh {
        positions: [0, 1, 2, 2, 1, 3].map(|i| FOLD[i]).to_vec(),
        tangents: true,
        bend: Some(vec![0.0, 0.25, 0.5, 0.5, 0.25, 1.0]),
        ..Mesh::default()
    };
    // The second face spans (2,-3,0) and (2,0,-4), whose cross product is (12,8,6).
    let length = 244.0f64.sqrt();
    let slope = [12.0, 8.0, 6.0].map(|v| (v / length) as f32);
    let written = plain.written_out(&[0, 1, 2, 3, 4, 5], &[[0.0, 0.0, 1.0], slope]);
    let record = plain.record();
    assert_eq!(record, written.record());
    let model = AnimatedModel::read(&record).unwrap();
    assert_eq!(model.joint_count(), 2);

    let only_normals = Mesh {
        indices: None,
        ..written.clone()
    };
    assert_eq!(record, only_normals.record());

    let mirrored = Mesh {
        node: r#","scale":[-1,2,1]"#,
        bend: None,
        ..plain
    };
    let written = mirrored.written_out(&[0, 1, 2, 3, 4, 5], &[[0.0, 0.0, 1.0], slope]);
    assert_eq!(mirrored.record(), written.record());
}

#[test]
fn shared_corners_part_for_flat_normals_and_keep_their_joints() {
    let shared = Mesh {
        positions: FOLD.to_vec(),
        indices: Some(vec![0, 1, 2, 2, 1, 3]),
        bend: Some(vec![0.0, 0.25, 0.5, 1.0]),
        ..Mesh::default()
    };
    let slope = [12.0, 8.0, 6.0].map(|v| (v / 244.0f64.sqrt()) as f32);
    let corners = [0, 1, 2, 2, 1, 3];
    let record = shared.record();
    let written = shared.written_out(&corners, &[[0.0, 0.0, 1.0], slope]);
    let written = written.record();
    assert_eq!(sources(&record), corners);
    assert_eq!(surface(&record), surface(&written));
    let of = |bytes| AnimatedModel::read(bytes).unwrap();
    for v in 0..6 {
        assert_eq!(of(&record).weights(v), of(&written).weights(v));
    }
}

#[test]
fn strips_and_fans_become_the_triangles_gltf_names() {
    let five = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [1.0, 3.0, 1.0],
        [0.0, 2.0, 0.0],
    ];
    for (mode, corners) in [
        (5, [0, 1, 2, 1, 3, 2, 2, 3, 4]),
        (6, [1, 2, 0, 2, 3, 0, 3, 4, 0]),
    ] {
        for order in [None, Some(vec![4, 3, 2, 1, 0])] {
            let source = corners.map(|c: usize| order.as_ref().map_or(c, |o| o[c] as usize));
            let shaded = Mesh {
                mode: Some(mode),
                positions: five.to_vec(),
                normals: Some(vec![[0.0, 0.0, 1.0]; 5]),
                indices: order,
                ..Mesh::default()
            };
            let record = shaded.record();
            assert_eq!(indices(&record), source.map(|i| i as u32), "mode {mode}");
            let flat = Mesh {
                normals: None,
                ..shaded.clone()
            };
            let list = Mesh {
                mode: None,
                indices: Some(source.map(|i| i as u16).to_vec()),
                ..flat.clone()
            };
            assert_eq!(flat.record(), list.record(), "mode {mode}");
            assert_eq!(sources(&flat.record()), source, "mode {mode}");
        }
    }
}

#[test]
fn a_face_without_area_keeps_a_unit_normal() {
    let seam = Mesh {
        positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
        ..Mesh::default()
    };
    let written = seam.written_out(&[0, 1, 2], &[[0.0, 0.0, 1.0]]);
    assert_eq!(surface(&seam.record()), surface(&written.record()));
    // Its squared area is below the smallest f32.
    let tiny = Mesh {
        positions: vec![[0.0; 3], [0.0, 1e-15, 0.0], [0.0, 0.0, 1e-15]],
        ..Mesh::default()
    };
    let written = tiny.written_out(&[0, 1, 2], &[[1.0, 0.0, 0.0]]);
    assert_eq!(surface(&tiny.record()), surface(&written.record()));
}

#[test]
fn seeded_primitive_faults_name_the_mesh_the_primitive_and_the_field() {
    let rigid = Mesh {
        positions: FOLD[..3].to_vec(),
        normals: Some(vec![[0.0, 0.0, 1.0]; 3]),
        indices: Some(vec![0, 1, 2]),
        ..Mesh::default()
    };
    let skinned = Mesh {
        bend: Some(vec![0.0, 0.5, 1.0]),
        ..rigid.clone()
    };
    let four = Mesh {
        positions: FOLD.to_vec(),
        ..Mesh::default()
    };
    let strip = Mesh {
        mode: Some(5),
        positions: FOLD[..2].to_vec(),
        ..Mesh::default()
    };
    let past = Mesh {
        indices: Some(vec![0, 1, 3]),
        ..rigid.clone()
    };
    for (mesh, from, to, expected) in [
        (
            &rigid,
            r#""POSITION":0,"#,
            "",
            "attributes.POSITION: missing; expected an index",
        ),
        (
            &rigid,
            r#""NORMAL":2"#,
            r#""NORMAL":"2""#,
            "attributes.NORMAL: expected a bounded unsigned integer",
        ),
        (
            &rigid,
            r#""NORMAL":2"#,
            r#""NORMAL":9"#,
            "attributes.NORMAL.accessors[9]: index past its array",
        ),
        (
            &rigid,
            r#""bufferView":2,"componentType":5126,"count":3,"#,
            r#""bufferView":2,"componentType":5126,"#,
            "attributes.NORMAL.accessors[2].count: missing; expected an index",
        ),
        (
            &rigid,
            r#""indices":3"#,
            r#""indices":0"#,
            "indices: expected unsigned integer SCALAR",
        ),
        (
            &past,
            "",
            "",
            "indices[2]: 3 is past the 3 vertices of POSITION",
        ),
        (
            &rigid,
            r#""indices":3"#,
            r#""indices":3,"mode":1"#,
            "mode: 1 draws no triangles; export triangles (4), a strip (5) or a fan (6)",
        ),
        (
            &rigid,
            r#""indices":3"#,
            r#""indices":3,"targets":[]"#,
            "targets: morph targets are unsupported",
        ),
        (
            &rigid,
            r#""indices":3"#,
            r#""indices":3,"material":4"#,
            "material: index past materials",
        ),
        (
            &four,
            "",
            "",
            "attributes.POSITION: 4 vertices are no whole number of triangles",
        ),
        (
            &strip,
            "",
            "",
            "attributes.POSITION: 2 vertices are no whole number of triangles",
        ),
        (
            &skinned,
            r#""JOINTS_0":3,"#,
            "",
            "attributes.JOINTS_0: missing; expected an index",
        ),
        (
            &skinned,
            r#""JOINTS_0":3"#,
            r#""JOINTS_0":3,"JOINTS_1":3"#,
            "attributes.JOINTS_1: at most four influences per vertex",
        ),
    ] {
        let (json, bin) = models::split(&mesh.glb());
        assert!(json.contains(from), "{from}: {json}");
        let bytes = models::glb(&json.replacen(from, to, 1), bin);
        let fault = gltf::bake(&bytes, "mesh.glb").err().expect(expected);
        let place = "meshes[0].primitives[0].";
        let skin = if mesh.bend.is_some() {
            "mesh.glb: "
        } else {
            ""
        };
        assert_eq!(fault.message, format!("{skin}{place}{expected}"));
    }
}
