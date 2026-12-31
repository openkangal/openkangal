// SPDX-License-Identifier: AGPL-3.0-or-later
//! The filled cut read back from the GPU: a cut face is opaque, lies in the
//! plane, and is seen from the side taken away only.

use super::resize_tests::{draw, picture, state};
use super::*;
use glam::{Mat4, Vec3};

const SIZE: [u32; 2] = [200, 200];
/// The colours of two bodies and of the skins and edges within them.
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// The walls of a box; `hollow`: seen from within, as those of a cavity.
fn walls(lo: [f32; 3], hi: [f32; 3], color: [f32; 4], hollow: bool) -> Vec<MeshVertex> {
    let points: Vec<Vec3> = box_triangles([lo.into(), hi.into()]).collect();
    (points.chunks(3))
        .flat_map(|t| match hollow {
            true => [t[0], t[2], t[1]],
            false => [t[0], t[1], t[2]],
        })
        .map(|p| MeshVertex {
            position: p.to_array(),
            normal: [0.0, 0.0, 1.0],
            color,
            layer: 0.0,
        })
        .collect()
}

/// The picture of `bodies` within 10 of the origin, seen from z, or turned
/// half round and seen from the back, what is above z = 0 taken away.
fn cut_open(
    rs: &egui_wgpu::RenderState,
    bodies: &[(Vec<MeshVertex>, [f32; 4])],
    edges: Vec<LineVertex>,
    from_behind: bool,
) -> Vec<[u8; 4]> {
    let turn = match from_behind {
        true => Mat4::from_rotation_y(std::f32::consts::PI),
        false => Mat4::IDENTITY,
    };
    let onto = Mat4::from_translation(Vec3::new(0.0, 0.0, 0.5))
        * Mat4::from_scale(Vec3::new(0.1, 0.1, -0.05));
    let slack = 1e-5;
    let mut uniforms = Uniforms {
        view_proj: (onto * turn).to_cols_array_2d(),
        view_rot: turn.to_cols_array_2d(),
        screen: [SIZE[0] as f32, SIZE[1] as f32, 1.0, 1.0],
        cut: [1.0, 0.0, 0.0, slack],
        tone: [1.0, 0.0, 0.0, 0.0],
        ..Uniforms::default()
    };
    uniforms.cuts = [[0.0, 0.0, 0.0, 1.0]; 3];
    uniforms.cuts[0] = [0.0, 0.0, 1.0, slack];
    let (mut faces, mut vertices, mut fills) = (Vec::new(), Vec::new(), Vec::new());
    for (walls, color) in bodies {
        let vertex = |p: Vec3| MeshVertex {
            position: p.to_array(),
            normal: [0.0, 0.0, 1.0],
            color: *color,
            layer: 0.0,
        };
        let from = vertices.len();
        let square = [
            (-9.0, -9.0),
            (9.0, -9.0),
            (9.0, 9.0),
            (-9.0, -9.0),
            (9.0, 9.0),
            (-9.0, 9.0),
        ];
        vertices.extend(square.map(|(x, y)| vertex(Vec3::new(x, y, 0.0))));
        let to = vertices.len();
        let around = [Vec3::splat(-9.5), Vec3::splat(9.5)];
        vertices.extend(box_triangles(around).map(vertex));
        fills.push(Fill {
            preview: false,
            walls: faces.len()..faces.len() + walls.len(),
            faces: from..to,
            around: to..vertices.len(),
        });
        faces.extend_from_slice(walls);
    }
    let frame = Frame {
        uniforms,
        layers: Layers {
            faces: true,
            edges: true,
            cut: true,
            caps: true,
            ..Layers::default()
        },
        size: SIZE,
        faces: Arc::new(faces),
        edges: Arc::new(edges),
        fills: Fills {
            vertices: Arc::new(vertices),
            bodies: Arc::new(fills),
        },
        ..Frame::default()
    };
    draw(rs, Arc::new(frame));
    picture(rs, SIZE)
}

/// The pixel at a place of the model, seen from z.
fn at(seen: &[[u8; 4]], x: f32, y: f32) -> [u8; 4] {
    let place = |v: f32| ((v / 10.0 + 1.0) * 100.0) as usize;
    seen[place(-y) * SIZE[0] as usize + place(x)]
}

fn is(p: [u8; 4], color: [f32; 4]) -> bool {
    (0..3).all(|k| (p[k] > 90) == (color[k] > 0.5)) && p[3] == 255
}

/// A block with a hollow below the plane and one the plane opens, a pin in
/// it, and an edge between the plane and the far wall.
#[test]
fn nothing_within_the_material_shows_through_the_cut() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let mut block = walls([-8.0, -8.0, -8.0], [8.0, 8.0, 8.0], RED, false);
    block.extend(walls([-6.0, -6.0, -6.0], [-2.0, -2.0, -3.0], BLUE, true));
    block.extend(walls([2.0, 2.0, -5.0], [6.0, 6.0, 5.0], BLUE, true));
    let pin = walls([3.0, 3.0, -5.0], [5.0, 5.0, 5.0], GREEN, false);
    let edge = [[-7.0, 4.0, -4.0], [1.0, 4.0, -4.0]];
    let edges = edge.map(|position| LineVertex {
        position,
        color: BLUE,
    });
    let bodies = [(block, RED), (pin, GREEN)];
    let seen = cut_open(&rs, &bodies, edges.to_vec(), false);
    for (x, y) in [(-4.0, -4.0), (-4.0, 4.0), (-7.0, 0.0), (0.0, -7.0)] {
        assert!(is(at(&seen, x, y), RED), "{x}, {y}: {:?}", at(&seen, x, y));
    }
    assert!(is(at(&seen, 4.0, 4.0), GREEN), "the pin is cut as well");
    assert!(is(at(&seen, 2.5, 4.0), BLUE), "into the open hollow");
    let blue = seen.iter().filter(|p| is(**p, BLUE)).count();
    // The open hollow is 40 by 40 pixels, the pin in it 20 by 20.
    assert!((1_100..=1_300).contains(&blue), "{blue}");
}

#[test]
fn of_parts_that_overlap_the_first_is_seen_and_no_fill_from_behind() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    // They share the wall at x = 0, and the third lies in both.
    let left = walls([-8.0, -4.0, -8.0], [0.0, 4.0, 8.0], RED, false);
    let right = walls([0.0, -4.0, -8.0], [8.0, 4.0, 8.0], GREEN, false);
    let across = walls([-4.0, -8.0, -4.0], [4.0, 8.0, 4.0], BLUE, false);
    let bodies = [(left, RED), (right, GREEN), (across, BLUE)];
    let seen = cut_open(&rs, &bodies, Vec::new(), false);
    let count = |c: [f32; 4]| seen.iter().filter(|p| is(**p, c)).count();
    // Eight by eight, and what is left of the third above and below.
    for (color, area) in [(RED, 6_400), (GREEN, 6_400), (BLUE, 6_400)] {
        assert!(
            count(color).abs_diff(area) < 250,
            "{color:?}: {}",
            count(color)
        );
    }
    // From behind their skins: the fills, of another colour, are not there.
    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    let bodies = bodies.map(|(walls, _)| (walls, WHITE));
    let behind = cut_open(&rs, &bodies, Vec::new(), true);
    assert!(!behind.iter().any(|p| is(*p, WHITE)));
    // One wall left out, as a fault of a mesh would have it: a hole, no fill.
    let mut open = walls([-8.0, -4.0, -8.0], [8.0, 4.0, 8.0], RED, false);
    open.drain(..6);
    let seen = cut_open(&rs, &[(open, WHITE)], Vec::new(), true);
    assert!(!seen.iter().any(|p| is(*p, WHITE)));
}

/// A body that ends in the plane: the kept one shows its skin, of the one
/// taken away nothing is left.
#[test]
fn a_face_in_the_plane_itself_is_skin() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let kept = walls([-8.0, -4.0, -8.0], [-2.0, 4.0, 0.0], RED, false);
    let gone = walls([2.0, -4.0, 0.0], [8.0, 4.0, 8.0], GREEN, false);
    let seen = cut_open(&rs, &[(kept, BLUE), (gone, BLUE)], Vec::new(), false);
    assert!(is(at(&seen, -5.0, 0.0), RED), "{:?}", at(&seen, -5.0, 0.0));
    assert_eq!(at(&seen, 5.0, 0.0)[3], 0);
    assert!(!seen.iter().any(|p| is(*p, BLUE)));
}
