// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of cylinders with a ball of their radius at every corner, as a cable
//! or a bent rod is built: every rim lies on a ball, and pieces shorter than
//! they are thick reach over several corners.

use super::agree::Judge;
use super::unite;
use crate::brep::Solid;
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::primitive::{make_cylinder, make_sphere};
use glam::DVec3;

const R: f64 = 2.0;

/// The corners of a rod that bends in a plane leaning by `lean`: lengths, and
/// the turn after each in degrees.
fn corners(lean: f64, steps: &[(f64, f64)]) -> Vec<DVec3> {
    let across = DVec3::new(lean.cos(), lean.sin(), 0.0);
    let (mut at, mut angle) = (DVec3::new(3.0, -4.0, 5.0), 0.1_f64);
    let mut out = vec![at];
    for (length, turn) in steps {
        at += *length * (angle.cos() * across + angle.sin() * DVec3::Z);
        angle += turn.to_radians();
        out.push(at);
    }
    out
}

/// The cylinders between the corners and the balls at those within.
fn pieces(corners: &[DVec3]) -> Vec<Solid> {
    let mut out = Vec::new();
    for (k, w) in corners.windows(2).enumerate() {
        let way = w[1] - w[0];
        let x = way.any_orthogonal_vector().normalize();
        if k > 0 {
            let frame = Frame::new(w[0], DVec3::Z, DVec3::X).unwrap();
            out.push(make_sphere(&frame, R).unwrap());
        }
        let frame = Frame::new(w[0], way.normalize(), x).unwrap();
        out.push(make_cylinder(&frame, R, way.length()).unwrap());
    }
    out
}

/// All of `solids` as one, by halves.
fn united(solids: &[Solid]) -> Result<Solid, String> {
    if let [one] = solids {
        return Ok(one.clone());
    }
    let (a, b) = solids.split_at(solids.len() / 2);
    let made = unite(&united(a)?, &united(b)?);
    let made = made.map_err(|e| format!("{} with {}: {e}", a.len(), b.len()))?;
    Ok(made.solid().expect("two solids").clone())
}

/// Whether `p` is in the rod, `None` close to its skin.
fn in_rod(corners: &[DVec3], p: DVec3) -> Option<bool> {
    let mut nearest = f64::INFINITY;
    for (k, w) in corners.windows(2).enumerate() {
        let way = w[1] - w[0];
        let t = (p - w[0]).dot(way) / way.length_squared();
        let last = k + 2 == corners.len();
        // Flat at both ends of the rod, round everywhere else.
        let beyond = (k == 0 && t < 0.0) || (last && t > 1.0);
        let flat = (k == 0).then_some(t.abs()).into_iter();
        let flat = flat.chain(last.then_some((t - 1.0).abs()));
        if flat.fold(1.0, f64::min) * way.length() < 1e-3 {
            return None;
        }
        if !beyond {
            nearest = nearest.min(p.distance(w[0] + t.clamp(0.0, 1.0) * way));
        }
    }
    ((nearest - R).abs() > 1e-3).then_some(nearest < R)
}

#[test]
fn a_bent_rod_of_short_pieces_is_united() {
    let mut wrong = Vec::new();
    for lean in [0.0, 0.9, 2.3, 4.0] {
        for steps in [
            // Long, then a bend in ever shorter pieces, as a rounded corner.
            &[(7.0, 19.0), (1.1, 13.0), (1.3, 12.0), (2.5, 0.0)][..],
            &[
                (6.0, 9.0),
                (0.9, 14.0),
                (0.9, 14.0),
                (1.2, 11.0),
                (1.5, 7.0),
                (5.0, 0.0),
            ],
            &[
                (5.0, -15.0),
                (1.0, -15.0),
                (1.0, -15.0),
                (1.0, -15.0),
                (5.0, 0.0),
            ],
        ] {
            let at = corners(lean, steps);
            let rod = match united(&pieces(&at)) {
                Ok(rod) => rod,
                Err(e) => {
                    wrong.push(format!("lean {lean}, {} pieces: {e}", steps.len()));
                    continue;
                }
            };
            assert_eq!(check_solid_deep(&rod), Ok(()));
            assert_eq!(rod.lumps.len(), 1);
            let judge = Judge::new(&rod).unwrap();
            let bx = judge.bounds();
            for k in 0..400 {
                let part = |a: f64| (0.5 + a * k as f64).fract();
                let part = DVec3::new(part(0.754_877), part(0.569_84), part(0.387_41));
                let p = bx.min + (bx.max - bx.min) * part;
                if let (Some(is), Some(want)) = (judge.inside(p), in_rod(&at, p)) {
                    assert_eq!(is, want, "lean {lean}, {} pieces at {p}", steps.len());
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
