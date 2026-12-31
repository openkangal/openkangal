// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections, the cut-away solid and surfaces of equal value.

mod common;

use common::*;
use glam::DVec3;
use kangal_field::FieldKind;
use kangal_post::*;

fn plane(point: [f64; 3], normal: [f64; 3]) -> Plane {
    Plane::new(point.into(), normal.into()).unwrap()
}

fn quadratic(p: DVec3) -> f64 {
    p.x * p.x - p.x * p.y + 0.5 * p.z * p.z + p.y
}

#[test]
fn a_section_lies_in_its_plane_with_exact_values() {
    let model = slanted_block(true);
    let field = scalar(&model, quadratic);
    let cut = plane([2.0, 1.0, 1.4], [0.4, -0.3, 1.0]);
    let section = Section::new(&model, cut);
    let patch = section
        .sheet()
        .paint(&model, &field, Quantity::Component(0))
        .unwrap();
    assert!(!patch.triangles.is_empty());
    for (p, value) in patch.points.iter().zip(&patch.values) {
        assert!(cut.height(*p).abs() < 1e-9);
        close(*value, quadratic(*p), 1e-8);
    }
    for t in &patch.triangles {
        let [a, b, c] = t.map(|i| patch.points[i as usize]);
        assert!((b - a).cross(c - a).dot(cut.normal()) > -1e-12);
    }
    assert!(
        Section::new(&model, plane([0.0, 0.0, 9.0], [0.0, 0.0, 1.0]))
            .sheet()
            .is_empty()
    );
}

/// Planes level with the block's z, between nodes, through nodes, and along
/// its bottom and top faces.
#[test]
fn sections_have_the_right_area_and_outline_wherever_they_lie() {
    for parabolic in [false, true] {
        let model = slanted_block(parabolic);
        for z in [0.0, 0.3, 0.7, 1.3, 1.9, 2.6, 3.0] {
            for up in [1.0, -1.0] {
                let section = Section::new(&model, plane([0.0, 0.0, z], [0.0, 0.0, up]));
                close(section.sheet().area(), 8.0, 1e-9);
                let outline = section.sheet().outline();
                assert_eq!(outline.len(), 1, "z = {z}");
                // Signed area by the outline: it runs round the normal.
                let border = &outline[0];
                let sum: DVec3 = (0..border.len())
                    .map(|i| border[i].cross(border[(i + 1) % border.len()]))
                    .sum();
                close(0.5 * sum.z * up, 8.0, 1e-9);
            }
        }
    }
}

#[test]
fn a_hollow_section_has_two_outlines() {
    // A block without its middle: a frame, 3 x 3 cells less the centre one.
    let grid = [0.0, 1.0, 2.0, 3.0];
    let mut mesh = kangal_field::generate::box_tet4(&grid, &grid, &[0.0, 1.0]);
    let nodes = mesh.nodes.clone();
    let block = &mut mesh.blocks[0];
    let kept: Vec<u32> = block
        .conn
        .chunks(4)
        .filter(|tet| {
            let centre: DVec3 = tet
                .iter()
                .map(|&n| 0.25 * DVec3::from(nodes[n as usize]))
                .sum();
            let middle = |x: f64| x > 1.0 && x < 2.0;
            !(middle(centre.x) && middle(centre.y))
        })
        .flatten()
        .copied()
        .collect();
    block.conn = kept;
    let model = model(mesh);
    let section = Section::new(&model, plane([0.0, 0.0, 0.5], [0.0, 0.0, 1.0]));
    close(section.sheet().area(), 8.0, 1e-12);
    assert_eq!(section.sheet().outline().len(), 2);
}

#[test]
fn a_curved_solid_is_cut_in_its_true_shape() {
    let model = quarter_tube();
    let quarter_ring = 0.75 * std::f64::consts::PI;
    let level = Section::new(&model, plane([0.0, 0.0, 0.3], [0.0, 0.0, 1.0]));
    // Chords of the sections of parabolic faces: 0.1 % short at most.
    close(level.sheet().area(), quarter_ring, 0.01);
    let cut = plane([1.2, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let upright = Section::new(&model, cut);
    for p in upright.sheet().plain().points {
        assert!(cut.height(p).abs() < 1e-12);
    }
    close(upright.sheet().area(), (4.0f64 - 1.44).sqrt(), 5e-3);
}

#[test]
fn the_cut_away_solid_is_closed() {
    let model = slanted_block(true);
    // The block keeps the volume below z: 8 z, also on element faces.
    for z in [0.3, 0.7, 1.9, 2.95, 3.0, 5.0] {
        let part = cut_away(&model, plane([0.0, 0.0, z], [0.0, 0.0, 1.0]));
        let (skin, cap) = (part.skin.plain(), part.cap.plain());
        close(volume(&[&skin, &cap]), 8.0 * z.min(3.0), 1e-9);
    }
    // Nothing is behind a plane along the bottom.
    let nothing = cut_away(&model, plane([0.0; 3], [0.0, 0.0, 1.0]));
    assert!(nothing.skin.is_empty() && nothing.cap.is_empty());
    // Two halves by an oblique plane make the whole.
    let cut = plane([2.0, 1.0, 1.4], [0.4, -0.3, 1.0]);
    let back = Plane::new(cut.point(), -cut.normal()).unwrap();
    let sum: f64 = [cut, back]
        .iter()
        .map(|&side| {
            let part = cut_away(&model, side);
            volume(&[&part.skin.plain(), &part.cap.plain()])
        })
        .sum();
    close(sum, 24.0, 1e-9);
}

#[test]
fn whole_elements_behind_a_plane() {
    let model = slanted_block(false);
    let all = elements_behind(&model, plane([0.0, 0.0, 9.0], [0.0, 0.0, 1.0]));
    close(volume(&[&all.plain()]), 24.0, 1e-9);
    // The layer below z = 0.7 is whole; no element of the next one is.
    let layer = elements_behind(&model, plane([0.0, 0.0, 0.7], [0.0, 0.0, 1.0]));
    close(volume(&[&layer.plain()]), 8.0 * 0.7, 1e-9);
    let none = elements_behind(&model, plane([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]));
    assert!(none.is_empty());
}

#[test]
fn surfaces_of_equal_value() {
    let model = slanted_block(true);
    // A plane field on element faces and between them.
    let height = scalar(&model, |p| p.z);
    for level in [0.4, 0.7] {
        let sheet = iso_surface(&model, &height, Quantity::Component(0), level).unwrap();
        close(sheet.area(), 8.0, 1e-9);
    }
    // A sphere around the middle: points exact, turned to larger values.
    let middle = DVec3::new(2.3, 1.3, 1.5);
    let square = scalar(&model, |p| p.distance_squared(middle));
    let sheet = iso_surface(&model, &square, Quantity::Component(0), 0.64).unwrap();
    let patch = sheet.plain();
    for p in &patch.points {
        close(p.distance(middle), 0.8, 1e-10);
    }
    assert!(sheet.outline().is_empty());
    let sphere = 4.0 / 3.0 * std::f64::consts::PI * 0.8f64.powi(3);
    let inside = volume(&[&patch]);
    assert!(inside > 0.4 * sphere && inside < sphere, "{inside}");

    // An equivalent stress, between the nodes too.
    let beam = beam();
    let sheet = iso_surface(&beam.model, &beam.stress, Quantity::VonMises, 25.0).unwrap();
    let points = sheet.plain().points;
    assert!(!points.is_empty());
    for p in points {
        close(von_mises(&beam_stress(p)), 25.0, 1e-8);
    }

    let per_element = ResultField::new(
        &model,
        info("element"),
        Location::Element,
        FieldKind::Scalar,
        vec![1.0; model.element_count()],
    )
    .unwrap();
    assert!(iso_surface(&model, &per_element, Quantity::Component(0), 1.0).is_err());
}

/// Two legs side by side: one plane, two pieces, each with its own area.
#[test]
fn a_plane_through_two_legs_gives_two_pieces() {
    let mut mesh =
        kangal_field::generate::box_tet4(&[0.0, 1.0, 3.0, 5.0], &[0.0, 1.0], &[0.0, 1.0, 2.0, 3.0]);
    let nodes = mesh.nodes.clone();
    let block = &mut mesh.blocks[0];
    // The web between the legs begins at z = 2.
    let stays = |tet: &&[u32]| {
        let centre: DVec3 = tet
            .iter()
            .map(|&n| 0.25 * DVec3::from(nodes[n as usize]))
            .sum();
        !(centre.x > 1.0 && centre.x < 3.0 && centre.z < 2.0)
    };
    block.conn = block
        .conn
        .chunks(4)
        .filter(stays)
        .flatten()
        .copied()
        .collect();
    let model = model(mesh);
    // Close below the web, where elements of both legs may share its nodes.
    let low = Section::new(&model, plane([0.0, 0.0, 1.9], [0.0, 0.0, 1.0]));
    let mut pieces = low.pieces();
    pieces.sort_by(|a, b| a.sheet().area().total_cmp(&b.sheet().area()));
    assert_eq!(pieces.len(), 2);
    close(pieces[0].sheet().area(), 1.0, 1e-12);
    close(pieces[1].sheet().area(), 2.0, 1e-12);
    let middle = pieces[1].middle().unwrap();
    assert!(middle.distance(DVec3::new(4.0, 0.5, 1.9)) < 1e-12);
    close(pieces[1].distance(DVec3::new(2.0, 0.5, 1.9)), 1.0, 1e-12);
    let high = Section::new(&model, plane([0.0, 0.0, 2.5], [0.0, 0.0, 1.0]));
    assert_eq!(high.pieces().len(), 1);
}

/// The surface and the volume of a ball in a cube of side 2, `n` cells a side,
/// over the true ones.
fn ball(n: usize) -> [f64; 2] {
    let side = kangal_field::generate::linspace(-1.0, 1.0, n);
    let model = model(kangal_field::generate::box_tet4(&side, &side, &side));
    let count = model.node_count() as u32;
    let off: Vec<f64> = (0..count).map(|i| model.node(i).length() - 0.8).collect();
    let field = ResultField::new(
        &model,
        info("distance"),
        Location::Node,
        FieldKind::Scalar,
        off.clone(),
    )
    .unwrap();
    let area = iso_surface(&model, &field, Quantity::Component(0), 0.0).unwrap();
    let held = over_volume(&model, &vec![1.0; off.len()], Some(&off)).unwrap();
    close(held.mean().unwrap(), 1.0, 1e-12);
    let pi = std::f64::consts::PI;
    let own = [area.area(), held.volume];
    let true_ones = [4.0 * pi * 0.64, 4.0 / 3.0 * pi * 0.512];
    std::array::from_fn(|k| own[k] / true_ones[k] - 1.0)
}

/// Both come out a little too small, by the square of the size.
#[test]
fn a_ball_has_its_surface_and_volume() {
    let (coarse, fine) = (ball(16), ball(32));
    assert!(fine[0] < 0.0 && fine[0] > -0.002, "{fine:?}");
    assert!(fine[1] < 0.0 && fine[1] > -0.004, "{fine:?}");
    for k in 0..2 {
        let better = coarse[k] / fine[k];
        assert!((3.7..4.3).contains(&better), "{better}");
    }
}

#[test]
fn a_volume_adds_up_with_and_without_a_level() {
    for parabolic in [false, true] {
        let model = slanted_block(parabolic);
        let count = model.node_count() as u32;
        let height: Vec<f64> = (0..count).map(|i| model.node(i).z).collect();
        let all = over_volume(&model, &height, None).unwrap();
        close(all.volume, 24.0, 1e-10);
        close(all.mean().unwrap(), 1.5, 1e-10);
        let low: Vec<f64> = height.iter().map(|z| z - 1.0).collect();
        let part = over_volume(&model, &height, Some(&low)).unwrap();
        close(part.volume, 8.0, 1e-10);
        close(part.mean().unwrap(), 0.5, 1e-10);
        assert!(over_volume(&model, &height[1..], None).is_err());
    }
}
