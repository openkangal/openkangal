// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cells of a net of curves on a skin, such as those between ribs and spars
//! (docs/design/composites.md, "Cells of a net"). Each is known by how many
//! curves of either direction lie before it, so it is found again when they
//! move.

use crate::area::{Area, Side};
use crate::error::LayupError;
use crate::skin::{Skin, Spot};
use glam::DVec3;

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Counted from 0 in each direction.
    pub at: [usize; 2],
    pub area: Area,
}

fn middle(side: &Side) -> (DVec3, DVec3) {
    let n = side.points.len() / 2;
    let (a, b) = (side.points[n - 1], side.points[n]);
    (0.5 * (a + b), b - a)
}

/// A place inside of an area.
fn within(skin: &Skin, area: &Area) -> Result<Spot, LayupError> {
    let sides = area.loops.iter().flat_map(|l| &l.sides);
    let long = sides.max_by(|a, b| a.length().total_cmp(&b.length()));
    let long = long.ok_or(LayupError::NoArea)?;
    let (at, along) = middle(long);
    let from = skin.at(at, None);
    let mut by = 0.25 * long.length();
    for _ in 0..20 {
        let spot = skin.walk(from, from.normal.cross(along), by).0;
        let near = area.nearest(spot.point, spot.normal);
        // Well off every border.
        if near.is_some_and(|n| n.inside && n.distance > 0.2 * by) {
            return Ok(spot);
        }
        by *= 0.5;
    }
    Err(LayupError::NoArea)
}

/// Along which axis the curves follow one another: that on which their middles
/// lie farthest apart; for one alone the one it is crossed along.
fn order(skin: &Skin, curves: &[Side]) -> DVec3 {
    let mut low = DVec3::INFINITY;
    let mut high = DVec3::NEG_INFINITY;
    for c in curves {
        let (at, _) = middle(c);
        (low, high) = (low.min(at), high.max(at));
    }
    let mut far = high - low;
    if let [one] = curves {
        let (at, along) = middle(one);
        let across = skin.at(at, None).normal.cross(along);
        // Of equals the first one.
        far = across.normalize_or_zero().abs() + DVec3::new(2e-9, 1e-9, 0.0);
    }
    match far.max_element() {
        m if m == far.x => DVec3::X,
        m if m == far.y => DVec3::Y,
        _ => DVec3::Z,
    }
}

/// Does the place lie behind the curve, going along `order`?
fn behind(curve: &Side, spot: &Spot, order: DVec3) -> bool {
    let line = Area::turned(
        vec![crate::area::Loop {
            sides: vec![curve.clone()],
        }],
        false,
    );
    line.nearest(spot.point, spot.normal).is_some_and(|n| {
        let left = spot.normal.cross(n.along);
        n.inside == (left.dot(order) > 0.0)
    })
}

/// The areas between the curves of two directions. Every curve runs from edge to
/// edge, and those of one direction do not cross.
pub fn cells(
    skin: &Skin,
    whole: &Area,
    curves: &[Vec<Side>; 2],
    close: f64,
) -> Result<Vec<Cell>, LayupError> {
    let mut pieces = vec![whole.clone()];
    for curve in curves.iter().flatten() {
        let before = pieces.len();
        let cut = pieces.iter().map(|p| p.divided(skin, curve, close));
        pieces = cut.collect::<Result<Vec<_>, _>>()?.concat();
        if pieces.len() == before {
            return Err(LayupError::Value(
                "a curve of the net does not cross the surface",
            ));
        }
    }
    let orders = [order(skin, &curves[0]), order(skin, &curves[1])];
    let mut out: Vec<Cell> = Vec::new();
    for area in pieces {
        let spot = within(skin, &area)?;
        let at = [0, 1].map(|k| {
            let own = curves[k].iter();
            own.filter(|c| behind(c, &spot, orders[k])).count()
        });
        if out.iter().any(|c| c.at == at) {
            return Err(LayupError::Value(
                "two curves of one direction of the net cross",
            ));
        }
        out.push(Cell { at, area });
    }
    out.sort_by_key(|c| c.at);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::border::borders;
    use crate::test_skins::{carbon, close, plate, skin, v};
    use crate::zones::{plies, RunOut, Zone};
    use kangal_composite::Stack;

    fn net(s: &Skin) -> Vec<Cell> {
        let line = |a: DVec3, b: DVec3| Side {
            points: vec![a, s.at(0.5 * (a + b), None).point, b],
        };
        // Out of their order, and one the other way.
        let ribs = vec![
            line(v(100.0, 0.0, 0.0), v(100.0, 90.0, 0.0)),
            line(v(50.0, 90.0, 0.0), v(50.0, 0.0, 0.0)),
            line(v(150.0, 0.0, 0.0), v(150.0, 90.0, 0.0)),
        ];
        let spars = vec![
            line(v(0.0, 60.0, 0.0), v(200.0, 60.0, 0.0)),
            line(v(0.0, 30.0, 0.0), v(200.0, 30.0, 0.0)),
        ];
        let whole = Area::whole(s, 0.01).unwrap();
        cells(s, &whole, &[ribs, spars], 0.01).unwrap()
    }

    #[test]
    fn four_by_three_cells_have_seventeen_borders() {
        let s = skin(&plate(200.0, 90.0));
        let own = net(&s);
        let at: Vec<[usize; 2]> = own.iter().map(|c| c.at).collect();
        let wanted: Vec<[usize; 2]> = (0..12).map(|n| [n / 3, n % 3]).collect();
        assert_eq!(at, wanted);
        assert!(own[4].area.contains(v(75.0, 45.0, 0.0), DVec3::Z));
        assert!(own[11].area.contains(v(175.0, 75.0, 0.0), DVec3::Z));
        let areas: Vec<&Area> = own.iter().map(|c| &c.area).collect();
        let mut inner: Vec<[usize; 2]> = borders(&areas, 0.05)
            .iter()
            .filter_map(|b| Some([b.area.min(b.neighbour?), b.area.max(b.neighbour?)]))
            .collect();
        inner.sort_unstable();
        inner.dedup();
        assert_eq!(inner.len(), 17);
    }

    #[test]
    fn plies_of_all_cells_stay_one_piece() {
        let s = skin(&plate(200.0, 90.0));
        let zone = |c: &Cell| Zone {
            area: c.area.clone(),
            stack: Stack::read(
                if c.at == [1, 1] {
                    "[0/45/90]"
                } else {
                    "[0/90]"
                },
                0,
            )
            .unwrap(),
        };
        let zones: Vec<Zone> = net(&s).iter().map(zone).collect();
        let made = plies(&s, &zones, &[carbon()], &RunOut::default()).unwrap();
        assert_eq!(made.len(), 3);
        for (ply, size) in made.iter().zip([18_000.0, 1500.0, 18_000.0]) {
            assert_eq!(ply.area.loops.len(), 1);
            let p: Vec<DVec3> = ply.area.loops[0].points().collect();
            let around = p.iter().zip(p.iter().cycle().skip(1));
            close(
                0.5 * around.map(|(a, b)| a.cross(*b).z).sum::<f64>(),
                size,
                1e-3,
            );
        }
    }

    #[test]
    fn a_curve_that_ends_inside_is_refused() {
        let s = skin(&plate(200.0, 90.0));
        let whole = Area::whole(&s, 0.01).unwrap();
        let short = Side {
            points: vec![v(50.0, 0.0, 0.0), v(50.0, 40.0, 0.0)],
        };
        assert!(cells(&s, &whole, &[vec![short], Vec::new()], 0.01).is_err());
    }
}
