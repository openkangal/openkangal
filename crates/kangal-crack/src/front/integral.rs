// SPDX-License-Identifier: AGPL-3.0-or-later
//! The integrals over tubes around the front (docs/design/cracks.md, "Along
//! the front"): the energy a small growth sets free, J, as an integral over a
//! volume (F. Z. Li, C. F. Shih and A. Needleman 1985), and the parts of the
//! three modes in it, from the work between the state found and one of a
//! known K (M. Gosz and B. Moran 2002, with the terms of a curved front).
//! A body that is warmer in one place than in another adds the work of the
//! stress on the way its free strain changes along the growth.

use super::tip::{tip, Elastic, Grid};
use super::Solved;
use crate::error::CrackError;
use crate::meshed::Contour;
use glam::DVec3;
use kangal_field::{local_slopes, shape_values, Bary, ElementType};

/// Gauss' four points between 0 and 1 with their weights.
const GAUSS: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];
/// Within this part of a tube the crack moves as a whole.
const CORE: f64 = 0.3;

/// J in N/mm, then the work with a K of 1 in each mode.
pub(super) type Sums = [f64; 4];

/// What is asked for.
pub(super) struct Tubes<'a> {
    pub(super) contour: &'a Contour,
    /// Where along the outline.
    pub(super) places: &'a [f64],
    /// Half the length of front that grows around each place.
    pub(super) half: f64,
    pub(super) radii: &'a [f64],
}

/// The state at one point, in the axes of the front.
struct Here {
    volume: f64,
    /// Distance from the front and the angle there.
    r: f64,
    angle: f64,
    along: f64,
    /// Bend of the front as seen from here.
    bend: f64,
    /// A length along the front over the same here.
    shrunk: f64,
    slopes: Grid,
    stress: Grid,
    /// Force on the volume.
    pull: [f64; 3],
    /// How the strain the body wants to take by its warmth rises along the way
    /// out of the crack, 1/mm.
    warms: f64,
    /// The work that went into yielding, N mm/mm³.
    lost: f64,
}

fn work(a: &Grid, b: &Grid) -> f64 {
    let all = a.iter().flatten().zip(b.iter().flatten());
    all.map(|(a, b)| a * b).sum()
}

/// The sums for each place and each tube, not yet over the length that grows.
pub(super) fn sums(
    solved: &Solved,
    elastic: &Elastic,
    tubes: &Tubes,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Vec<Sums>>, CrackError> {
    let mut out = vec![vec![[0.0; 4]; tubes.radii.len()]; tubes.places.len()];
    let widest = tubes.radii.iter().copied().fold(0.0, f64::max);
    let block = &solved.mesh.blocks[0];
    for e in 0..block.len() {
        if e % 4096 == 0 && stopped() {
            return Err(CrackError::Stopped);
        }
        let conn = block.element(e);
        let at = |i: usize| DVec3::from(solved.mesh.nodes[conn[i] as usize]);
        let middle = 0.25 * (at(0) + at(1) + at(2) + at(3));
        let reach = (0..4).map(|i| at(i).distance(middle)).fold(0.0, f64::max);
        if tubes.contour.distance(middle) > widest + reach {
            continue;
        }
        for (u, a) in GAUSS {
            for (v, b) in GAUSS {
                for (t, c) in GAUSS {
                    let l = [u, v * (1.0 - u), t * (1.0 - u) * (1.0 - v)];
                    let weight = a * b * c * (1.0 - u).powi(2) * (1.0 - v);
                    let l = [1.0 - l[0] - l[1] - l[2], l[0], l[1], l[2]];
                    if let Some(here) = state(solved, elastic, tubes, conn, &l, weight, widest) {
                        add(&here, elastic, tubes, &mut out);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// None outside the widest tube.
fn state(
    solved: &Solved,
    elastic: &Elastic,
    tubes: &Tubes,
    conn: &[u32],
    l: &Bary,
    weight: f64,
    widest: f64,
) -> Option<Here> {
    let contour = tubes.contour;
    let values = shape_values(ElementType::Tet10, l);
    let node = |n: u32| DVec3::from(solved.mesh.nodes[n as usize]);
    let sum = conn.iter().zip(values);
    let p: DVec3 = sum.map(|(n, v)| node(*n) * v).sum();
    let near = contour.look(p);
    let height = near.height;
    let r = height.hypot(near.beyond);
    if r >= widest || r <= 0.0 {
        return None;
    }
    let local = local_slopes(ElementType::Tet10, l);
    let mut by = [DVec3::ZERO; 3];
    for (n, slope) in conn.iter().zip(&local) {
        for (sum, s) in by.iter_mut().zip(slope) {
            *sum += node(*n) * *s;
        }
    }
    let size = by[0].dot(by[1].cross(by[2]));
    // The rows of the inverse: the way in which each local value rises.
    let rises = [by[1].cross(by[2]), by[2].cross(by[0]), by[0].cross(by[1])];
    let out = contour.out(near.along);
    let normal = contour.normal_along(near.along);
    let axes = [out, normal, out.cross(normal)];
    let mut slopes = [[0.0; 3]; 3];
    let (mut free, mut warms) = (solved.free, 0.0);
    for ((n, slope), value) in conn.iter().zip(&local).zip(values) {
        let rise: DVec3 = rises.iter().zip(slope).map(|(r, s)| *r * *s).sum();
        let rise = rise / size;
        if let Some(own) = solved.uneven.get(*n as usize) {
            free += own * value;
            warms += own * rise.dot(out);
        }
        let moved = solved.displacement[*n as usize];
        for (row, a) in slopes.iter_mut().zip(axes) {
            for (value, b) in row.iter_mut().zip(axes) {
                *value += moved.dot(a) * rise.dot(b);
            }
        }
    }
    // With an even pull of the pressure on top its faces are free, and an
    // even stress has no K: so no integral over the faces is needed.
    let more = solved.pressure * (1.0 - 2.0 * elastic.poisson) / elastic.young;
    for (i, row) in slopes.iter_mut().enumerate() {
        row[i] += more;
    }
    let own = contour.bend(near.along);
    let shrunk = 1.0 / (1.0 + own * near.beyond).max(0.1);
    let pull = (solved.pull)(p);
    let mut stress = elastic.stress(&slopes, free);
    let lost = solved.yields.map_or(0.0, |y| y.give(&mut stress, elastic));
    Some(Here {
        volume: weight * size,
        r,
        angle: height.atan2(near.beyond),
        along: near.along,
        bend: own * shrunk,
        shrunk,
        stress,
        warms,
        lost,
        slopes,
        pull: axes.map(|a| pull.dot(a)),
    })
}

fn add(here: &Here, elastic: &Elastic, tubes: &Tubes, out: &mut [Vec<Sums>]) {
    // Only what the stress works on: without the free growth by heat
    // and without what yielded.
    let mut strain = here.stress;
    let trace = trace(&here.stress);
    for (i, row) in strain.iter_mut().enumerate() {
        for (j, s) in row.iter_mut().enumerate() {
            let own = if i == j { elastic.poisson * trace } else { 0.0 };
            *s = (*s * (1.0 + elastic.poisson) - own) / elastic.young;
        }
    }
    let energy = 0.5 * work(&here.stress, &strain) + here.lost;
    let mut tips = None;
    for (place, sums) in tubes.places.iter().zip(out) {
        let away = tubes.contour.way(*place, here.along);
        let share = 1.0 - away.abs() / tubes.half;
        if share <= 0.0 {
            continue;
        }
        let tips = tips
            .get_or_insert_with(|| [0, 1, 2].map(|mode| Known::at(mode, here, elastic, &strain)));
        // Axis 2 runs against the outline.
        let falls = away.signum() / tubes.half * here.shrunk;
        for (radius, sum) in tubes.radii.iter().zip(sums) {
            let core = CORE * radius;
            let part = ((radius - here.r) / (radius - core)).clamp(0.0, 1.0);
            if part <= 0.0 {
                continue;
            }
            let slope = if here.r > core {
                -1.0 / (radius - core)
            } else {
                0.0
            };
            let grows = Grows {
                all: part * share,
                rises: [
                    slope * share * here.angle.cos(),
                    slope * share * here.angle.sin(),
                    part * falls,
                ],
            };
            sum[0] += here.volume * freed(here, energy, &grows);
            for (known, sum) in tips.iter().zip(&mut sum[1..]) {
                *sum += here.volume * known.between(here, &grows);
            }
        }
    }
}

/// How far the crack is taken to grow here, and how that changes.
struct Grows {
    all: f64,
    rises: [f64; 3],
}

/// `stress` working on the change of a displacement by the first axis.
fn flow(stress: &Grid, slopes: &Grid, rises: &[f64; 3]) -> f64 {
    let over = |i: usize| -> f64 { stress[i].iter().zip(rises).map(|(s, q)| s * q).sum() };
    (0..3).map(|i| slopes[i][0] * over(i)).sum()
}

fn trace(a: &Grid) -> f64 {
    a[0][0] + a[1][1] + a[2][2]
}

fn column(a: &Grid, j: usize, b: &Grid, k: usize) -> f64 {
    (0..3).map(|i| a[i][j] * b[i][k]).sum()
}

/// The energy set free, for J.
fn freed(here: &Here, energy: f64, grows: &Grows) -> f64 {
    let bent = column(&here.stress, 2, &here.slopes, 2) - energy;
    let pulled: f64 = (0..3).map(|i| here.pull[i] * here.slopes[i][0]).sum();
    flow(&here.stress, &here.slopes, &grows.rises) - energy * grows.rises[0]
        + grows.all * (here.bend * bent - pulled + trace(&here.stress) * here.warms)
}

/// A state of a known K at the same point.
struct Known {
    stress: Grid,
    /// Its slopes with those that come from the bend of the front.
    slopes: Grid,
    /// Its stress working on the strain found.
    both: f64,
    /// What the bend of the front adds.
    bent: f64,
}

impl Known {
    fn at(mode: usize, here: &Here, elastic: &Elastic, strain: &Grid) -> Known {
        let t = tip(mode, here.r, here.angle, elastic);
        let k = here.bend;
        let [out, _, along] = t.moves;
        let mut slopes = t.slopes;
        slopes[2][2] += k * out;
        slopes[0][2] -= k * along;
        let both = work(&t.stress, strain);
        // The known state is not quite in balance around a bend; nor does
        // its strain quite fit together. Both are made up for.
        let s = &t.stress;
        let round = column(&here.stress, 2, &slopes, 2) + column(s, 2, &here.slopes, 2) - both;
        let stretch = k * t.slopes[0][0] - k * k * out;
        let twist = k * k * along - k * t.slopes[2][0];
        let apart = here.stress[2][2] * stretch + here.stress[0][2] * twist;
        let held = [k * (s[0][0] - s[2][2]), k * s[0][1], 2.0 * k * s[0][2]];
        let held: f64 = (0..3).map(|i| held[i] * here.slopes[i][0]).sum();
        let pulled: f64 = (0..3).map(|i| here.pull[i] * t.slopes[i][0]).sum();
        Known {
            stress: t.stress,
            slopes,
            both,
            bent: k * round + apart + held - pulled + trace(s) * here.warms,
        }
    }

    fn between(&self, here: &Here, grows: &Grows) -> f64 {
        flow(&here.stress, &self.slopes, &grows.rises)
            + flow(&self.stress, &here.slopes, &grows.rises)
            - self.both * grows.rises[0]
            + grows.all * self.bent
    }
}
