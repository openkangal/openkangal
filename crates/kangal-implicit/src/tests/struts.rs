// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loose ends of a lattice (docs/design/implicit-core.md, "Loose ends").

use crate::lattice::{keep, Ends, Kept, Place, Rule, Slope, Struts};
use crate::{DistanceLeaf, Graph, LatticeKind, Tape};
use glam::DVec3;
use std::collections::HashMap;

const CELL: f64 = 10.0;

/// The struts of `kind` in a ball of 21 round one of its nodes.
fn in_ball(kind: LatticeKind, rule: Rule) -> Kept {
    let mut g = Graph::new();
    let ball = g.sphere(21.0).unwrap();
    let body = Tape::new(&g, ball).unwrap();
    let r = DVec3::splat(21.0);
    let place = Place::default();
    let never = || false;
    keep(kind, CELL, place, &body, true, (-r, r), &rule, &never)
        .unwrap()
        .unwrap()
}

fn cubes(ends: Ends) -> Kept {
    let rule = Rule {
        ends,
        ..Rule::default()
    };
    in_ball(LatticeKind::Cubic, rule)
}

/// How many lines meet at each end.
fn meeting(lines: &[(DVec3, DVec3)]) -> HashMap<[i64; 3], usize> {
    let mut out = HashMap::new();
    for (a, b) in lines {
        for p in [a, b] {
            let key = [p.x, p.y, p.z].map(|v| (v * 1e4).round() as i64);
            *out.entry(key).or_default() += 1;
        }
    }
    out
}

#[test]
fn loose_struts_go_until_none_is_left() {
    let stay = cubes(Ends::Stay);
    assert_eq!((stay.whole, stay.cut, stay.ends), (60, 78, 78));
    assert_eq!(stay.lines.len(), 138);
    let clean = cubes(Ends::Drop);
    assert_eq!((clean.lines.len(), clean.loose), (54, 6));
    assert!(meeting(&clean.lines).values().all(|n| *n >= 2));
}

/// Euler's law for a closed ball: ends less struts and squares are two, so 78
/// ends with 156 struts leave 80 squares.
#[test]
fn a_net_joins_every_cut_end() {
    let made = cubes(Ends::Net);
    assert_eq!((made.whole, made.ends, made.net), (60, 78, 156));
    assert!(meeting(&made.lines).values().all(|n| *n >= 2));
    // The net lies on the ball, its pieces no more than an eighth of a cell.
    let on = |p: DVec3| (p.length() - 21.0).abs() < 1e-3;
    let net: Vec<_> = (made.lines.iter())
        .filter(|(a, b)| on(*a) && on(*b))
        .collect();
    assert!(net.len() > 156);
    assert!(net.iter().all(|(a, b)| a.distance(*b) < 0.2 * CELL));
}

/// Struts along (1, 1, 1) stand at 35.26 degrees to the plate.
#[test]
fn flat_struts_are_found_by_their_angle() {
    let flat = |angle: f64, bridge: f64| {
        let rule = Rule {
            flat: Some(Slope {
                up: DVec3::Z,
                angle: angle.to_radians(),
                bridge,
            }),
            ..Rule::default()
        };
        let made = in_ball(LatticeKind::Bcc, rule);
        (made.flat, made.whole + made.cut)
    };
    let (gone, all) = flat(45.0, 5.0);
    assert!(all > 0 && gone == all);
    assert_eq!(flat(35.0, 5.0).0, 0);
    // They reach 7.07 across: a printer that spans 8 needs no help.
    assert_eq!(flat(45.0, 8.0).0, 0);
}

#[test]
fn the_leaf_is_the_distance_to_the_nearest_strut() {
    let lines = vec![
        (DVec3::ZERO, DVec3::X * 30.0),
        (DVec3::new(0.0, 4.0, 0.0), DVec3::new(0.0, 4.0, 25.0)),
    ];
    let leaf = Struts::new("cells", lines, CELL);
    for (p, far) in [
        (DVec3::new(12.0, 3.0, 4.0), 5.0),
        (DVec3::new(-3.0, 4.0, 12.0), 3.0),
        (DVec3::new(31.0, 0.0, 0.0), 1.0),
        // Far off it is one cell and no more.
        (DVec3::new(200.0, 0.0, 0.0), CELL),
    ] {
        assert!((leaf.eval(p) - far).abs() < 1e-12, "{p}");
    }
}
