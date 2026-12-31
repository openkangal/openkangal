// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is done with a body whose faces do not meet exactly after it is read:
//! it is split, cut open, pocketed, joined with a rib, drawn in section and
//! hollowed out. Its surfaces stay those of the file throughout.

use super::gap_tests::file;
use super::read;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::split::{plane_cutter, split, Keep};
use kangal_kernel::boolean::{intersect, subtract, unite, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::check::check_solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::hlr::{section_with, HlrOptions, SectionOptions, ViewFrame};
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::make_box;
use kangal_kernel::shell::{shell, ShellSpec};
use kangal_kernel::surface::Surface;

/// How far the second patch of the roof lies above the first.
const STEP: f64 = 6e-4;

/// A block 80 × 30 under a wavy roof about 20 high, of two patches that meet
/// at x = 40.
fn body(step: f64) -> Solid {
    let m = read(&file(&[("near", step)]), "a.stp").unwrap();
    m.parts[0].solid.clone()
}

fn volume(s: &Solid) -> f64 {
    assert_eq!(check_solid(s), Ok(()));
    solid_properties(s).unwrap().volume
}

fn volume_of(r: &BooleanResult) -> f64 {
    r.solid().map_or(0.0, volume)
}

fn block(at: [f64; 3], size: [f64; 3]) -> Solid {
    let frame = Frame::new(DVec3::from_array(at), DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, size[0], size[1], size[2]).unwrap()
}

/// Every free-form surface of `s` is one of `of`, bit for bit.
fn keeps_surfaces(s: &Solid, of: &Solid) {
    for f in &s.faces {
        if let Surface::Bspline(b) = &f.surface {
            let same = |g: &kangal_kernel::brep::Face| match &g.surface {
                Surface::Bspline(c) => b.points() == c.points(),
                _ => false,
            };
            assert!(of.faces.iter().any(same));
        }
    }
}

#[test]
fn it_is_split_across_the_line_where_its_faces_do_not_meet() {
    let s = body(STEP);
    let own = volume(&s);
    for (origin, normal) in [
        (DVec3::new(0.0, 13.3, 0.0), DVec3::Y),
        (DVec3::new(40.0, 15.0, 10.0), DVec3::new(0.3, 1.0, 0.2)),
        // Beside that line, and level through the body below it.
        (DVec3::new(52.0, 0.0, 0.0), DVec3::X),
        (DVec3::new(0.0, 0.0, 9.0), DVec3::Z),
    ] {
        let cutter = plane_cutter(origin, normal.normalize(), &s).unwrap();
        let halves = [Keep::Front, Keep::Back].map(|keep| {
            let half = split(&s, &cutter, keep).unwrap_or_else(|e| panic!("{normal}: {e}"));
            keeps_surfaces(&half.body, &s);
            volume(&half.body)
        });
        assert!((halves[0] + halves[1] - own).abs() < 0.1, "{halves:?}");
    }
}

#[test]
fn it_takes_a_pocket_and_a_rib_across_that_line() {
    let s = body(STEP);
    let own = volume(&s);
    let pocket = block([33.0, 9.0, 12.0], [15.0, 11.0, 20.0]);
    let rib = block([28.0, 14.0, 5.0], [27.0, 2.0, 30.0]);
    for tool in [&pocket, &rib] {
        let [less, common, both] = [subtract, intersect, unite].map(|op| {
            let r = op(&s, tool).unwrap();
            keeps_surfaces(r.solid().unwrap(), &s);
            volume_of(&r)
        });
        assert!(common > 100.0);
        assert!((less + common - own).abs() < 0.1, "{less} {common} {own}");
        let all = own + volume(tool) - common;
        assert!((both - all).abs() < 0.1, "{both} {all}");
    }
}

/// The area of a cut: outer loops less their holes.
fn cut_area(s: &Solid, frame: &ViewFrame) -> f64 {
    let how = SectionOptions {
        cut_only: true,
        ..SectionOptions::default()
    };
    let cut = section_with(&[s], frame, &HlrOptions::default(), &how).unwrap();
    let area = |lp: &Vec<DVec2>| {
        let turn = |i: usize| lp[i].perp_dot(lp[(i + 1) % lp.len()]);
        0.5 * (0..lp.len()).map(turn).sum::<f64>()
    };
    cut.faces.iter().flatten().map(area).sum()
}

#[test]
fn a_section_through_it_is_that_of_the_exact_body() {
    let (near, exact) = (body(STEP), body(0.0));
    let across = ViewFrame {
        origin: DVec3::new(0.0, 13.3, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    let more = cut_area(&near, &across) - cut_area(&exact, &across);
    assert!((more - 40.0 * STEP).abs() < 0.01, "{more}");
}

/// The volume of the block hollowed with a wall of `t`, with the walls of
/// `open` sides (along y) left out; the roof's wall is thicker upright by as
/// much as the roof slants.
fn hollow(own: f64, t: f64, open: usize, floor: bool) -> f64 {
    let (nx, ny) = (400, 200);
    let (x0, x1) = (t, 80.0 - t);
    let (y0, y1) = (if open > 0 { 0.0 } else { t }, 30.0 - t);
    let bottom = if floor { t } else { 0.0 };
    let mut room = 0.0;
    for i in 0..nx {
        for j in 0..ny {
            let x = x0 + (x1 - x0) * (i as f64 + 0.5) / nx as f64;
            let y = y0 + (y1 - y0) * (j as f64 + 0.5) / ny as f64;
            let (a, b) = (x / 13.0, y / 9.0);
            let h = 20.0 + 3.0 * a.sin() * b.cos();
            let slope = DVec2::new(a.cos() * b.cos() / 13.0, -a.sin() * b.sin() / 9.0) * 3.0;
            room += h - t * (1.0 + slope.length_squared()).sqrt() - bottom;
        }
    }
    own - room * (x1 - x0) * (y1 - y0) / (nx * ny) as f64
}

#[test]
fn it_is_hollowed_out_inward() {
    let s = body(STEP);
    let own = volume(&s);
    let facing = |way: DVec3| {
        let faces = |f: &kangal_kernel::brep::Face| {
            matches!(f.surface, Surface::Plane(_)) && f.normal(DVec2::ZERO).dot(way) > 0.9
        };
        s.faces.iter().position(faces).unwrap()
    };
    let (floor, front) = (facing(-DVec3::Z), facing(-DVec3::Y));
    let t = 2.0;
    // Closed, open below, and open at a side the roof's line runs out of.
    for (remove, expected) in [
        (vec![], hollow(own, t, 0, true)),
        (vec![floor], hollow(own, t, 0, false)),
        (vec![front], hollow(own, t, 1, true)),
    ] {
        let spec = ShellSpec::new(t, 0.0).with_removed(remove.clone());
        let made = shell(&s, &spec).unwrap_or_else(|e| panic!("{remove:?}: {e}"));
        let v = volume(&made.solid);
        assert!((v - expected).abs() < 0.01 * expected, "{v} {expected}");
        assert!(made.solid.accuracy() < 10.0 * STEP);
        // A rib inside, let into the two side walls and the roof's wall.
        if remove == [floor] {
            let rib = block([39.0, 1.0, 4.0], [1.5, 28.0, 15.5]);
            let both = unite(&made.solid, &rib).unwrap();
            assert!(volume_of(&both) > v + 100.0);
        }
    }
    // Thicker than the block is high: refused, never a wrong body.
    assert!(shell(&s, &ShellSpec::new(14.0, 0.0)).is_err());
}

#[test]
fn a_body_whose_faces_meet_has_no_gap_afterwards() {
    let s = body(0.0);
    let r = subtract(&s, &block([33.0, 9.0, 12.0], [15.0, 11.0, 20.0])).unwrap();
    assert!(r.solid().unwrap().edges.iter().all(|e| e.gap == 0.0));
}
