// SPDX-License-Identifier: AGPL-3.0-or-later
//! What cells with four corners are good for: very thin walls curved both ways,
//! where flat triangles hinder the bending.

use glam::{DVec2, DVec3};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_kernel::fillet::fillet;
use kangal_kernel::revolve::revolve;
use kangal_kernel::shell::{shell, ShellSpec};
use kangal_midsurface::{midsurface, Cells, Midsurface, Thin};
use kangal_shell::*;
use kangal_volmesh::MeshOptions;
use std::f64::consts::PI;

fn meshed(solid: &Solid, size: f64, cells: Cells) -> Midsurface {
    let thin = Thin {
        cells,
        ..Thin::default()
    };
    midsurface(solid, &MeshOptions::new(size), &thin).unwrap()
}

/// The first of a falling row of sizes from which on all errors are under 1 %,
/// as a number of points.
fn points_for_one_percent(all: &[(usize, f64)]) -> Option<usize> {
    let good = all.iter().rev().take_while(|(_, e)| e.abs() < 0.01);
    good.last().map(|(n, _)| *n)
}

/// A quarter of the half ball with a hole of 18 degrees, ten times as large as
/// in `kangal_shell::cases`: radius 100, thickness 0.4.
pub fn ball() -> Solid {
    let at = |r: f64, a: f64| DVec2::new(r * a.cos(), r * a.sin());
    let (low, high, top) = (99.8, 100.2, 72f64.to_radians());
    let arc = |r: f64| Curve2::Arc {
        center: DVec2::ZERO,
        start: at(r, 0.0),
        end: at(r, top),
    };
    let line = |a: DVec2, b: DVec2| Curve2::Line { a, b };
    let curves = [
        arc(low),
        arc(high),
        line(at(low, 0.0), at(high, 0.0)),
        line(at(low, top), at(high, top)),
    ];
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regions = regions(&find_loops(&curves, 1e-9));
    revolve(&plane, &regions, DVec2::ZERO, DVec2::Y, 0.5 * PI)
        .unwrap()
        .0
}

fn ball_error(m: &Midsurface) -> f64 {
    let steel = Ply::even(6.825e7, 0.3, 0.0);
    let mut model = m.model(steel, |_| DVec3::Z).unwrap();
    // Which of both ends the quarter lies between: along x, and +y or -y.
    let side = model.points.iter().map(|p| p.y).sum::<f64>().signum();
    model.hold_where(|p| p.y.abs() < 1e-6, &[Y, TURN_X, TURN_Z]);
    model.hold_where(|p| p.x.abs() < 1e-6, &[X, TURN_Y, TURN_Z]);
    let nearest = |model: &Model, to: DVec3| {
        let all = model.points.iter().enumerate();
        let best = all.min_by(|a, b| a.1.distance(to).total_cmp(&b.1.distance(to)));
        best.unwrap().0 as u32
    };
    let (one, two) = (DVec3::X * 100.0, DVec3::Y * (100.0 * side));
    let between = nearest(&model, (one + two).normalize() * 100.0);
    model.hold(between, &[Z]);
    let ends = [(one, DVec3::X), (two, DVec3::Y * -side)];
    let loads = ends.map(|(at, force)| Load::Force {
        place: Place::Point(nearest(&model, at)),
        force,
        moment: DVec3::ZERO,
    });
    let r = model.rest(&[loads.to_vec()], &|| false).unwrap().remove(0);
    r.at(Place::Point(nearest(&model, one))).unwrap()[0].x / 0.00936 - 1.0
}

#[test]
fn a_ball_takes_fewer_quads_than_triangles() {
    let solid = ball();
    let mut needed = Vec::new();
    for kind in [Cells::Triangles, Cells::Quads] {
        let mut all = Vec::new();
        for size in [20.0, 14.0, 10.0, 7.0, 5.0] {
            let m = meshed(&solid, size, kind);
            let error = ball_error(&m);
            println!(
                "{kind:?} {size}: {} cells, {} points, {:.2} %, {:?}",
                m.cells.len(),
                m.points.len(),
                100.0 * error,
                m.shape()
            );
            all.push((m.points.len(), error));
        }
        needed.push(points_for_one_percent(&all));
        println!("{kind:?}: {:?} points for 1 %", needed.last().unwrap());
    }
    let quads = needed[1].expect("quads reach 1 %");
    assert!(needed[0].is_none_or(|t| 4 * quads < t), "{needed:?}");
}

/// A pressed cover, 160 by 100 and 20 high, 0.8 thick, with rounded corners and
/// a round to its top; open below.
pub fn cover() -> Solid {
    let outline = |w: f64, h: f64, r: f64| {
        let line = |a: [f64; 2], b: [f64; 2]| Curve2::Line {
            a: DVec2::from_array(a),
            b: DVec2::from_array(b),
        };
        let arc = |c: [f64; 2], a: [f64; 2], b: [f64; 2]| Curve2::Arc {
            center: DVec2::from_array(c),
            start: DVec2::from_array(a),
            end: DVec2::from_array(b),
        };
        vec![
            line([r, 0.0], [w - r, 0.0]),
            arc([w - r, r], [w - r, 0.0], [w, r]),
            line([w, r], [w, h - r]),
            arc([w - r, h - r], [w, h - r], [w - r, h]),
            line([w - r, h], [r, h]),
            arc([r, h - r], [r, h], [0.0, h - r]),
            line([0.0, h - r], [0.0, r]),
            arc([r, r], [0.0, r], [r, 0.0]),
        ]
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let regions = regions(&find_loops(&outline(160.0, 100.0, 25.0), 1e-9));
    let block = prism(&plane, &regions, 0.0, 20.0).0;
    let above = |s: &Solid, z: f64| {
        let flat = |n: &usize| {
            let f = &s.faces[*n];
            let uv = f.surface.project(DVec3::new(80.0, 50.0, z));
            f.surface.eval(uv).distance(DVec3::new(80.0, 50.0, z)) < 1e-9
                && f.normal(uv).z.abs() > 0.999
        };
        (0..s.faces.len()).find(flat).unwrap()
    };
    let edges: Vec<usize> = (0..block.edges.len())
        .filter(|e| {
            let ends = [block.edges[*e].start, block.edges[*e].end];
            ends.iter()
                .all(|v| (block.vertices[*v].z - 20.0).abs() < 1e-9)
        })
        .collect();
    let round = fillet(&block, &edges, 10.0).unwrap().solid;
    let open = above(&round, 0.0);
    let spec = ShellSpec::new(0.8, 0.0).with_removed(vec![open]);
    shell(&round, &spec).unwrap().solid
}

/// Pressure on all sides of the cover, held at its rim: the sag of the middle
/// and the energy.
fn cover_answer(m: &Midsurface) -> [f64; 2] {
    let steel = Ply::even(210_000.0, 0.3, 0.0);
    let mut model = m.model(steel, |_| DVec3::X).unwrap();
    model.hold_where(|p| p.z.abs() < 1e-6, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    let middle = DVec3::new(80.0, 50.0, 19.6);
    // Out of the material is up on the leading side or down.
    let loads: Vec<Load> = (0..model.shells.len())
        .map(|shell| {
            let c = &model.shells[shell];
            let x: Vec<DVec3> = (c.corners().iter())
                .map(|p| model.points[*p as usize])
                .collect();
            let up = (x[1] - x[0]).cross(x[2] - x[0]);
            let out = x[0] - DVec3::new(80.0, 50.0, 0.0);
            Load::Pressure {
                shell,
                pressure: -0.01 * up.dot(out).signum(),
            }
        })
        .collect();
    let r = model.rest(&[loads], &|| false).unwrap().remove(0);
    // The middle is no point of the mesh: a smooth fit over the near ones.
    let near: Vec<(DVec3, f64)> = (0..model.points.len() as u32)
        .map(|p| {
            (
                model.points[p as usize],
                r.at(Place::Point(p)).unwrap()[0].z,
            )
        })
        .filter(|(x, _)| x.distance(middle) < 15.0)
        .collect();
    let low = near.iter().map(|(_, u)| *u).fold(0.0, f64::min);
    [low, r.energy]
}

#[test]
fn a_pressed_cover_takes_fewer_quads_than_triangles() {
    let solid = cover();
    let want = cover_answer(&meshed(&solid, 2.5, Cells::Quads));
    println!("reference: {want:?}");
    let mut needed = Vec::new();
    for kind in [Cells::Triangles, Cells::Quads] {
        let mut all = Vec::new();
        for size in [7.0, 5.0, 3.5] {
            let m = meshed(&solid, size, kind);
            let got = cover_answer(&m);
            let error = got[1] / want[1] - 1.0;
            println!(
                "{kind:?} {size}: {} cells, {} points, sag {:.2} %, energy {:.2} %, volume {:.4}, {:?}",
                m.cells.len(),
                m.points.len(),
                100.0 * (got[0] / want[0] - 1.0),
                100.0 * error,
                m.volume,
                m.shape()
            );
            all.push((m.points.len(), error));
        }
        needed.push(points_for_one_percent(&all));
        println!("{kind:?}: {:?} points for 1 %", needed.last().unwrap());
    }
    let quads = needed[1].expect("quads reach 1 %");
    assert!(needed[0].is_none_or(|t| 5 * quads < 4 * t), "{needed:?}");
}

/// A face as the shell itself: every point stays on it, the grid covers it and
/// the top looks out of the solid.
#[test]
fn a_face_is_meshed_as_it_is() {
    let solid = ball();
    let mesh = MeshOptions::new(12.0);
    let outer = (0..solid.faces.len())
        .find(|f| {
            let own = &solid.faces[*f];
            let at = DVec3::new(100.2, 0.0, 0.0);
            own.surface.closest(at).1.distance(at) < 1e-6
                && own.normal(own.surface.project(at)).dot(DVec3::X) > 0.9
        })
        .unwrap();
    let m = kangal_midsurface::on_faces(&solid, &[outer], &mesh, Cells::Quads).unwrap();
    assert!(m.points.iter().all(|p| (p.length() - 100.2).abs() < 1e-6));
    assert!(m.cells.iter().all(|c| c.is_quad()));
    assert!(m.tops.iter().all(|f| *f == outer) && m.ties.is_empty());
    for t in &m.triangles {
        let [a, b, c] = t.map(|p| m.points[p as usize]);
        assert!((b - a).cross(c - a).dot(a) > 0.0);
    }
}
