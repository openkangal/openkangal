// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations seen from the shaft against its material, point by point: every point is
//! followed in space, and the forces are differences of where it is.

use super::*;
use crate::beam::{shapes, GAUSS};
use crate::{Bearing, Disc, ShaftPiece};

const SPEED: f64 = 1.3;
const STIFF: f64 = 0.7;
const DAMPED: f64 = 0.4;
const LOSS: f64 = 0.2;

/// Two unlike pieces, a wheel that is neither thin nor long, a bearing that damps.
fn rotor() -> UnevenRotor {
    let piece = |gap, outer| ShaftPiece {
        gap,
        outer,
        inner: 0.3,
        young: 2.0,
        poisson: 0.3,
        density: 0.6,
        loss_time: LOSS,
    };
    UnevenRotor {
        rotor: Rotor {
            stations: vec![0.0, 1.1, 2.0],
            shaft: vec![piece(0, 1.0), piece(1, 1.4)],
            discs: vec![Disc {
                station: 2,
                mass: 0.9,
                polar: 0.5,
                diametral: 0.4,
            }],
            bearings: vec![Bearing::even(1, STIFF, DAMPED)],
            without_shear: true,
            housing: None,
        },
        shaft: vec![
            OutOfRound {
                part: 0.4,
                angle: 0.5,
            },
            OutOfRound {
                part: 0.25,
                angle: -1.1,
            },
        ],
    }
}

/// A mass at `own` in the axes of its section, and how the section moves and tilts with the
/// unknowns: `(unknown, way, tilt)`, for one plane.
struct Speck {
    mass: f64,
    own: [f64; 3],
    by: Vec<(usize, f64, f64)>,
}

impl Speck {
    /// Where it is in the axes of the shaft: the section turned by the tilt, to its square.
    fn at(&self, q: &[f64]) -> [f64; 3] {
        let n = q.len() / 2;
        let of = |p: usize| {
            let own = self.by.iter();
            own.fold([0.0; 2], |s, (i, way, tilt)| {
                [s[0] + way * q[p * n + i], s[1] + tilt * q[p * n + i]]
            })
        };
        let ([x, a], [y, b]) = (of(0), of(1));
        let [u, v, w] = self.own;
        let leans = a * u + b * v;
        [
            x + u + a * w - 0.5 * a * leans,
            y + v + b * w - 0.5 * b * leans,
            w - leans - 0.5 * w * (a * a + b * b),
        ]
    }
}

/// The material, and of each point along the shaft the ways its bending goes: stiffness and
/// the bending with each unknown.
type Bends = Vec<(f64, Vec<(usize, f64)>)>;

fn material(r: &UnevenRotor) -> (Vec<Speck>, Bends) {
    let (mut specks, mut bends) = (Vec::new(), Vec::new());
    let n = r.rotor.plane();
    for (piece, off) in r.rotor.shaft.iter().zip(&r.shaft) {
        let length = r.rotor.stations[piece.gap + 1] - r.rotor.stations[piece.gap];
        let (area, second) = (piece.area(), piece.second_moment());
        for [x, weight] in GAUSS {
            let [way, _, turn, bend] = shapes(x, length, 0.0);
            let first = 2 * piece.gap;
            for (angle, part) in [
                (off.angle, 1.0 + off.part),
                (off.angle + 0.5 * std::f64::consts::PI, 1.0 - off.part),
            ] {
                let (s, c) = angle.sin_cos();
                // Four masses with the area and both second moments of the section.
                let far = (2.0 * second * part / area).sqrt();
                for far in [far, -far] {
                    specks.push(Speck {
                        mass: 0.25 * weight * length * piece.density * area,
                        own: [far * c, far * s, 0.0],
                        by: (0..4).map(|i| (first + i, way[i], turn[i])).collect(),
                    });
                }
                let along = (0..4).flat_map(|i| {
                    [(first + i, c * bend[i]), (n + first + i, s * bend[i])].into_iter()
                });
                bends.push((
                    weight * length * piece.young * second * part,
                    along.collect(),
                ));
            }
        }
    }
    for d in &r.rotor.discs {
        // `polar = 4 m r²`, `diametral = 2 m (r² + c²)` for six masses `m`.
        let one = d.mass / 6.0;
        let across = d.polar / (4.0 * one);
        let (r, c) = (across.sqrt(), (d.diametral / (2.0 * one) - across).sqrt());
        for side in [1.0, -1.0] {
            for own in [[r, 0.0, 0.0], [0.0, r, 0.0], [0.0, 0.0, c]] {
                specks.push(Speck {
                    mass: one,
                    own: own.map(|v| side * v),
                    by: vec![(2 * d.station, 1.0, 0.0), (2 * d.station + 1, 0.0, 1.0)],
                });
            }
        }
    }
    (specks, bends)
}

/// The force that every unknown needs for the motion `q + v t + a t² / 2`, at `t = 0`.
fn needs(r: &UnevenRotor, [q, v, a]: [&[f64]; 3]) -> Vec<f64> {
    let (specks, bends) = material(r);
    let size = q.len();
    let mut out = vec![0.0; size];
    let h = 1e-2;
    let moved = |t: f64| -> Vec<f64> {
        (0..size)
            .map(|i| q[i] + v[i] * t + 0.5 * a[i] * t * t)
            .collect()
    };
    let times = [moved(-h), moved(0.0), moved(h)];
    for s in &specks {
        // From outside, with the turning of the shaft in it.
        let outside = |k: usize| {
            let [x, y, z] = s.at(&times[k]);
            let (sin, cos) = (SPEED * (k as f64 - 1.0) * h).sin_cos();
            [cos * x - sin * y, sin * x + cos * y, z]
        };
        let [before, now, after] = [0, 1, 2].map(outside);
        // Of the turning alone the difference is this much too small.
        let short = {
            let half = 0.5 * SPEED * h;
            (half.sin() / half).powi(2)
        };
        let faster: Vec<f64> = (0..3)
            .map(|k| (before[k] - 2.0 * now[k] + after[k]) / (h * h))
            .collect();
        // What a point at rest in the shaft would have, put right.
        let own = [
            -SPEED * SPEED * now[0] * (1.0 - short),
            -SPEED * SPEED * now[1] * (1.0 - short),
            0.0,
        ];
        for (i, out) in out.iter_mut().enumerate() {
            let step = |e: f64| {
                let mut to = q.to_vec();
                to[i] += e;
                s.at(&to)
            };
            let (up, down) = (step(0.5), step(-0.5));
            for k in 0..3 {
                *out += s.mass * (faster[k] + own[k]) * (up[k] - down[k]);
            }
        }
    }
    // The energy of the bending, and its loss, which only sees the shaft's own motion.
    for (stiff, along) in &bends {
        let of = |x: &[f64]| along.iter().map(|(i, b)| b * x[*i]).sum::<f64>();
        let bent = stiff * (of(q) + LOSS * of(v));
        for (i, b) in along {
            out[*i] += bent * b;
        }
    }
    for b in &r.rotor.bearings {
        let (x, y) = (2 * b.station, size / 2 + 2 * b.station);
        // The speed seen from outside, in the axes of the shaft.
        out[x] += STIFF * q[x] + DAMPED * (v[x] - SPEED * q[y]);
        out[y] += STIFF * q[y] + DAMPED * (v[y] + SPEED * q[x]);
    }
    out
}

/// Mass, damping and stiffness each against the points of the material, for motions with
/// nothing special about them.
#[test]
fn the_turned_equations_are_those_of_the_material() {
    let r = rotor();
    let m = r.turned(SPEED).unwrap().all;
    let size = 2 * r.rotor.plane();
    let any = |seed: f64| -> Vec<f64> {
        (0..size)
            .map(|i| (seed * (i as f64 + 1.0) + seed * seed).sin())
            .collect()
    };
    // So small that the squares of the tilt are nothing.
    let small = 1e-4;
    let still = vec![0.0; size];
    for (which, matrix) in [&m.stiffness, &m.damping, &m.mass].into_iter().enumerate() {
        for seed in [1.3, 2.9] {
            let way = any(seed);
            let of = |sign: f64| {
                let own: Vec<f64> = way.iter().map(|w| sign * small * w).collect();
                let mut all = [&still[..]; 3];
                all[which] = &own;
                needs(&r, all)
            };
            let (up, down) = (of(1.0), of(-1.0));
            for i in 0..size {
                let want = (up[i] - down[i]) / (2.0 * small);
                let got: f64 = (0..size).map(|j| matrix[(i, j)] * way[j]).sum();
                assert!(
                    (got - want).abs() < 2e-4 * want.abs().max(1.0),
                    "matrix {which}, unknown {i}: {got}, not {want}"
                );
            }
        }
    }
}
