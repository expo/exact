//! A glTF primitive as a list of triangles (glTF 2.0, section 3.7.2.1).

use crate::gltf_accessor::Accessor;
use crate::gltf_json::{Json, Located, Within};
use exact_game_asset::model::{Material, NONE};

pub(crate) struct Primitive<'a> {
    position: Accessor<'a>,
    normal: Option<Accessor<'a>>,
    colour: Option<Accessor<'a>>,
    uv: Option<Accessor<'a>>,
    indices: Option<Accessor<'a>>,
    mode: Mode,
    pub material: usize,
}

#[derive(Clone, Copy)]
enum Mode {
    List,
    Strip,
    Fan,
}

pub(crate) struct Vertex {
    pub position: [f32; 4],
    pub normal: [f32; 4],
    pub colour: [f32; 4],
    pub uv: [f32; 4],
}

impl<'a> Primitive<'a> {
    pub fn read(
        json: &Json,
        bin: &'a [u8],
        p: &Json,
        materials: &[Material],
        animated: bool,
    ) -> Located<Self> {
        let mode = match p.get("mode").index_or(4).within("mode")? {
            4 => Mode::List,
            5 => Mode::Strip,
            6 => Mode::Fan,
            other => {
                let why = "draws no triangles; export triangles (4), a strip (5) or a fan (6)";
                return Err(format!("{other} {why}")).within("mode");
            }
        };
        let attributes = p.get("attributes");
        for name in ["JOINTS_0", "WEIGHTS_0"] {
            if !animated && !attributes.get(name).absent() {
                return Err("export rigid geometry without joint or weight attributes")
                    .within(format_args!("attributes.{name}"));
            }
        }
        let position = attribute(json, bin, p, "POSITION")?;
        if position.kind != 5126 || position.components != 3 {
            return Err("expected float VEC3").within("attributes.POSITION");
        }
        let optional = |name, fits: fn(&Accessor<'_>) -> bool, form: &'static str| {
            if attributes.get(name).absent() {
                return Ok(None);
            }
            let a = attribute(json, bin, p, name)?;
            let why = if !fits(&a) {
                format!("expected {form}")
            } else if a.count != position.count {
                format!("{} values for {} vertices", a.count, position.count)
            } else {
                return Ok(Some(a));
            };
            Err(why).within(format_args!("attributes.{name}"))
        };
        let normal = optional(
            "NORMAL",
            |a| a.kind == 5126 && a.components == 3,
            "float VEC3",
        )?;
        let colour = optional(
            "COLOR_0",
            |a| real(a) && (3..=4).contains(&a.components),
            "float or normalized unsigned VEC3 or VEC4",
        )?;
        let uv = optional(
            "TEXCOORD_0",
            |a| real(a) && a.components == 2,
            "float or normalized unsigned VEC2",
        )?;
        let default = materials.len().saturating_sub(1);
        let material = p.get("material").index_or(default).within("material")?;
        let m = (materials.get(material))
            .ok_or("index past materials")
            .within("material")?;
        if m.pictures.iter().any(|p| p[0] != NONE) && uv.is_none() {
            return Err("missing; the material has a texture").within("attributes.TEXCOORD_0");
        }
        let indices = if p.get("indices").absent() {
            None
        } else {
            Some(read_indices(json, bin, p, position.count).within("indices")?)
        };
        let (count, field, noun) = match indices {
            Some(a) => (a.count, "indices", "indices"),
            None => (position.count, "attributes.POSITION", "vertices"),
        };
        if count < 3 || matches!(mode, Mode::List) && !count.is_multiple_of(3) {
            return Err(format!("{count} {noun} are no whole number of triangles")).within(field);
        }
        Ok(Self {
            position,
            normal,
            colour,
            uv,
            indices,
            mode,
            material,
        })
    }

    pub fn triangles(&self) -> usize {
        let count = self.indices.map_or(self.position.count, |a| a.count);
        match self.mode {
            Mode::List => count / 3,
            Mode::Strip | Mode::Fan => count - 2,
        }
    }

    /// Flat normals give every corner a vertex of its own.
    pub fn vertices(&self) -> usize {
        match self.normal {
            Some(_) => self.position.count,
            None => self.triangles() * 3,
        }
    }

    /// The rows each attribute accessor holds.
    pub fn rows(&self) -> usize {
        self.position.count
    }

    /// The baked vertex at a triangle's corner.
    pub fn index(&self, triangle: usize, corner: usize) -> u32 {
        match self.normal {
            Some(_) => self.corner(triangle, corner) as u32,
            None => (triangle * 3 + corner) as u32,
        }
    }

    /// The row of the file's attributes that supplies a baked vertex.
    pub fn source(&self, vertex: usize) -> usize {
        match self.normal {
            Some(_) => vertex,
            None => self.corner(vertex / 3, vertex % 3),
        }
    }

    pub fn vertex(&self, vertex: usize) -> Located<Vertex> {
        let row = self.source(vertex);
        let or = |a: Option<Accessor<'_>>, default, name| match a {
            Some(a) => (a.vector(row)).within(format_args!("attributes.{name}[{row}]")),
            None => Ok(default),
        };
        Ok(Vertex {
            position: self.position(row)?,
            normal: match self.normal {
                Some(_) => or(self.normal, [0.0; 4], "NORMAL")?,
                None => self.face(vertex / 3, None)?,
            },
            colour: or(self.colour, [1.0; 4], "COLOR_0")?,
            uv: or(self.uv, [0.0; 4], "TEXCOORD_0")?,
        })
    }

    fn position(&self, row: usize) -> Located<[f32; 4]> {
        (self.position.vector(row)).within(format_args!("attributes.POSITION[{row}]"))
    }

    fn corner(&self, triangle: usize, corner: usize) -> usize {
        let at = match self.mode {
            Mode::List => triangle * 3 + corner,
            // Every second triangle turns its last two corners, so all face one way.
            Mode::Strip if triangle % 2 == 1 => triangle + [0, 2, 1][corner],
            Mode::Strip => triangle + corner,
            Mode::Fan => [triangle + 1, triangle + 2, 0][corner],
        };
        self.indices.map_or(at, |a| a.index(at) as usize)
    }

    /// What a morph target adds to a baked vertex's unit normal at weight 1.
    /// glTF 2.0 section 3.7.2.2 gives a target its own flat normals where the
    /// primitive has none, whatever the target's NORMAL.
    pub fn turn(
        &self,
        vertex: usize,
        by: Option<Accessor<'_>>,
        normals: Option<Accessor<'_>>,
    ) -> Located<[f32; 3]> {
        let Some(normal) = self.normal else {
            let [from, to] = [None, by].map(|by| self.face(vertex / 3, by));
            let (from, to) = (from?, to?);
            return Ok([0, 1, 2].map(|i| to[i] - from[i]));
        };
        let Some(normals) = normals else {
            return Ok([0.0; 3]);
        };
        // The record's normals are unit length, whatever the file's are.
        let length = (normal.vector(vertex)?[..3].iter().map(|n| n * n)).sum::<f32>();
        let [x, y, z, _] = normals.vector(vertex)?;
        Ok([x, y, z].map(|n| n / length.sqrt()))
    }

    /// The flat normal of a face whose vertices `by` moves. A face without area
    /// has no direction and takes positive Z.
    fn face(&self, triangle: usize, by: Option<Accessor<'_>>) -> Located<[f32; 4]> {
        let mut at = [[0.0f64; 3]; 3];
        for (corner, at) in at.iter_mut().enumerate() {
            let row = self.corner(triangle, corner);
            let from = self.position(row)?;
            let by = by.map_or(Ok([0.0; 4]), |a| a.vector(row))?;
            *at = [0, 1, 2].map(|i| f64::from(from[i]) + f64::from(by[i]));
        }
        let [a, b] = [1, 2].map(|i| [0, 1, 2].map(|j| at[i][j] - at[0][j]));
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let length = cross.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length == 0.0 {
            return Ok([0.0, 0.0, 1.0, 0.0]);
        }
        let [x, y, z] = cross.map(|v| (v / length) as f32);
        Ok([x, y, z, 0.0])
    }
}

/// Reads one of the primitive's attributes, which must be there.
pub(crate) fn attribute<'a>(
    json: &Json,
    bin: &'a [u8],
    p: &Json,
    name: &str,
) -> Located<Accessor<'a>> {
    (p.get("attributes").get(name).index().map_err(Into::into))
        .and_then(|i| Accessor::read(json, bin, i))
        .within(format_args!("attributes.{name}"))
}

fn real(a: &Accessor<'_>) -> bool {
    a.kind == 5126 || ((a.kind == 5121 || a.kind == 5123) && a.normalized)
}

fn read_indices<'a>(
    json: &Json,
    bin: &'a [u8],
    p: &Json,
    vertices: usize,
) -> Located<Accessor<'a>> {
    let a = Accessor::read(json, bin, p.get("indices").index()?)?;
    if ![5121, 5123, 5125].contains(&a.kind) || a.components != 1 || a.normalized {
        return Err("expected unsigned integer SCALAR".into());
    }
    for i in 0..a.count {
        let index = a.index(i);
        if index as usize >= vertices {
            let why = format!("{index} is past the {vertices} vertices of POSITION");
            return Err(why).within(format_args!("[{i}]"));
        }
    }
    Ok(a)
}
