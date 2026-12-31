// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface through a net of curves (docs/design/surface-options.md §5):
//! every curve of one way crosses every curve of the other, and the surface
//! runs through all of them.
//!
//! It is the sum of the two lofts through either family less the loft
//! through the crossings (Gordon's surface). The blending functions are the
//! C2 cubic splines of [`Cardinal`], the curves run by length with their
//! crossings brought to common places, so the surface is C2 inside when the
//! curves are.

use super::cardinal::Cardinal;
use super::fitted::{fitted_sheet, Rims, Row, Target};
use super::network_border::{rows_at, settled, Border};
use super::track::ArcTable;
use super::{Chain, SurfError};
use crate::brep::Solid;
use crate::surface::Surface;
use glam::DVec3;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// How far two curves of the net may pass each other, in millimetres; the
/// surface runs through the middle between them.
pub const NETWORK_GAP: f64 = 1e-2;

/// Spans of the pattern repeated beyond a closed family's ends: the ends of
/// a spline are forgotten by a factor of four a span.
const WRAP: usize = 16;

/// Samples of a curve when its crossings are looked for.
const SAMPLES: usize = 160;

/// One family of the net: its curves by length and, per curve, the lengths
/// at its crossings, in order.
struct Family {
    arcs: Vec<ArcTable>,
    places: Vec<Places>,
    closed: bool,
}

/// The way from a common place, 0 to 1, to the length along one curve.
struct Places {
    /// Common places and lengths, repeated beyond the ends when closed.
    at: Vec<f64>,
    length: Vec<f64>,
    spline: Option<Cardinal>,
    slopes: Vec<f64>,
    total: f64,
    backwards: bool,
    closed: bool,
}

impl Places {
    fn new(common: &[f64], lengths: &[f64], total: f64, backwards: bool, closed: bool) -> Places {
        let (at, length) = if closed {
            repeated(common, lengths, total)
        } else {
            (common.to_vec(), lengths.to_vec())
        };
        let spline = Cardinal::new(&at, [false; 2]);
        let value = |x: f64| dot(&spline.value(x).values, &length);
        let rises = (0..=512)
            .map(|k| value(f64::from(k) / 512.0))
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[1] > w[0]);
        Places {
            slopes: monotone(&at, &length),
            spline: rises.then_some(spline),
            at,
            length,
            total,
            backwards,
            closed,
        }
    }

    /// The length along the curve at the common place `x`.
    fn length_at(&self, x: f64) -> f64 {
        let s = match &self.spline {
            Some(c) => dot(&c.value(x).values, &self.length),
            None => {
                let k = self
                    .at
                    .partition_point(|&a| a <= x)
                    .clamp(1, self.at.len() - 1)
                    - 1;
                let h = self.at[k + 1] - self.at[k];
                let t = (x - self.at[k]) / h;
                let (a, b) = (self.length[k], self.length[k + 1]);
                let (t2, t3) = (t * t, t * t * t);
                a * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + b * (3.0 * t2 - 2.0 * t3)
                    + h * (self.slopes[k] * (t3 - 2.0 * t2 + t) + self.slopes[k + 1] * (t3 - t2))
            }
        };
        let s = if self.closed {
            s.rem_euclid(self.total)
        } else {
            s
        };
        if self.backwards {
            self.total - s
        } else {
            s
        }
    }
}

/// The pattern of a closed family carried on past both ends, `total` more a
/// round.
fn repeated(at: &[f64], values: &[f64], total: f64) -> (Vec<f64>, Vec<f64>) {
    let rounds = WRAP.div_ceil(at.len()) as i64;
    let (mut a, mut v) = (Vec::new(), Vec::new());
    for r in -rounds..=rounds {
        for (x, y) in at.iter().zip(values) {
            a.push(x + r as f64);
            v.push(y + r as f64 * total);
        }
    }
    (a, v)
}

fn dot(w: &[f64], v: &[f64]) -> f64 {
    w.iter().zip(v).map(|(a, b)| a * b).sum()
}

/// Slopes that keep a rising row of values rising (Fritsch and Carlson).
fn monotone(at: &[f64], v: &[f64]) -> Vec<f64> {
    let d: Vec<f64> = (at.windows(2).zip(v.windows(2)))
        .map(|(a, v)| (v[1] - v[0]) / (a[1] - a[0]))
        .collect();
    let n = at.len();
    (0..n)
        .map(|k| match k {
            0 => d[0],
            k if k == n - 1 => d[n - 2],
            k => 2.0 * d[k - 1] * d[k] / (d[k - 1] + d[k]),
        })
        .collect()
}

/// The blending functions over the common places, folded back when closed.
struct Blend {
    spline: Cardinal,
    count: usize,
}

impl Blend {
    fn new(common: &[f64], closed: bool) -> Blend {
        let at = if closed {
            repeated(common, common, 1.0).0
        } else {
            common.to_vec()
        };
        Blend {
            spline: Cardinal::new(&at, [false; 2]),
            count: common.len(),
        }
    }

    fn at(&self, x: f64) -> Vec<f64> {
        let mut out = vec![0.0; self.count];
        for (k, w) in self.spline.value(x).values.iter().enumerate() {
            out[k % self.count] += w;
        }
        out
    }
}

/// Where the chains pass nearest: the curve and parameter on either, and the
/// distance.
fn crossing(a: &Chain, b: &Chain) -> ([(usize, f64); 2], [DVec3; 2]) {
    let sample = |c: &Chain| -> Vec<DVec3> {
        let per = SAMPLES.div_ceil(c.curves.len());
        c.samples(per)
    };
    let (pa, pb) = (sample(a), sample(b));
    let mut best = (pa[0], f64::INFINITY);
    for p in &pa {
        for q in &pb {
            let d = p.distance(*q);
            if d < best.1 {
                best = (*p, d);
            }
        }
    }
    let nearest = |c: &Chain, p: DVec3| -> (usize, f64, DVec3) {
        c.curves
            .iter()
            .enumerate()
            .map(|(k, x)| {
                let (t, q) = x.closest(p);
                (k, t, q)
            })
            .min_by(|x, y| x.2.distance(p).total_cmp(&y.2.distance(p)))
            .unwrap_or((0, 0.0, p))
    };
    let mut on_a = nearest(a, best.0);
    let mut on_b = nearest(b, on_a.2);
    for _ in 0..200 {
        let before = on_a.2;
        on_a = nearest(a, on_b.2);
        on_b = nearest(b, on_a.2);
        if on_a.2.distance(before) <= 1e-11 {
            break;
        }
    }
    ([(on_a.0, on_a.1), (on_b.0, on_b.1)], [on_a.2, on_b.2])
}

/// The order of the crossings along one curve: lengths from the first of
/// them on, and whether the curve runs backwards to follow `order`.
fn follow(lengths: &[f64], total: f64, closed: bool) -> Option<(Vec<f64>, bool)> {
    let rises = |v: &[f64]| v.windows(2).all(|w| w[1] - w[0] > 1e-6 * total);
    [false, true].into_iter().find_map(|back| {
        let mut v: Vec<f64> = lengths
            .iter()
            .map(|s| if back { total - s } else { *s })
            .collect();
        if closed {
            // Whole rounds away: still increasing from the first on.
            let first = v[0];
            for s in &mut v[1..] {
                *s = first + (*s - first).rem_euclid(total);
            }
        }
        rises(&v).then_some((v, back))
    })
}

/// One family put in order: the common places of the crossings, the ways
/// along its curves. `lengths[i][j]`: of the crossing with curve `j` of the
/// other family (in that family's order) along curve `i`.
fn family(chains: &[&Chain], lengths: &[Vec<f64>]) -> Option<(Vec<f64>, Family)> {
    let closed = chains[0].closed;
    let arcs = chains
        .iter()
        .map(|c| ArcTable::new(&c.curves).ok())
        .collect::<Option<Vec<_>>>()?;
    let runs = arcs
        .iter()
        .zip(lengths)
        .map(|(a, l)| follow(l, a.length(), closed))
        .collect::<Option<Vec<_>>>()?;
    let count = lengths[0].len();
    let mut common = vec![0.0; count];
    for ((l, _), a) in runs.iter().zip(&arcs) {
        let span = if closed {
            a.length()
        } else {
            l[count - 1] - l[0]
        };
        for (c, s) in common.iter_mut().zip(l) {
            *c += (s - l[0]) / span / runs.len() as f64;
        }
    }
    if !closed {
        common[count - 1] = 1.0;
    }
    let places = runs
        .iter()
        .zip(&arcs)
        .map(|((l, back), a)| Places::new(&common, l, a.length(), *back, closed))
        .collect();
    Some((
        common,
        Family {
            arcs,
            places,
            closed,
        },
    ))
}

impl Family {
    fn points(&self, x: f64) -> Vec<DVec3> {
        self.arcs
            .iter()
            .zip(&self.places)
            .map(|(a, p)| a.at(p.length_at(x)).0)
            .collect()
    }
}

/// The breaks of the patches over the common places: one patch, two around
/// a closed way.
fn breaks(common: &[f64], closed: bool) -> Vec<Vec<f64>> {
    if !closed {
        return vec![common.to_vec()];
    }
    let mut all = common.to_vec();
    all.push(1.0);
    let half = (all.len() - 1).div_ceil(2);
    if all.len() == 2 {
        return vec![vec![0.0, 0.5], vec![0.5, 1.0]];
    }
    vec![all[..=half].to_vec(), all[half..].to_vec()]
}

/// The sheet through the curves `us` and `vs`. Every curve of `us` crosses
/// every one of `vs`, in one order; the curves may be given in any order and
/// direction, and run on past the net. The curves of one family are all
/// open or all closed; a closed family makes a ring.
pub fn network(us: &[Chain], vs: &[Chain]) -> Result<Solid, SurfError> {
    network_on(us, vs, [&[], &[]])
}

/// The [`network`] that leaves the faces its outer curves lie on in their
/// tangent planes: `supports` holds, for every curve of `us` and of `vs`,
/// those faces; none (or a list that ends before it) leaves a curve free.
/// Curves inside the net have no use for theirs.
pub fn network_on(
    us: &[Chain],
    vs: &[Chain],
    supports: [&[Vec<Surface>]; 2],
) -> Result<Solid, SurfError> {
    network_within(us, vs, supports, NETWORK_GAP)
}

/// [`network_on`] for curves that pass each other within `most`: the surface
/// runs through the middle between them, so it leaves a curve by up to half
/// the gap where it is crossed.
pub fn network_within(
    us: &[Chain],
    vs: &[Chain],
    supports: [&[Vec<Surface>]; 2],
    most: f64,
) -> Result<Solid, SurfError> {
    let few = |family: &[Chain], other: &[Chain]| {
        family.is_empty() || (family.len() < 2 && !other.iter().all(|c| c.closed))
    };
    if few(us, vs) || few(vs, us) {
        return Err(SurfError::NetworkFew);
    }
    for f in [us, vs] {
        if f.iter().any(|c| !c.smooth()) {
            return Err(SurfError::GuideCorner);
        }
        if f.iter().any(|c| c.closed != f[0].closed) {
            return Err(SurfError::NetworkOrder);
        }
    }
    let arcs = |f: &[Chain]| {
        f.iter()
            .map(|c| ArcTable::new(&c.curves))
            .collect::<Result<Vec<_>, _>>()
    };
    let (au, av) = (arcs(us)?, arcs(vs)?);
    // Per pair the lengths along either curve and the point between them.
    let mut hits = vec![Vec::new(); us.len()];
    let mut widest: f64 = 0.0;
    for (i, u) in us.iter().enumerate() {
        for (j, v) in vs.iter().enumerate() {
            let ([(ka, ta), (kb, tb)], [p, q]) = crossing(u, v);
            let gap = p.distance(q);
            if gap > most {
                return Err(SurfError::NetworkMiss { u: i, v: j, gap });
            }
            widest = widest.max(gap);
            hits[i].push((
                au[i].length_to(ka, ta),
                av[j].length_to(kb, tb),
                0.5 * (p + q),
            ));
        }
    }
    // The order of either family along the first curve of the other.
    let sorted = |n: usize, key: &dyn Fn(usize) -> f64| {
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| key(*a).total_cmp(&key(*b)));
        order
    };
    let vo = sorted(vs.len(), &|j| hits[0][j].0);
    let uo = sorted(us.len(), &|i| hits[i][vo[0]].1);
    let u_lengths: Vec<Vec<f64>> = uo
        .iter()
        .map(|&i| vo.iter().map(|&j| hits[i][j].0).collect())
        .collect();
    let v_lengths: Vec<Vec<f64>> = vo
        .iter()
        .map(|&j| uo.iter().map(|&i| hits[i][j].1).collect())
        .collect();
    let u_chains: Vec<&Chain> = uo.iter().map(|&i| &us[i]).collect();
    let v_chains: Vec<&Chain> = vo.iter().map(|&j| &vs[j]).collect();
    let (at_u, along_u) = family(&u_chains, &u_lengths).ok_or(SurfError::NetworkOrder)?;
    let (at_v, along_v) = family(&v_chains, &v_lengths).ok_or(SurfError::NetworkOrder)?;
    let knots: Vec<Vec<DVec3>> = uo
        .iter()
        .map(|&i| vo.iter().map(|&j| hits[i][j].2).collect())
        .collect();
    let (over_u, over_v) = (
        Blend::new(&at_u, along_u.closed),
        Blend::new(&at_v, along_v.closed),
    );
    // What only depends on `u` is asked for on every row.
    type Column = Rc<(Vec<DVec3>, Vec<f64>)>;
    let columns: Rc<RefCell<HashMap<u64, Column>>> = Rc::default();
    let row = |v: f64| -> Result<Row<'_>, SurfError> {
        let phi = over_v.at(v);
        let across = along_v.points(v);
        // The rulings' correction per curve of `vs`.
        let lean: Vec<DVec3> = (0..across.len())
            .map(|j| {
                let mean: DVec3 = phi.iter().zip(&knots).map(|(w, r)| r[j] * *w).sum();
                across[j] - mean
            })
            .collect();
        let (columns, along_u, over_u) = (columns.clone(), &along_u, &over_u);
        Ok(Rc::new(move |u: f64| {
            let known = columns.borrow().get(&u.to_bits()).cloned();
            let col = known.unwrap_or_else(|| {
                let made = Rc::new((along_u.points(u), over_u.at(u)));
                columns.borrow_mut().insert(u.to_bits(), made.clone());
                made
            });
            let lofted: DVec3 = phi.iter().zip(&col.0).map(|(w, p)| *p * *w).sum();
            let rest: DVec3 = col.1.iter().zip(&lean).map(|(w, d)| *d * *w).sum();
            lofted + rest
        }))
    };
    // The borders on supports: those along `us` first, then, on the rows so
    // bent, those along `vs`.
    let borders = |order: &[usize], at: &[f64], family: usize, closed: bool| {
        let last = order.len() - 1;
        let ends = if closed || last == 0 {
            Vec::new()
        } else {
            vec![(0, 1), (last, last - 1)]
        };
        ends.into_iter()
            .filter_map(|(k, next)| {
                let faces = supports[family].get(order[k])?;
                (!faces.is_empty()).then(|| Border {
                    faces,
                    at: at[k],
                    to_next: at[next] - at[k],
                })
            })
            .collect::<Vec<_>>()
    };
    let (low, side) = (
        borders(&uo, &at_v, 0, along_v.closed),
        borders(&vo, &at_u, 1, along_u.closed),
    );
    let base = row;
    let mut lifts = Vec::new();
    for b in &low {
        let rows = rows_at(b, &base)?;
        let nodes = b.at_curves(at_u.iter().map(|&u| [0, 1, 2, 3, 4].map(|k| rows[k](u))))?;
        let seen: RefCell<HashMap<u64, DVec3>> = RefCell::default();
        lifts.push((b, rows, nodes, seen));
    }
    let (over_u_ref, lifts_ref, base_ref) = (&over_u, &lifts, &base);
    let bent = move |v: f64| -> Result<Row<'_>, SurfError> {
        let under = base_ref(v)?;
        if lifts_ref.is_empty() {
            return Ok(under);
        }
        let shares: Vec<f64> = lifts_ref.iter().map(|l| l.0.share(v)).collect();
        Ok(Rc::new(move |u: f64| {
            let mut p = under(u);
            for ((b, rows, nodes, seen), &share) in lifts_ref.iter().zip(&shares) {
                if share == 0.0 {
                    continue;
                }
                let known = seen.borrow().get(&u.to_bits()).copied();
                let lack = known.unwrap_or_else(|| {
                    let own = b.lack([0, 1, 2, 3, 4].map(|k| rows[k](u))).0;
                    let at = over_u_ref.at(u);
                    let taken: DVec3 = at.iter().zip(nodes).map(|(w, n)| *n * *w).sum();
                    seen.borrow_mut().insert(u.to_bits(), own - taken);
                    own - taken
                });
                p += lack * share;
            }
            p
        }))
    };
    let bent_ref = &bent;
    let across_side = |b: &Border, v: f64| -> Result<[DVec3; 5], SurfError> {
        let r = bent_ref(v)?;
        Ok(b.places().map(|u| r(u)))
    };
    let mut side_nodes = Vec::new();
    for b in &side {
        let at = (at_v.iter())
            .map(|&v| across_side(b, v))
            .collect::<Result<Vec<_>, _>>()?;
        side_nodes.push(b.at_curves(at.into_iter())?);
    }
    let (side_ref, over_v_ref, nodes_ref) = (&side, &over_v, &side_nodes);
    let row = move |v: f64| -> Result<Row<'_>, SurfError> {
        let under = bent_ref(v)?;
        if side_ref.is_empty() {
            return Ok(under);
        }
        let weights = over_v_ref.at(v);
        let lacks: Vec<DVec3> = (side_ref.iter().zip(nodes_ref))
            .map(|(b, nodes)| {
                let taken: DVec3 = weights.iter().zip(nodes).map(|(w, n)| *n * *w).sum();
                b.lack(b.places().map(|u| under(u))).0 - taken
            })
            .collect();
        Ok(Rc::new(move |u: f64| {
            let more: DVec3 = (side_ref.iter().zip(&lacks))
                .map(|(b, l)| *l * b.share(u))
                .sum();
            under(u) + more
        }))
    };
    if !side.is_empty() {
        let along: Vec<f64> = (0..=32).map(|k| f64::from(k) / 32.0).collect();
        for b in &low {
            settled(b, &rows_at(b, &row)?, &along)?;
        }
    }
    // Curves that do not meet are no exact borders.
    let rims = if along_v.closed || widest > NETWORK_GAP {
        Rims::default()
    } else {
        Rims {
            start: u_chains[0].curves.clone(),
            end: u_chains[u_chains.len() - 1].curves.clone(),
        }
    };
    fitted_sheet(&Target {
        row: &row,
        columns: breaks(&at_u, along_u.closed),
        rows: breaks(&at_v, along_v.closed),
        closed_u: along_u.closed,
        closed_v: along_v.closed,
        ruled: false,
        rims,
    })
}
