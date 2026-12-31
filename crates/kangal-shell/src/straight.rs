// SPDX-License-Identifier: AGPL-3.0-or-later
//! The beam element: two ends, straight, with bending, shear, tension, twist and
//! warping. For loads at its ends and even loads it is exact at any length
//! (Timoshenko, Vlasov), so a frame needs one element per member; vibration and
//! buckling need several.

use crate::beam::{Bar, BeamForces};
use crate::element::Frame;
use crate::twist::{held_flat, hindrance};
use crate::ShellError;
use glam::DVec3;

/// Over displacement and turn of both ends, then the rate of twist at both.
pub(crate) const UNKNOWNS: usize = 14;
pub(crate) type Row = [f64; UNKNOWNS];
/// The rate of twist at the first end.
pub(crate) const RATE: usize = 12;

/// The ways in which a beam deforms, as rows over its unknowns.
pub(crate) struct Straight {
    pub length: f64,
    /// Along the beam and the two principal axes of the section.
    pub axes: Frame,
    pub stretch: Row,
    twist: Row,
    /// For bending along each principal axis: the turn of both ends against
    /// the line between them.
    turns: [[Row; 2]; 2],
    /// The rate of twist at both ends against the mean one; nothing where the
    /// section does not warp.
    rates: [Row; 2],
    /// The softness in shear over that in bending, for each of them.
    ratio: [f64; 2],
    /// From the ends to the line of centroids and to that of the shear centres.
    centroid: DVec3,
    centre: DVec3,
}

fn add(row: &mut Row, end: usize, moved: DVec3, turned: DVec3, by: f64) {
    for i in 0..3 {
        row[6 * end + i] += by * moved[i];
        row[6 * end + 3 + i] += by * turned[i];
    }
}

/// `v ·` the displacement of a point `arm` from the end.
fn add_point(row: &mut Row, end: usize, arm: DVec3, v: DVec3, by: f64) {
    add(row, end, v, arm.cross(v), by);
}

fn add_row(row: &mut Row, other: &Row, by: f64) {
    row.iter_mut().zip(other).for_each(|(r, o)| *r += by * o);
}

/// The course between the ends that goes with a slope of 1 at each of them: value
/// over the length, slope, and curvature times the length.
fn bows(t: f64) -> [[f64; 3]; 2] {
    let s = 1.0 - t;
    [
        [t * s * s, s * (1.0 - 3.0 * t), 6.0 * t - 4.0],
        [-t * t * s, t * (3.0 * t - 2.0), 6.0 * t - 2.0],
    ]
}

impl Straight {
    /// `up`: the direction of the section's `z`; `offset`: the centroid from
    /// the line of the ends in the section's axes.
    pub fn new(
        x: [DVec3; 2],
        up: DVec3,
        offset: [f64; 2],
        bar: &Bar,
    ) -> Result<Straight, ShellError> {
        let across = x[1] - x[0];
        let length = across.length();
        if length.is_nan() || length <= 0.0 {
            return Err(ShellError::Shape);
        }
        let along = across / length;
        let z = (up - along * along.dot(up)).try_normalize();
        let z = z.unwrap_or_else(|| along.any_orthonormal_vector());
        let y = z.cross(along);
        let s = &bar.section;
        let (sin, cos) = s.angle.sin_cos();
        let axes = [along, y * cos + z * sin, z * cos - y * sin];
        let point = |p: [f64; 2]| y * p[0] + z * p[1];
        let centroid = point(offset);
        let centre = centroid + point(s.shear_centre);
        let mut out = Straight {
            length,
            axes,
            centroid,
            centre,
            stretch: [0.0; UNKNOWNS],
            twist: [0.0; UNKNOWNS],
            turns: [[[0.0; UNKNOWNS]; 2]; 2],
            rates: [[0.0; UNKNOWNS]; 2],
            ratio: [0, 1].map(|k| {
                12.0 * bar.young * s.second[k]
                    / (bar.soft * bar.shear() * s.shear_area[k] * length * length)
            }),
        };
        for (end, sign) in [(0, -1.0), (1, 1.0)] {
            add_point(&mut out.stretch, end, centroid, along, sign);
            add(&mut out.twist, end, DVec3::ZERO, along, sign);
            for (turns, t) in out.turns.iter_mut().zip([axes[1], axes[2]]) {
                add(&mut turns[end], end, DVec3::ZERO, along.cross(t), 1.0);
                for turn in turns {
                    add_point(turn, end, centre, t, -sign / length);
                }
            }
        }
        if s.warping > 0.0 {
            for end in 0..2 {
                add_row(&mut out.rates[end], &out.twist, -1.0 / length);
                out.rates[end][RATE + end] += 1.0;
            }
        }
        Ok(out)
    }

    /// `4 + ratio` and `2 - ratio` of the bending stiffness along axis `k`.
    fn bending(&self, bar: &Bar, k: usize) -> [f64; 2] {
        let r = self.ratio[k];
        let by = bar.young * bar.section.second[k] / (bar.soft * self.length * (1.0 + r));
        [by * (4.0 + r), by * (2.0 - r)]
    }

    /// The same for the rates of twist.
    fn warping(&self, bar: &Bar) -> [f64; 2] {
        if bar.section.warping == 0.0 {
            return [0.0; 2];
        }
        let by = bar.young * bar.section.warping / self.length;
        hindrance(bar.slenderness(self.length)).map(|v| v * by)
    }

    pub fn stiffness(&self, bar: &Bar) -> Vec<f64> {
        let mut out = vec![0.0; UNKNOWNS * UNKNOWNS];
        let s = &bar.section;
        let stretch = bar.young * s.area / self.length;
        product(&mut out, &self.stretch, &self.stretch, stretch);
        let twist = bar.shear() * s.twist / self.length;
        product(&mut out, &self.twist, &self.twist, twist);
        let bent = [self.bending(bar, 0), self.bending(bar, 1)];
        let ends = self.turns.iter().zip(bent);
        for ([a, b], [own, other]) in ends.chain([(&self.rates, self.warping(bar))]) {
            product(&mut out, a, a, own);
            product(&mut out, b, b, own);
            both(&mut out, a, b, other);
        }
        out
    }

    /// The torque per length about the shear centre of an even load through the
    /// centroids.
    fn even_torque(&self, load: DVec3) -> f64 {
        (self.centroid - self.centre).cross(load).dot(self.axes[0])
    }

    /// The forces inside for the unknowns `u` and an even load per length.
    /// `free`: how much of its free strain it has.
    pub fn forces(&self, bar: &Bar, u: &Row, load: DVec3, free: f64) -> BeamForces {
        let of = |row: &Row| row.iter().zip(u).map(|(r, u)| r * u).sum::<f64>();
        let s = &bar.section;
        // What both ends answer for their two turns.
        let answer = |[a, b]: &[Row; 2], [own, other]: [f64; 2]| {
            let (a, b) = (of(a), of(b));
            (own * a + other * b, other * a + own * b)
        };
        let mut moments = [[0.0; 2]; 2];
        let mut shear = [0.0; 2];
        for (k, turns) in self.turns.iter().enumerate() {
            let (first, second) = answer(turns, self.bending(bar, k));
            moments[k] = [first, -second];
            shear[k] = (first + second) / self.length;
        }
        let (first, second) = answer(&self.rates, self.warping(bar));
        let slenderness = bar.slenderness(self.length);
        let torque = self.even_torque(load) * self.length;
        let flat = if slenderness > 0.0 {
            torque * self.length * held_flat(slenderness)
        } else {
            0.0
        };
        let even = bar.shear() * s.twist * of(&self.twist);
        BeamForces {
            tension: bar.young * s.area * (of(&self.stretch) / self.length - free * bar.free),
            torque: (even - first - second) / self.length,
            moments,
            shear,
            load: [1, 2].map(|k| load.dot(self.axes[k]) * self.length),
            length: self.length,
            torque_load: torque,
            bimoments: [flat - first, flat + second],
            slenderness,
        }
    }

    /// The displacement of the line of shear centres along principal axis `k` at
    /// a part `t` of the length, its slope and its curvature, as rows.
    fn bow(&self, k: usize, t: f64) -> [Row; 3] {
        let l = self.length;
        let v = self.axes[1 + k];
        let mut out = [[0.0; UNKNOWNS]; 3];
        for (end, share, sign) in [(0, 1.0 - t, -1.0), (1, t, 1.0)] {
            add_point(&mut out[0], end, self.centre, v, share);
            add_point(&mut out[1], end, self.centre, v, sign / l);
        }
        self.bent(&mut out, &self.turns[k], t);
        out
    }

    /// The same for the twist.
    fn twisted(&self, t: f64) -> [Row; 3] {
        let mut out = [[0.0; UNKNOWNS]; 3];
        for (end, share, sign) in [(0, 1.0 - t, -1.0), (1, t, 1.0)] {
            add(&mut out[0], end, DVec3::ZERO, self.axes[0], share);
            add(
                &mut out[1],
                end,
                DVec3::ZERO,
                self.axes[0],
                sign / self.length,
            );
        }
        self.bent(&mut out, &self.rates, t);
        out
    }

    fn bent(&self, out: &mut [Row; 3], turns: &[Row; 2], t: f64) {
        for (turn, [place, slope, curve]) in turns.iter().zip(bows(t)) {
            add_row(&mut out[0], turn, place * self.length);
            add_row(&mut out[1], turn, slope);
            add_row(&mut out[2], turn, curve / self.length);
        }
    }

    /// The displacement of the centroid along principal axis `k`: that of the
    /// shear centre, and what the twist about it adds.
    fn centroid_at(&self, k: usize, place: &Row, twist: &Row) -> Row {
        let arm = self.axes[0].cross(self.centroid - self.centre);
        let mut out = *place;
        add_row(&mut out, twist, arm.dot(self.axes[1 + k]));
        out
    }

    /// The line of centroids from the first end.
    pub fn start(&self) -> DVec3 {
        self.centroid
    }

    /// A point of the section from its centroid.
    pub fn arm(&self, bar: &Bar, p: [f64; 2]) -> DVec3 {
        let (s, c) = bar.section.angle.sin_cos();
        self.axes[1] * (c * p[0] + s * p[1]) + self.axes[2] * (c * p[1] - s * p[0])
    }

    /// How the centroid at a part `t` of the length moves, how its section turns,
    /// and its rate of twist, for the unknowns of the beam.
    pub fn moved(&self, u: &Row, t: f64) -> (DVec3, DVec3, f64) {
        let of = |row: &Row| row.iter().zip(u).map(|(r, u)| r * u).sum::<f64>();
        let along = self.axes[0];
        let ends = [0, 6].map(|n| {
            let (u, turn) = (DVec3::from_slice(&u[n..]), DVec3::from_slice(&u[n + 3..]));
            (u + turn.cross(self.centroid)).dot(along)
        });
        let mut middle = along * (ends[0] + t * (ends[1] - ends[0]));
        let [twist, rate, _] = self.twisted(t);
        let mut turn = along * of(&twist);
        for k in 0..2 {
            let [place, slope, _] = self.bow(k, t);
            let axis = self.axes[1 + k];
            middle += axis * of(&self.centroid_at(k, &place, &twist));
            turn += along.cross(axis) * of(&slope);
        }
        (middle, turn, of(&rate))
    }

    pub fn mass(&self, bar: &Bar) -> Vec<f64> {
        let mut out = vec![0.0; UNKNOWNS * UNKNOWNS];
        let s = &bar.section;
        for (t, w) in GAUSS {
            let by = w * self.length * bar.density;
            let [turn, rate, _] = self.twisted(t);
            for k in 0..2 {
                let [place, slope, _] = self.bow(k, t);
                let place = self.centroid_at(k, &place, &turn);
                product(&mut out, &place, &place, by * s.area);
                product(&mut out, &slope, &slope, by * s.second[k]);
            }
            let mut along = [0.0; UNKNOWNS];
            for (end, share) in [(0, 1.0 - t), (1, t)] {
                add_point(&mut along, end, self.centroid, self.axes[0], share);
            }
            product(&mut out, &along, &along, by * s.area);
            product(&mut out, &turn, &turn, by * (s.second[0] + s.second[1]));
            product(&mut out, &rate, &rate, by * s.warping);
        }
        out
    }

    /// The matrix of the forces inside when the beam bows and twists: what they
    /// do on the part of the displacements that is of second order. With `s` the
    /// displacement of the shear centre, `m` the moments about it, `T` the torque
    /// and `r` the way of a fibre from it, this is
    /// `∫ N s'² + K φ'² + m (φ' s' - φ s'') + m' φ s' + T (s₂' s₁'' - s₂'' s₁')`,
    /// `K = ∫ σ r² dA`. Turns are taken as vectors, so moments of joints between
    /// beams of any direction fit together.
    pub fn tension(&self, bar: &Bar, f: &BeamForces) -> Vec<f64> {
        let mut out = vec![0.0; UNKNOWNS * UNKNOWNS];
        let s = &bar.section;
        // From the centroid to the shear centre along the principal axes.
        let c = [1, 2].map(|k| (self.centre - self.centroid).dot(self.axes[k]));
        let polar = (s.second[0] + s.second[1]) / s.area + c[0] * c[0] + c[1] * c[1];
        let load = f.even_load();
        for (t, w) in GAUSS {
            let by = w * self.length;
            let bow = [self.bow(0, t), self.bow(1, t)];
            let [twist, rate, _] = self.twisted(t);
            let moment = f.moment(t);
            // A moment falls by the force that the part before passes on.
            let fall = f.across(t).map(|q| -q);
            for [_, slope, _] in &bow {
                product(&mut out, slope, slope, by * f.tension);
            }
            let pull: f64 = (0..2)
                .map(|k| moment[k] * (s.lopsided[k] - 2.0 * c[k]))
                .sum();
            product(&mut out, &rate, &rate, by * (f.tension * polar + pull));
            for (k, other, sign) in [(0, 1, 0.5), (1, 0, -0.5)] {
                let [_, slope, curve] = &bow[other];
                let own = moment[k] - f.tension * c[k];
                both(&mut out, &rate, slope, by * sign * own);
                both(&mut out, &twist, curve, -by * sign * own);
                both(&mut out, &twist, slope, by * sign * fall[k]);
            }
            let torque = 0.5 * by * f.torque_at(t);
            both(&mut out, &bow[1][1], &bow[0][2], torque);
            both(&mut out, &bow[1][2], &bow[0][1], -torque);
            // An even load goes through the centroids, which the twist lifts.
            let lifted = load[0] * c[0] + load[1] * c[1];
            product(&mut out, &twist, &twist, -by * lifted);
        }
        // The shear centre swings about the end the forces come from.
        for (end, sign) in [(0, -1.0), (1, 1.0)] {
            let q = f.across(end as f64);
            let along = self.axes[0] * f.tension;
            let force = (along - self.axes[1] * q[0] - self.axes[2] * q[1]) * sign;
            let turn = DVec3::AXES.map(|axis| {
                let mut row = [0.0; UNKNOWNS];
                add(&mut row, end, DVec3::ZERO, axis, 1.0);
                row
            });
            for i in 0..3 {
                product(&mut out, &turn[i], &turn[i], -force.dot(self.centre));
                for j in 0..3 {
                    let own = 0.5 * force[i] * self.centre[j];
                    both(&mut out, &turn[i], &turn[j], own);
                }
            }
        }
        out
    }

    /// The forces on both ends that carry an even load `force` per length
    /// through the line of centroids.
    pub fn even_load(&self, bar: &Bar, force: DVec3) -> Row {
        let mut out = [0.0; UNKNOWNS];
        for (t, w) in GAUSS {
            let by = w * self.length;
            for k in 0..2 {
                let place = self.bow(k, t)[0];
                add_row(&mut out, &place, by * force.dot(self.axes[1 + k]));
            }
            for (end, share) in [(0, 1.0 - t), (1, t)] {
                let along = self.axes[0] * force.dot(self.axes[0]);
                add(&mut out, end, along, self.centroid.cross(along), by * share);
            }
        }
        let torque = self.even_torque(force) * self.length;
        for end in 0..2 {
            add(&mut out, end, DVec3::ZERO, self.axes[0], 0.5 * torque);
        }
        if bar.section.warping > 0.0 {
            let flat = torque * self.length * held_flat(bar.slenderness(self.length));
            add_row(&mut out, &self.rates[0], flat);
            add_row(&mut out, &self.rates[1], -flat);
        }
        out
    }
}

/// Exact for polynomials of degree 7 over 0 to 1.
const GAUSS: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_9, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

fn product(out: &mut [f64], a: &Row, b: &Row, by: f64) {
    for (row, a) in out.chunks_exact_mut(UNKNOWNS).zip(a) {
        row.iter_mut().zip(b).for_each(|(o, b)| *o += by * a * b);
    }
}

/// `by (aᵀ b + bᵀ a)`.
fn both(out: &mut [f64], a: &Row, b: &Row, by: f64) {
    product(out, a, b, by);
    product(out, b, a, by);
}
