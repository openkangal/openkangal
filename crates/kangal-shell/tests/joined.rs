// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shells, beams and solids in one model, and the view of a shell as a body.

use glam::DVec3;
use kangal_shell::grid::{grid, Cells};
use kangal_shell::*;
use std::f64::consts::PI;

const STEEL: (f64, f64, f64) = (210_000.0, 0.3, 7.85e-9);

/// A strip half shell, half solid, bends as one beam; its view as a body has
/// the stress of the beam on its upper side.
#[test]
fn a_shell_goes_on_as_a_solid() {
    let (length, width, t) = (100.0, 10.0, 5.0);
    let steps =
        |n: usize, by: f64| -> Vec<f64> { (0..=n).map(|i| by * i as f64 / n as f64).collect() };
    let mut mesh =
        kangal_field::generate::box_tet4(&steps(16, 0.5 * length), &steps(3, width), &steps(2, t))
            .to_tet10();
    mesh.map_nodes(|[x, y, z]| [x + 0.5 * length, y, z - 0.5 * t]);
    let mut m = Model {
        layers: vec![Layers::even(t, Ply::even(STEEL.0, 0.0, 0.0))],
        ..Model::default()
    };
    let id = grid(
        &mut m,
        [10, 2],
        Cells::Quads,
        0,
        |_| DVec3::X,
        |s, u| DVec3::new(0.5 * length * s, width * u, 0.0),
    )
    .unwrap();
    m.solids.push(Solid {
        mesh,
        material: kangal_fe::Material {
            e: STEEL.0,
            nu: 0.0,
        },
        density: 0.0,
        free: 0.0,
    });
    let nodes = |x: f64| -> Vec<Place> {
        let all = m.solids[0].mesh.nodes.iter().enumerate();
        all.filter(|(_, p)| (p[0] - x).abs() < 1e-9)
            .map(|(n, _)| Place::Solid {
                body: 0,
                node: n as u32,
            })
            .collect()
    };
    let (joint, end) = (nodes(0.5 * length), nodes(length));
    let edge: Vec<u32> = (0..3).map(|j| id[10 + 11 * j]).collect();
    m.links = places_to_edge(&m, &edge, &joint, 0.5 * t).unwrap();
    m.hold_where(|p| p.x == 0.0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    let tip = m.points.len() as u32;
    m.points.push(DVec3::new(length, 0.5 * width, 0.0));
    m.links.extend(point_to_places(tip, &end, Joint::Mean));
    let load = Load::Force {
        place: Place::Point(tip),
        force: DVec3::Z * -10.0,
        moment: DVec3::ZERO,
    };
    let r = m.rest(&[vec![load]], &|| false).unwrap().remove(0);
    let i = width * t.powi(3) / 12.0;
    let bent = 10.0 * length.powi(3) / (3.0 * STEEL.0 * i);
    let want = bent + 10.0 * length / (5.0 / 6.0 * 0.5 * STEEL.0 * width * t);
    let got = -r.at(Place::Point(tip)).unwrap()[0].z;
    println!("{got} for {want}");
    assert!((got / want - 1.0).abs() < 0.01);
    assert!(r.unbalanced < 1e-7);

    let body = view::shells_as_solid(&m, &r).unwrap().unwrap();
    let volume: f64 = kangal_field::element_volumes(&body).iter().sum();
    assert!((volume / (0.5 * length * width * t) - 1.0).abs() < 1e-9);
    let stress = &body.fields["stress"].data;
    let n = body
        .nodes
        .iter()
        .position(|p| p[0] == 0.0 && p[2] > 2.0 && (p[1] - 5.0).abs() < 1e-9)
        .unwrap();
    let want = 10.0 * length * 0.5 * t / i;
    println!("{} for {want}", stress[6 * n]);
    assert!((stress[6 * n] / want - 1.0).abs() < 0.02);
}

/// A cantilever of a solid, a shell and a beam, one after the other, bends and
/// stretches as one bar.
#[test]
fn three_kinds_make_one_bar() {
    let (third, width, t) = (50.0, 10.0, 5.0);
    let ply = Ply::even(STEEL.0, 0.0, 0.0);
    let steps =
        |n: usize, by: f64| -> Vec<f64> { (0..=n).map(|i| by * i as f64 / n as f64).collect() };
    let mut mesh =
        kangal_field::generate::box_tet4(&steps(16, third), &steps(3, width), &steps(2, t))
            .to_tet10();
    mesh.map_nodes(|[x, y, z]| [x, y, z - 0.5 * t]);
    let mut m = Model {
        layers: vec![Layers::even(t, ply)],
        bars: vec![Bar::new(
            Profile::Bar { height: t, width }.section().unwrap(),
            &ply,
        )],
        ..Model::default()
    };
    let id = grid(
        &mut m,
        [10, 2],
        Cells::Quads,
        0,
        |_| DVec3::X,
        |s, u| DVec3::new(third * (1.0 + s), width * u, 0.0),
    )
    .unwrap();
    let mut joint = Vec::new();
    for (n, p) in mesh.nodes.iter().enumerate() {
        let place = Place::Solid {
            body: 0,
            node: n as u32,
        };
        if p[0] == 0.0 {
            for unknown in [X, Y, Z] {
                m.holds.push(Hold {
                    place,
                    unknown,
                    value: 0.0,
                });
            }
        } else if (p[0] - third).abs() < 1e-9 {
            joint.push(place);
        }
    }
    m.solids.push(Solid {
        mesh,
        material: kangal_fe::Material {
            e: STEEL.0,
            nu: 0.0,
        },
        density: 0.0,
        free: 0.0,
    });
    let edge = |i: usize| -> Vec<u32> { (0..3).map(|j| id[i + 11 * j]).collect() };
    m.links = places_to_edge(&m, &edge(0), &joint, 0.5 * t).unwrap();
    let start = m.points.len() as u32;
    m.points.push(DVec3::new(2.0 * third, 0.5 * width, 0.0));
    m.points.push(DVec3::new(3.0 * third, 0.5 * width, 0.0));
    m.beams.push(Beam {
        ends: [start, start + 1],
        bar: 0,
        up: DVec3::Z,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    });
    let far: Vec<Place> = edge(10).into_iter().map(Place::Point).collect();
    m.links.extend(point_to_places(start, &far, Joint::Stiff));
    let load = Load::Force {
        place: Place::Point(start + 1),
        force: DVec3::new(1000.0, 0.0, -10.0),
        moment: DVec3::ZERO,
    };
    let r = m.rest(&[vec![load]], &|| false).unwrap().remove(0);
    let length = 3.0 * third;
    let (area, i) = (width * t, width * t.powi(3) / 12.0);
    let sag = 10.0 * length.powi(3) / (3.0 * STEEL.0 * i)
        + 10.0 * length / (5.0 / 6.0 * 0.5 * STEEL.0 * area);
    let long = 1000.0 * length / (STEEL.0 * area);
    let u = r.at(Place::Point(start + 1)).unwrap()[0];
    println!("{} for {sag}, {} for {long}", -u.z, u.x);
    assert!((-u.z / sag - 1.0).abs() < 0.01);
    assert!((u.x / long - 1.0).abs() < 0.01);
    assert!((r.support + DVec3::new(1000.0, 0.0, -10.0)).length() < 1e-4);
    assert!(r.unbalanced < 1e-7 && r.remainder < 1e-7);

    let skin = view::beam_skin(&m, r.values(), &r.beams, 4).unwrap();
    let most = skin.stress.iter().fold(0.0f64, |a, s| a.max(*s));
    let want = 1000.0 / area + 10.0 * third * 0.5 * t / i;
    assert!((most / want - 1.0).abs() < 1e-6, "{most} for {want}");
    // Pressed it buckles as one strut, held at one end.
    let press = Load::Force {
        place: Place::Point(start + 1),
        force: DVec3::NEG_X,
        moment: DVec3::ZERO,
    };
    let b = m.buckle(&[press], 2, &|| false).unwrap();
    let want = PI * PI * STEEL.0 * i / (4.0 * length * length);
    println!("buckles at {} for {want}", b.modes[0].factor);
    assert!((b.modes[0].factor / want - 1.0).abs() < 0.01);
    assert!(b.modes[0].remainder < 1e-4 && b.complete);
}
