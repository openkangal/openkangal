// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of wave patterns are as thick as asked
//! (docs/design/implicit-core.md, "Walls of wave patterns").

use super::Rng;
use crate::infill::spread;
use crate::{CellGrading, Graph, Tape, TpmsKind};
use glam::DVec3;
use std::f64::consts::PI;

fn sheet(kind: TpmsKind, cell: f64, wall: f64) -> Tape {
    let mut g = Graph::new();
    let node = g.tpms(kind, cell, wall).unwrap();
    Tape::new(&g, node).unwrap()
}

/// The part of space inside walls of `wall` cells.
fn share(kind: TpmsKind, wall: f64) -> f64 {
    const PLACES: usize = 60_000;
    let t = sheet(kind, 1.0, wall);
    let inside = (0..PLACES).filter(|n| t.eval(spread(*n)) < 0.0);
    inside.count() as f64 / PLACES as f64
}

/// A thick sheet by Steiner's law: `A x + (pi / 6) X x³`, `A` the area of the
/// middle surface in a cell, `X` its Euler number there (Schwarz and Gompper
/// 1999, table I).
#[test]
fn walls_fill_the_share_of_a_sheet_of_one_thickness() {
    for (kind, area, euler, allowed) in [
        (TpmsKind::Gyroid, 3.091_444, -8.0, 0.012),
        (TpmsKind::SchwarzP, 2.345_103, -4.0, 0.025),
        (TpmsKind::Diamond, 3.837_785, -16.0, 0.025),
    ] {
        for x in [0.05, 0.1, 0.2f64] {
            let want = area * x + PI / 6.0 * euler * x.powi(3);
            let got = share(kind, x);
            assert!(
                (got / want - 1.0).abs() < allowed,
                "{kind:?} {x}: {got} for {want}"
            );
        }
    }
}

/// From a place of the middle surface half a wall along its normal: the value
/// there is that length, on every side. Of 400 000 places in a copy of the
/// formulas 99.8 % are within 2.5 % for Neovius, whose steps settle worst, and
/// 95.1 % within 2 %; all of the others are within 2.5 %.
#[test]
fn a_wall_is_as_thick_at_every_place() {
    const CELL: f64 = 10.0;
    for kind in TpmsKind::ALL {
        // Almost no wall: the value is the distance.
        let t = sheet(kind, CELL, 1e-9);
        let half = 0.5 * kind.even_up_to().min(0.1) * CELL;
        let mut r = Rng::new(81);
        let (mut good, mut all) = (0, 0);
        while all < 400 {
            let mut p = r.point(DVec3::ZERO, DVec3::splat(CELL));
            let mut normal = DVec3::ZERO;
            for _ in 0..20 {
                let (far, slope) = t.gradient(p);
                if far.abs() < 1e-6 {
                    break;
                }
                normal = slope.normalize_or_zero();
                p -= far * normal;
            }
            if t.eval(p) > 1e-5 || normal == DVec3::ZERO {
                continue;
            }
            all += 1;
            good += usize::from((t.eval(p + normal * half) / half - 1.0).abs() < 0.025);
        }
        assert!(good >= 396, "{kind:?}: {good} of {all}");
    }
}

/// Midway between its walls a pattern has no slope: there must be no lump.
#[test]
fn no_lump_stands_between_thick_walls() {
    let t = sheet(TpmsKind::Iwp, 10.0, 2.0);
    assert!(t.eval(DVec3::ZERO) > 0.0);
    for n in 0..2000 {
        let p = (spread(n) - DVec3::splat(0.5)) * 0.6;
        assert!(t.eval(p) > 0.0, "{p}");
    }
}

#[test]
fn a_wall_too_thick_to_be_even_is_said() {
    let said = |kind, wall| {
        let mut g = Graph::new();
        g.tpms(kind, 10.0, wall).unwrap();
        let t = g.constant(wall).unwrap();
        g.tpms_graded(kind, CellGrading::constant(10.0), t).unwrap();
        g.warnings().len()
    };
    assert_eq!(said(TpmsKind::Gyroid, 2.0), 0);
    assert_eq!(said(TpmsKind::Gyroid, 3.0), 2);
    assert_eq!(said(TpmsKind::Neovius, 0.4), 0);
    assert_eq!(said(TpmsKind::Neovius, 1.0), 2);
}
