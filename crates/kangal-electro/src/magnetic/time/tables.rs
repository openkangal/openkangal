// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pull of one coil by tables: from steady fields at some ways and
//! currents, the current and the force over linkage and way. The force is the
//! slope of the same energy the current comes from, so a course by them makes
//! no energy of its own. Currents in the metal are not in it.

use super::Stretch;
use crate::magnetic::{solve, MagneticModel, Remanence};
use crate::{small, ElectroError, SolveOptions, NEWTON};
use kangal_field::vec3::dot;

/// Of one way: linkage (V·s), current (A), and how that grows, by rising
/// linkage from nothing on.
type Curve = Vec<[f64; 3]>;

#[derive(Clone, Debug, PartialEq)]
pub struct PullTable {
    /// mm, rising.
    pub ways: Vec<f64>,
    curves: Vec<Curve>,
    /// The force of the fields themselves, against that of the table: the
    /// largest difference as a part of the largest force.
    pub off: f64,
    /// A, the highest there is a field for.
    pub highest: f64,
}

/// Current and energy (J) at a linkage.
fn along(curve: &Curve, linkage: f64) -> [f64; 2] {
    let mut energy = 0.0;
    for w in curve.windows(2) {
        let [[x, i, m], [y, j, n]] = [w[0], w[1]];
        let h = y - x;
        let t = ((linkage - x) / h).clamp(0.0, 1.0);
        let (t2, t3, t4) = (t * t, t.powi(3), t.powi(4));
        let part = i * (t - t3 + 0.5 * t4)
            + j * (t3 - 0.5 * t4)
            + h * m * (0.5 * t2 - 2.0 / 3.0 * t3 + 0.25 * t4)
            + h * n * (0.25 * t4 - t3 / 3.0);
        energy += h * part;
        if linkage <= y {
            let own = i * (2.0 * t3 - 3.0 * t2 + 1.0)
                + j * (3.0 * t2 - 2.0 * t3)
                + h * m * (t3 - 2.0 * t2 + t)
                + h * n * (t3 - t2);
            return [own, energy];
        }
    }
    // Beyond the last field it goes on straight.
    let [x, i, m] = curve.last().copied().unwrap_or_default();
    let more = linkage - x;
    [i + m * more, energy + more * (i + 0.5 * m * more)]
}

/// The value and slope at `x` of the smooth curve through points.
fn smooth(xs: &[f64], ys: &[f64], x: f64) -> Option<[f64; 2]> {
    let n = xs.len();
    let steps: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let slopes: Vec<f64> = (ys.windows(2).zip(&steps))
        .map(|(w, h)| (w[1] - w[0]) / h)
        .collect();
    let bends = if n < 4 {
        // One bow through three points, or a line.
        let bend = match (slopes.as_slice(), steps.as_slice()) {
            ([a, b], [g, h]) => 2.0 * (b - a) / (g + h),
            _ => 0.0,
        };
        vec![bend; n]
    } else {
        let mut a = vec![vec![0.0; n]; n];
        let mut b = vec![0.0; n];
        for k in 1..n - 1 {
            a[k][k - 1] = steps[k - 1];
            a[k][k] = 2.0 * (steps[k - 1] + steps[k]);
            a[k][k + 1] = steps[k];
            b[k] = 6.0 * (slopes[k] - slopes[k - 1]);
        }
        // The first two pieces are one, and the last two.
        for (row, k, s) in [(0, 0, 0), (n - 1, n - 3, n - 3)] {
            a[row][k] = steps[s + 1];
            a[row][k + 1] = -(steps[s] + steps[s + 1]);
            a[row][k + 2] = steps[s];
        }
        small::solve(a, b)?
    };
    let k = xs.windows(2).position(|w| x <= w[1]).unwrap_or(n - 2);
    let (h, t) = (steps[k], x - xs[k]);
    let slope = slopes[k] - h * (2.0 * bends[k] + bends[k + 1]) / 6.0;
    let third = (bends[k + 1] - bends[k]) / (6.0 * h);
    Some([
        ys[k] + t * (slope + t * (0.5 * bends[k] + t * third)),
        slope + t * (bends[k] + 3.0 * t * third),
    ])
}

impl PullTable {
    /// `curves`: of each of the `ways`, linkage, current and slope at some
    /// currents, by rising linkage, without the point at nothing.
    pub fn new(ways: Vec<f64>, mut curves: Vec<Curve>) -> Result<PullTable, ElectroError> {
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        if ways.len() < 2 || ways.len() != curves.len() || !ways.windows(2).all(|w| w[1] > w[0]) {
            return bad("the ways of a table");
        }
        for c in &mut curves {
            let Some(first) = c.first().copied() else {
                return bad("a table without currents");
            };
            c.insert(0, [0.0, 0.0, first[2]]);
            if !(c.windows(2).all(|w| w[1][0] > w[0][0] && w[1][1] > w[0][1])
                && c.iter().flatten().all(|v| v.is_finite()))
            {
                return bad("a linkage that does not grow with its current");
            }
            // Iron answers both ways alike: `i = a ψ + b ψ³` through the next
            // point.
            let [y, j, n] = c[1];
            c[0][2] = 1.5 * j / y - 0.5 * n;
            if !(c[0][2] > 0.0) {
                c[0][2] = j / y;
            }
        }
        let last = curves.iter().filter_map(|c| c.last()).map(|p| p[1]);
        let highest = last.fold(f64::INFINITY, f64::min);
        Ok(PullTable {
            ways,
            curves,
            off: 0.0,
            highest,
        })
    }

    /// A in one turn, and N along the way, at a linkage (V·s) and way (mm).
    pub fn at(&self, linkage: f64, way: f64) -> [f64; 2] {
        let own: Vec<[f64; 2]> = (self.curves.iter())
            .map(|c| along(c, linkage.abs()))
            .collect();
        let line = |k: usize| own.iter().map(|v| v[k]).collect::<Vec<f64>>();
        let current = smooth(&self.ways, &line(0), way).map_or(f64::NAN, |v| v[0]);
        let slope = smooth(&self.ways, &line(1), way).map_or(f64::NAN, |v| v[1]);
        [current * linkage.signum(), -NEWTON * slope]
    }
}

/// The table of the one winding of `model`, at `ways` (mm) and `currents` (A
/// in one turn, rising from above 0).
pub fn pull_table(
    model: &MagneticModel,
    stretch: &Stretch,
    ways: &[f64],
    currents: &[f64],
    options: &SolveOptions,
    each: &mut dyn FnMut() -> bool,
) -> Result<PullTable, ElectroError> {
    let ([_], false) = (model.windings.as_slice(), currents.is_empty()) else {
        return Err(ElectroError::BadValue("a table of not one coil".into()));
    };
    if (model.materials.iter()).any(|m| m.remanence != Remanence::None) {
        return Err(ElectroError::BadValue(
            "a table of the pull beside a magnet".into(),
        ));
    }
    let [low, high] = stretch.range();
    if let Some(way) = ways.iter().find(|w| !(low..=high).contains(*w)) {
        return Err(ElectroError::NoWay(format!(
            "the mesh of the room can follow the body from {low:.4} to {high:.4} mm from where it \
             is drawn, not to {way:.4} mm: leave a larger gap at the end, or draw the body between \
             the ends of its way"
        )));
    }
    let mut curves = Vec::new();
    let mut forces = Vec::new();
    for way in ways {
        let mesh = stretch.at(model.mesh, *way);
        let mut own = MagneticModel {
            mesh: &mesh,
            ..model.clone()
        };
        let mut curve = Vec::new();
        for current in currents {
            if !each() {
                return Err(ElectroError::Stopped);
            }
            own.windings[0].current = *current;
            let state = solve(&own, options)?;
            curve.push([state.linkages[0], *current, 1.0 / state.inductance[0][0]]);
            let pull = (state.forces.iter().enumerate())
                .filter(|(r, _)| stretch.is_own(*r as u32))
                .map(|(_, f)| dot(f.force, stretch.direction()));
            forces.push((state.linkages[0], *way, pull.sum::<f64>()));
        }
        curves.push(curve);
    }
    let mut out = PullTable::new(ways.to_vec(), curves)?;
    let most = kangal_field::largest(forces.iter().map(|f| f.2.abs()));
    let off = forces
        .iter()
        .map(|(linkage, way, force)| (out.at(*linkage, *way)[1] - force).abs());
    let off = kangal_field::largest(off);
    out.off = if most > 0.0 { off / most } else { 0.0 };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MU_0;

    /// 1000 turns on 100 mm², iron like 0.05 mm of air: `L = μ₀ N² A / (2 x +
    /// 0.05 mm)`, pull `i² μ₀ N² A / (2 x + 0.05 mm)²` towards a smaller gap.
    #[test]
    fn a_gap_alone_is_known_by_its_table() {
        let inductance = |x: f64| MU_0 * 1e6 * 100.0 / (2.0 * x + 0.05);
        let ways = vec![0.1, 0.3, 0.55, 0.8, 1.0];
        let curve = |x: &f64| {
            let l = inductance(*x);
            vec![[0.2 * l, 0.2, 1.0 / l], [0.5 * l, 0.5, 1.0 / l]]
        };
        let curves = ways.iter().map(curve).collect();
        let table = PullTable::new(ways, curves).unwrap();
        assert!((inductance(1.0) - 0.061_299_368_883_9).abs() < 1e-11);
        for (x, i) in [(1.0, 0.258_621_084), (0.42, 0.4), (0.13, 0.05), (0.2, 0.9)] {
            let l = inductance(x);
            let [current, force] = table.at(i * l, x);
            assert!((current / i - 1.0).abs() < 1e-9, "{current}");
            let known = -1000.0 * i * i * l / (2.0 * x + 0.05);
            assert!((force / known - 1.0).abs() < 1e-9, "{force} {known}");
        }
        // It pulls with the 2 N of a spring there.
        let [_, force] = table.at(0.258_621_084 * inductance(1.0), 1.0);
        assert!((force + 2.0).abs() < 1e-6, "{force}");
        let none = PullTable::new(vec![0.0, 1.0], vec![Vec::new(), Vec::new()]);
        assert!(none.is_err());
    }

    /// Iron that fills: current and force belong to one energy.
    #[test]
    fn force_and_current_have_one_energy() {
        let ways = vec![0.0, 0.4, 0.7, 1.0];
        let curve = |x: &f64| {
            let of = |f: f64| {
                let k = 1.0 + x;
                [f, k * f + f.powi(3), k + 3.0 * f * f]
            };
            [0.25, 0.5, 0.75, 1.0].map(of).to_vec()
        };
        let curves = ways.iter().map(curve).collect();
        let table = PullTable::new(ways, curves).unwrap();
        let d = 1e-5;
        for (f, x) in [(0.3, 0.2), (0.62, 0.55), (0.9, 0.9)] {
            let [i, force] = table.at(f, x);
            assert!((i - ((1.0 + x) * f + f.powi(3))).abs() < 1e-9);
            assert!((force + 500.0 * f * f).abs() < 1e-6);
            let of_way = (table.at(f, x + d)[0] - table.at(f, x - d)[0]) / (2.0 * d);
            let of_linkage = (table.at(f + d, x)[1] - table.at(f - d, x)[1]) / (2.0 * d);
            assert!((of_way + of_linkage / NEWTON).abs() < 1e-6);
        }
    }
}
