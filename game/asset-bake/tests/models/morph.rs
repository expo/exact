//! A skinned mesh on the two-joint arm, with morph targets and their clip.
#![allow(dead_code)]
use exact_game_core::math::Vec3;

#[derive(Clone, Default)]
pub struct Target {
    pub name: &'static str,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Holds only the vertices the target moves.
    pub sparse: bool,
}

/// Shoulder at the origin and wrist at +X. The clip `turn` turns the shoulder a
/// quarter about Z over one second.
#[derive(Clone, Default)]
pub struct Face {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// Each vertex's share of the wrist.
    pub wrist: Vec<f32>,
    pub targets: Vec<Target>,
    pub mesh_weights: Vec<f32>,
    pub node_weights: Vec<f32>,
    /// The clip's weight keys at zero and one second, and their interpolation.
    pub keys: Vec<f32>,
    pub interpolation: &'static str,
    /// The mesh is not skinned, and follows its node.
    pub rigid: bool,
    /// Text for the mesh's primitive, before its targets.
    pub primitive: &'static str,
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}
impl Buffer {
    fn view(&mut self, bytes: impl IntoIterator<Item = u8>) -> usize {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let at = self.bytes.len();
        self.bytes.extend(bytes);
        self.views.push(format!(
            r#"{{"buffer":0,"byteOffset":{at},"byteLength":{}}}"#,
            self.bytes.len() - at
        ));
        self.views.len() - 1
    }
    fn accessor(&mut self, count: usize, kind: u32, shape: &str, rest: &str) -> usize {
        self.accessors.push(format!(
            r#"{{"count":{count},"componentType":{kind},"type":"{shape}"{rest}}}"#
        ));
        self.accessors.len() - 1
    }
    fn floats(&mut self, shape: &str, width: usize, values: &[f32]) -> usize {
        let view = self.view(values.iter().flat_map(|v| v.to_le_bytes()));
        self.accessor(
            values.len() / width,
            5126,
            shape,
            &format!(r#","bufferView":{view}"#),
        )
    }
    fn vectors(&mut self, values: &[Vec3], sparse: bool) -> usize {
        if !sparse {
            return self.floats("VEC3", 3, &flat(values));
        }
        let moved: Vec<_> = (0..values.len())
            .filter(|&i| values[i] != Vec3::ZERO)
            .collect();
        let indices = self.view(moved.iter().flat_map(|&i| (i as u16).to_le_bytes()));
        let held: Vec<_> = moved.iter().map(|&i| values[i]).collect();
        let held = self.view(flat(&held).into_iter().flat_map(f32::to_le_bytes));
        self.accessor(
            values.len(),
            5126,
            "VEC3",
            &format!(
                r#","sparse":{{"count":{},"indices":{{"bufferView":{indices},"componentType":5123}},"values":{{"bufferView":{held}}}}}"#,
                moved.len()
            ),
        )
    }
}

fn flat(values: &[Vec3]) -> Vec<f32> {
    values.iter().flat_map(|v| [v.x, v.y, v.z]).collect()
}

impl Face {
    /// A triangle with a dense target `smile` and a sparse target `blink`.
    pub fn small() -> Self {
        Self {
            positions: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
                .map(|[x, y]| Vec3::new(x, y, 0.0))
                .into(),
            normals: vec![Vec3::Z; 3],
            indices: vec![0, 1, 2],
            wrist: vec![0.0, 1.0, 0.25],
            targets: vec![
                Target {
                    name: "smile",
                    positions: vec![
                        Vec3::new(-0.25, 0.0, 0.0),
                        Vec3::new(0.5, 0.25, 0.0),
                        Vec3::new(0.0, 0.125, 0.25),
                    ],
                    normals: vec![Vec3::new(0.5, 0.0, -0.5); 3],
                    sparse: false,
                },
                Target {
                    name: "blink",
                    positions: vec![Vec3::ZERO, Vec3::ZERO, Vec3::new(-0.75, 0.5, 0.0)],
                    normals: vec![Vec3::ZERO, Vec3::ZERO, Vec3::new(0.0, 0.25, 0.0)],
                    sparse: true,
                },
            ],
            interpolation: "LINEAR",
            ..Self::default()
        }
    }

    /// A ball of 15,000 vertices with `count` sparse targets, each of which moves
    /// the vertices near a point of it: 13 % of them on average.
    pub fn head(count: usize) -> Self {
        let (columns, rows) = (150, 100);
        let normals: Vec<_> = (0..rows * columns)
            .map(|i| {
                let across = (i % columns) as f32 / columns as f32 * std::f32::consts::TAU;
                let down = (i / columns) as f32 / (rows - 1) as f32 * std::f32::consts::PI;
                Vec3::new(
                    down.sin() * across.cos(),
                    down.cos(),
                    down.sin() * across.sin(),
                )
            })
            .collect();
        let indices = (0..(rows - 1) * columns)
            .flat_map(|i| {
                let right = i / columns * columns + (i + 1) % columns;
                [i, right, i + columns, right, right + columns, i + columns]
            })
            .map(|i| i as u32)
            .collect();
        let targets = (0..count)
            .map(|t| {
                let centre = normals[(t * 7919 + 4000) % normals.len()];
                let near = |n: &Vec3| (1.0 - (*n - centre).length() / 0.6).max(0.0);
                Target {
                    name: Box::leak(format!("shape{t}").into_boxed_str()),
                    positions: normals.iter().map(|n| *n * (near(n) * 0.2)).collect(),
                    normals: normals
                        .iter()
                        .map(|n| {
                            if near(n) == 0.0 {
                                Vec3::ZERO
                            } else {
                                (*n + centre * (near(n) * 0.2)).normalize_or_zero() - *n
                            }
                        })
                        .collect(),
                    sparse: true,
                }
            })
            .collect();
        Self {
            positions: normals.clone(),
            wrist: vec![0.0; normals.len()],
            normals,
            indices,
            targets,
            interpolation: "LINEAR",
            ..Self::default()
        }
    }

    /// The mesh with its vertices moved by hand and no targets.
    pub fn moved(&self, weights: &[f32]) -> Self {
        let mut out = self.clone();
        for (target, &weight) in out.targets.drain(..).zip(weights) {
            for (at, by) in out.positions.iter_mut().zip(&target.positions) {
                *at += *by * weight;
            }
            for (at, by) in out.normals.iter_mut().zip(&target.normals) {
                *at += *by * weight;
            }
        }
        for normal in &mut out.normals {
            *normal = normal.normalize_or_zero();
        }
        out.mesh_weights.clear();
        out.node_weights.clear();
        out.keys.clear();
        out
    }

    pub fn glb(&self) -> Vec<u8> {
        let mut b = Buffer::default();
        let position = b.vectors(&self.positions, false);
        let normal = b.vectors(&self.normals, false);
        let view = b.view(self.indices.iter().flat_map(|i| i.to_le_bytes()));
        let indices = b.accessor(
            self.indices.len(),
            5125,
            "SCALAR",
            &format!(r#","bufferView":{view}"#),
        );
        let mut attributes = format!(r#""POSITION":{position},"NORMAL":{normal}"#);
        if !self.rigid {
            let view = b.view(self.wrist.iter().flat_map(|_| [0, 1, 0, 0]));
            let joints = b.accessor(
                self.wrist.len(),
                5121,
                "VEC4",
                &format!(r#","bufferView":{view}"#),
            );
            let shares: Vec<_> = self
                .wrist
                .iter()
                .flat_map(|w| [1.0 - w, *w, 0.0, 0.0])
                .collect();
            let weights = b.floats("VEC4", 4, &shares);
            attributes += &format!(r#","JOINTS_0":{joints},"WEIGHTS_0":{weights}"#);
        }
        let targets: Vec<_> = self
            .targets
            .iter()
            .map(|t| {
                let position = b.vectors(&t.positions, t.sparse);
                let normal = b.vectors(&t.normals, t.sparse);
                format!(r#"{{"POSITION":{position},"NORMAL":{normal}}}"#)
            })
            .collect();
        let names: Vec<_> = self
            .targets
            .iter()
            .map(|t| format!(r#""{}""#, t.name))
            .collect();
        let list = |v: &[f32]| v.iter().map(f32::to_string).collect::<Vec<_>>().join(",");
        let weights = |v: &[f32]| {
            if v.is_empty() {
                String::new()
            } else {
                format!(r#","weights":[{}]"#, list(v))
            }
        };
        let morphs = if targets.is_empty() {
            Default::default()
        } else {
            [
                format!(r#","targets":[{}]"#, targets.join(",")),
                format!(r#","extras":{{"targetNames":[{}]}}"#, names.join(",")),
            ]
        };
        let inverse = [0.0, -1.0].map(|x| {
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, 0.0, 0.0, 1.0,
            ]
        });
        let binds = b.floats("MAT4", 16, inverse.as_flattened());
        let times = b.floats("SCALAR", 1, &[0.0, 1.0]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let turn = b.floats("VEC4", 4, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half, half]);
        let mut samplers = format!(r#"{{"input":{times},"output":{turn}}}"#);
        let mut channels = r#"{"sampler":0,"target":{"node":0,"path":"rotation"}}"#.to_string();
        if !self.keys.is_empty() {
            let keys = b.floats("SCALAR", 1, &self.keys);
            let interpolation = self.interpolation;
            samplers += &format!(
                r#",{{"input":{times},"output":{keys},"interpolation":"{interpolation}"}}"#
            );
            channels += r#",{"sampler":1,"target":{"node":2,"path":"weights"}}"#;
        }
        let skin = if self.rigid { "" } else { r#","skin":0"# };
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}],"meshes":[{{"primitives":[{{"attributes":{{{attributes}}},"indices":{indices}{}{}}}]{}{}}}],"nodes":[{{"name":"shoulder","children":[1]}},{{"name":"wrist","translation":[1,0,0]}},{{"name":"face","mesh":0{skin}{}}}],"skins":[{{"joints":[0,1],"inverseBindMatrices":{binds}}}],"animations":[{{"name":"turn","samplers":[{samplers}],"channels":[{channels}]}}],"scenes":[{{"nodes":[0,2]}}],"scene":0}}"#,
            b.bytes.len(),
            b.views.join(","),
            b.accessors.join(","),
            self.primitive,
            morphs[0],
            weights(&self.mesh_weights),
            morphs[1],
            weights(&self.node_weights),
        );
        super::models::glb(&json, b.bytes)
    }

    pub fn record(&self) -> Vec<u8> {
        exact_game_asset_bake::gltf::bake_at(&self.glb(), "face.glb", 1)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .record
    }
}
