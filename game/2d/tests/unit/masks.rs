use super::*;

/// A strip of `n` columns of two triangles, leaning so that rectangles overlap.
fn strip(n: u16) -> MeshPart {
    let points: Vec<_> = (0..=n)
        .flat_map(|i| [0.0, 1.0].map(|y| Vec2::new(f32::from(i) + y * 0.7, y * 3.0)))
        .collect();
    let indices: Vec<_> = (0..n)
        .flat_map(|i| [0, 1, 2, 2, 1, 3].map(|c| i * 2 + c))
        .collect();
    let uvs = points.clone();
    MeshPart::new(Region::Cell(0), points, uvs, indices)
}

/// A fan of slivers from one corner to the far sides, whose rectangles all overlap.
fn fan(n: u16) -> MeshPart {
    let mut points = vec![Vec2::ZERO];
    points.extend((0..=n).map(|i| Vec2::new(f32::from(i), f32::from(n - i))));
    let indices: Vec<_> = (1..=n).flat_map(|i| [0, i, i + 1]).collect();
    let uvs = points.clone();
    MeshPart::new(Region::Cell(0), points, uvs, indices)
}

/// Every point of a triangle finds it in the point's cell, in a grid that fits the run.
#[test]
fn a_cell_lists_every_triangle_over_it_within_the_units_kept() {
    let mut flat = strip(3);
    flat.points = flat.points.iter().map(|p| Vec2::new(p.x, 2.0)).collect();
    let none = MeshPart::new(Region::Cell(0), [], [], []);
    for part in [strip(1), strip(3_000), sheet(24), fan(500), flat, none] {
        let at = 24;
        let words = grid(&part, at);
        let room = Clipping::default().grid_units(&part) as usize * meshes::UNIT;
        assert!(words.len() <= room, "{} words of {room}", words.len());
        let [columns, rows] = [words[0], words[1]].map(|n| n as usize);
        let [low, high] = part.bounds();
        for (n, corners) in part.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = corners.map(|i| part.points[i as usize]);
            for [u, v] in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.3, 0.3], [0.5, 0.5]] {
                let of = |a: f32, b: f32, c: f32| a + (b - a) * u + (c - a) * v;
                let cell = |p: f32, low: f32, high: f32, side: usize| {
                    (((p - low) / (high - low) * side as f32) as usize).min(side - 1)
                };
                let x = cell(of(a.x, b.x, c.x), low.x, high.x, columns);
                let y = cell(of(a.y, b.y, c.y), low.y, high.y, rows);
                let first = 2 + y * columns + x;
                let [from, to] = [first, first + 1].map(|w| words[w] as usize - at);
                assert!(
                    words[from..to].contains(&(n as u32)),
                    "triangle {n} is not in cell {x}, {y} of {columns} by {rows}"
                );
            }
        }
    }
}

/// A square of `n` by `n` quads.
fn sheet(n: u16) -> MeshPart {
    let points: Vec<_> = (0..(n + 1) * (n + 1))
        .map(|i| Vec2::new(f32::from(i % (n + 1)), f32::from(i / (n + 1))))
        .collect();
    let corner = |i: u16| i / n * (n + 1) + i % n;
    let indices: Vec<_> = (0..n * n)
        .flat_map(|i| [0, 1, n + 1, n + 1, 1, n + 2].map(|c| corner(i) + c))
        .collect();
    let uvs = points.clone();
    MeshPart::new(Region::Cell(0), points, uvs, indices)
}

#[test]
fn a_cell_has_few_of_a_mask_s_triangles() {
    for (part, most) in [(sheet(8), 18), (sheet(24), 18), (strip(30), 18)] {
        let words = grid(&part, 0);
        let starts = &words[2..3 + (words[0] * words[1]) as usize];
        let found = starts.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        let of = part.indices.len() / 3;
        assert!(found <= most, "a cell has {found} of {of} triangles");
    }
}
