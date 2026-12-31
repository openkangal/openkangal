// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joint of three or more ducts (docs/design/ducts-and-edits.md §2). Every
//! rim is parted in four equal lengths, the first about its farthest place
//! along the normal of the plane the ducts lie in: top, side, bottom, side. A blend goes from the left part of each duct to
//! the right part of the next one round, and what is left above and below, a
//! hole with a part of a rim and a side of a blend in turn, is filled tangent
//! to both. All ducts are treated alike, so equal ones give an equal joint.

use super::{fill_pulled, started_at, Chain, FillSide, SupportFace, SurfError};
use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::gsd_ops::{blend, BlendForm, BlendSide, BlendSpec, Continuity};
use crate::sew::{join, JoinOptions};
use crate::tol;
use glam::DVec3;

/// Places round a rim that are looked at.
const ROUND: usize = 256;

/// A rim of a duct.
#[derive(Clone, Debug)]
pub struct JointRim {
    pub rim: Chain,
    /// The faces of the duct at the rim.
    pub duct: Solid,
}

/// Why ducts are not joined.
#[derive(Clone, Debug, PartialEq)]
pub enum JointError {
    /// Fewer than three.
    Few,
    /// Rim (from 0) is not closed.
    Open {
        rim: usize,
    },
    /// The ducts lie in one line: a branch on a run through, not a joint.
    Line,
    /// The blend from this rim (from 0) to the next one round fails.
    Blend {
        rim: usize,
    },
    /// The hole above or below cannot be filled.
    Fill(SurfError),
    Sew,
}

impl std::fmt::Display for JointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JointError::Few => write!(f, "a joint needs three ducts"),
            JointError::Open { rim } => write!(f, "rim {} is not closed", rim + 1),
            JointError::Line => write!(f, "the ducts lie in one line"),
            JointError::Blend { rim } => write!(f, "no blend beside rim {}", rim + 1),
            JointError::Fill(e) => write!(f, "{e}"),
            JointError::Sew => write!(f, "the parts of the joint do not meet"),
        }
    }
}

impl std::error::Error for JointError {}

/// A joint and how far it is from smooth.
#[derive(Clone, Debug)]
pub struct Joint {
    /// Its free edges lie on the rims.
    pub sheet: Solid,
    /// The largest angle (radians) between the filled parts and what is beside
    /// them.
    pub angle: f64,
}

/// One rim with its four parts.
struct Parted {
    /// Middle of the rim and where its duct opens to.
    middle: DVec3,
    out: DVec3,
    /// `parts[0]` about the top, then on round the rim.
    parts: [Chain; 4],
}

/// The joint of the ducts, with `tension` for its blends.
pub fn joint(rims: &[JointRim], continuity: Continuity, tension: f64) -> Result<Joint, JointError> {
    if rims.len() < 3 {
        return Err(JointError::Few);
    }
    if let Some(rim) = rims.iter().position(|r| !r.rim.closed) {
        return Err(JointError::Open { rim });
    }
    let centre = (rims.iter()).map(|r| middle(&r.rim)).sum::<DVec3>() / rims.len() as f64;
    let outs: Vec<(DVec3, DVec3)> = (rims.iter())
        .map(|r| {
            let m = middle(&r.rim);
            let n = r.rim.area().normalize_or_zero();
            (m, if n.dot(m - centre) < 0.0 { -n } else { n })
        })
        .collect();
    let up = across(&outs).ok_or(JointError::Line)?;
    // Round the middle, seen from above.
    let x = up.any_orthonormal_vector();
    let turn = |k: &usize| {
        let d = outs[*k].0 - centre;
        up.cross(x).dot(d).atan2(x.dot(d))
    };
    let mut order: Vec<usize> = (0..rims.len()).collect();
    order.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
    let parted = (order.iter())
        .map(|&k| parted(&rims[k].rim, outs[k], up).ok_or(JointError::Open { rim: k }))
        .collect::<Result<Vec<_>, _>>()?;
    let n = order.len();
    let mut sheets: Vec<Solid> = Vec::with_capacity(n + 2);
    for i in 0..n {
        let j = (i + 1) % n;
        // From top to bottom on both.
        let from = parted[i].side(up, 1.0);
        let to = parted[j].side(up, -1.0);
        let side = |curve, k: usize| BlendSide {
            curve,
            support: Some(&rims[order[k]].duct),
            continuity,
            tension,
            tension_end: None,
            flip: false,
            closing: None,
            form: BlendForm::default(),
        };
        let made = blend([&side(&from, i), &side(&to, j)], BlendSpec::Ratio);
        sheets.push(made.map_err(|_| JointError::Blend { rim: order[i] })?);
    }
    let mut angle: f64 = 0.0;
    for part in [0, 2] {
        let mut curves = Vec::new();
        let mut sides = Vec::new();
        for i in 0..n {
            let (rim, next) = (&parted[i].parts[part], &parted[(i + 1) % n].parts[part]);
            // The rim's part first, run towards the next duct.
            let ends = [rim.start(), rim.end()];
            let far = |p: DVec3| [next.start(), next.end()].map(|q| p.distance(q));
            let least = |p: DVec3| far(p).into_iter().fold(f64::INFINITY, f64::min);
            let rim = if least(ends[0]) < least(ends[1]) {
                rim.reversed()
            } else {
                rim.clone()
            };
            let duct = &rims[order[i]].duct;
            for c in &rim.curves {
                curves.push(c.clone());
                sides.push(on(duct, continuity));
            }
            let far = far(rim.end());
            let to = if far[0] <= far[1] {
                next.start()
            } else {
                next.end()
            };
            let edge =
                between(&sheets[i], rim.end(), to).ok_or(JointError::Blend { rim: order[i] })?;
            curves.push(edge);
            sides.push(on(&sheets[i], Continuity::Tangent));
        }
        let hole = Chain {
            curves,
            closed: true,
        };
        let made = fill_pulled(&hole, &sides, &[], &[], false).map_err(JointError::Fill)?;
        angle = (made.sides.iter()).fold(angle, |a, r| a.max(r.angle));
        sheets.push(made.sheet);
    }
    let parts: Vec<&Solid> = sheets.iter().collect();
    let options = JoinOptions::default();
    let sheet = join(&parts, &options).map_err(|_| JointError::Sew)?.body;
    Ok(Joint { sheet, angle })
}

fn on(solid: &Solid, continuity: Continuity) -> FillSide {
    FillSide {
        continuity,
        faces: (0..solid.faces.len())
            .map(|f| SupportFace::of(solid, f))
            .collect(),
    }
}

/// The free edge of `sheet` from `p` to `q`.
fn between(sheet: &Solid, p: DVec3, q: DVec3) -> Option<BsplineCurve> {
    let mut uses = vec![0; sheet.edges.len()];
    for c in sheet.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
        uses[c.edge] += 1;
    }
    let near = |a: DVec3, b: DVec3| a.distance(b) <= 100.0 * tol::LINEAR;
    (sheet.edges.iter().zip(uses))
        .filter(|(_, n)| *n == 1)
        .find_map(|(e, _)| {
            let (a, b) = (sheet.vertices[e.start], sheet.vertices[e.end]);
            let range = if near(a, p) && near(b, q) {
                [e.t0, e.t1]
            } else if near(a, q) && near(b, p) {
                [e.t1, e.t0]
            } else {
                return None;
            };
            super::to_bspline(&(e.curve.clone(), range)).ok()
        })
}

fn places(rim: &Chain) -> Vec<(DVec3, f64)> {
    let per = ROUND.div_ceil(rim.curves.len());
    let mut out: Vec<(DVec3, f64)> = Vec::new();
    for c in &rim.curves {
        let [a, b] = c.domain();
        for k in 0..per {
            let p = c.eval(a + (b - a) * k as f64 / per as f64);
            let gone = out.last().map_or(0.0, |l| l.1 + l.0.distance(p));
            out.push((p, gone));
        }
    }
    out
}

/// The middle of the rim, weighed by length.
fn middle(rim: &Chain) -> DVec3 {
    let p = places(rim);
    let n = p.len();
    let (mut sum, mut all) = (DVec3::ZERO, 0.0);
    for k in 0..n {
        let (a, b) = (p[k].0, p[(k + 1) % n].0);
        sum += 0.5 * (a + b) * a.distance(b);
        all += a.distance(b);
    }
    sum / all
}

/// The normal of the plane the ducts lie in, as nearly as they do.
fn across(outs: &[(DVec3, DVec3)]) -> Option<DVec3> {
    let mut up = DVec3::ZERO;
    for (i, a) in outs.iter().enumerate() {
        for b in &outs[i + 1..] {
            let n = a.1.cross(b.1);
            up += if n.dot(up) < 0.0 { -n } else { n };
        }
    }
    (up.length() > 1e-3).then(|| up.normalize())
}

fn parted(rim: &Chain, (middle, out): (DVec3, DVec3), up: DVec3) -> Option<Parted> {
    let p = places(rim);
    let highest = (p.iter()).max_by(|a, b| {
        let high = |q: &DVec3| (*q - middle).dot(up);
        high(&a.0).total_cmp(&high(&b.0))
    })?;
    let top = summit(rim, highest.0, up);
    let run = started_at(rim, top).ok()?;
    let long: Vec<f64> = run.curves.iter().map(|c| c.length()).collect();
    let all: f64 = long.iter().sum();
    let at = |share: f64| {
        let mut s = share * all;
        for (c, l) in run.curves.iter().zip(&long) {
            if s <= *l {
                return c.point_at_length(s, 1e-9);
            }
            s -= l;
        }
        run.end()
    };
    let cuts = [0.875, 0.125, 0.375, 0.625].map(at);
    let part = |k: usize| stretch(rim, cuts[k], cuts[(k + 1) % 4]);
    Some(Parted {
        middle,
        out,
        parts: [part(0)?, part(1)?, part(2)?, part(3)?],
    })
}

/// The highest place of the rim beside `p`, found exactly.
fn summit(rim: &Chain, p: DVec3, up: DVec3) -> DVec3 {
    let found = (rim.curves.iter())
        .map(|c| (c, c.closest(p)))
        .min_by(|a, b| a.1 .1.distance(p).total_cmp(&b.1 .1.distance(p)));
    let Some((c, (t, _))) = found else { return p };
    let [a, b] = c.domain();
    let step = 2.0 * (b - a) / ROUND as f64;
    let high = |t: f64| c.eval(t).dot(up);
    let (mut lo, mut hi) = ((t - step).max(a), (t + step).min(b));
    for _ in 0..80 {
        let third = (hi - lo) / 3.0;
        if high(lo + third) < high(hi - third) {
            lo += third;
        } else {
            hi -= third;
        }
    }
    c.eval(0.5 * (lo + hi))
}

/// The closed `rim` from `p` on to `q`.
fn stretch(rim: &Chain, p: DVec3, q: DVec3) -> Option<Chain> {
    let run = started_at(rim, p).ok()?;
    let (i, t, _) = (run.curves.iter().enumerate())
        .map(|(i, c)| {
            let (t, foot) = c.closest(q);
            (i, t, foot.distance(q))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    let mut curves = run.curves[..i].to_vec();
    let [a, b] = run.curves[i].domain();
    if t - a > 1e-6 * (b - a) {
        curves.push(run.curves[i].segment(a, t).ok()?);
    }
    (!curves.is_empty()).then_some(Chain {
        curves,
        closed: false,
    })
}

impl Parted {
    /// The part on the side `way` (1: on round the middle, seen from above),
    /// run from its upper end down.
    fn side(&self, up: DVec3, way: f64) -> Chain {
        let to = up.cross(self.out) * way;
        let far = |c: &Chain| {
            let k = c.curves.len() / 2;
            let [a, b] = c.curves[k].domain();
            (c.curves[k].eval(0.5 * (a + b)) - self.middle).dot(to)
        };
        let part = if far(&self.parts[1]) > far(&self.parts[3]) {
            &self.parts[1]
        } else {
            &self.parts[3]
        };
        if part.start().dot(up) < part.end().dot(up) {
            part.reversed()
        } else {
            part.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Circle, Curve};
    use crate::gsd_surface::{chain, extrude_curves};
    use glam::DQuat;
    use std::f64::consts::TAU;

    /// A tube of radius 10 from 30 to 50 off the middle, out along `out`.
    fn tube(out: DVec3) -> JointRim {
        let c = Circle {
            center: out * 30.0,
            x: DVec3::Z,
            y: out.cross(DVec3::Z),
            radius: 10.0,
        };
        let pieces = [(Curve::Circle(c), [0.0, TAU])];
        JointRim {
            rim: chain(&pieces).unwrap(),
            duct: extrude_curves(&pieces, out, 0.0, 20.0).unwrap().0,
        }
    }

    #[test]
    fn three_equal_tubes_join_the_same_all_round() {
        let turn = DQuat::from_rotation_z(TAU / 3.0);
        let mut out = DVec3::X;
        let mut rims = Vec::new();
        for _ in 0..3 {
            rims.push(tube(out));
            out = turn * out;
        }
        let made = joint(&rims, Continuity::Tangent, 1.0).unwrap();
        assert!(made.angle < 0.02, "{}", made.angle);
        // The joint turned by a third is the joint.
        for v in &made.sheet.vertices {
            let to = turn * *v;
            let near = crate::gsd_ops::gap_to(&made.sheet, to);
            assert!(near < 1e-3, "{v}: {near}");
        }
        let few = joint(&rims[..2], Continuity::Tangent, 1.0);
        assert!(matches!(few, Err(JointError::Few)));
    }

    #[test]
    fn ducts_in_one_line_are_no_joint() {
        let rims = [tube(DVec3::X), tube(-DVec3::X), tube(DVec3::X)];
        assert!(matches!(
            joint(&rims, Continuity::Tangent, 1.0),
            Err(JointError::Line)
        ));
    }
}
