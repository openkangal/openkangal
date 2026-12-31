// SPDX-License-Identifier: AGPL-3.0-or-later
//! A multi-sections surface that runs along its guides in the tangent planes
//! of the surfaces they lie on, and with their curvature
//! (docs/design/gsd-depth.md §1, "Tangent along the guides").
//!
//! The surface holds the guide already, so it is tangent to the support there
//! as soon as the row across the guide leaves it in the tangent plane, and
//! has its curvature as soon as that row bends like the support (Pegna and
//! Wolter 1992). What a row lacks of either is added by a term that starts at
//! the guide and is gone, with its first two derivatives, at the next one.
//! The sections must have it themselves: what little they lack is taken off
//! the rows between them, so the surface still runs through all of them.

use super::fitted::Row;
use super::SurfError;
use crate::gsd_ops::normal_curvature;
use crate::surface::Surface;
use glam::DVec3;

/// The step of the differences at a guide, as a share of the sections' range.
const STEP: f64 = 1e-3;

/// The sine of the largest angle (half a degree) between a section and the
/// support where it crosses the guide.
const TANGENT: f64 = 8.7e-3;

/// How far the bend of a section may differ from the support's: a share of
/// the greater of the two, and a curvature (1/mm) that counts as none.
const BEND_SHARE: f64 = 0.02;
const BEND_NONE: f64 = 1e-4;

/// The room beside a guide, as a share of the range, under which there is no
/// surface on that side.
const NO_ROOM: f64 = 1e-6;

/// What the rows are read against.
#[derive(Clone, Copy)]
pub(super) struct Across {
    pub range: [f64; 2],
    pub closed: bool,
}

impl Across {
    fn period(&self) -> f64 {
        self.range[1] - self.range[0]
    }

    /// The way from the guide at `places[g]` to the next guide, or to the end
    /// of an open row, on the side `way` (1 or -1).
    fn room(&self, places: &[f64], g: usize, way: f64) -> f64 {
        let at = places[g];
        let end = if self.closed {
            // Alone on a ring, half of it to each side.
            0.5 * self.period()
        } else if way > 0.0 {
            self.range[1] - at
        } else {
            at - self.range[0]
        };
        let mut next = f64::INFINITY;
        for (k, p) in places.iter().enumerate() {
            if k == g {
                continue;
            }
            let mut d = (p - at) * way;
            if self.closed {
                d = d.rem_euclid(self.period());
            }
            if d > NO_ROOM * self.period() {
                next = next.min(d);
            }
        }
        if next.is_finite() && (self.closed || next < end) {
            next
        } else {
            end
        }
    }

    /// The signed way from the guide at `at` to `u`.
    fn off(&self, u: f64, at: f64) -> f64 {
        let d = u - at;
        if self.closed {
            d - self.period() * (d / self.period()).round()
        } else {
            d
        }
    }

    /// The signed way from `at` to `u` on the side `way`, for terms that may
    /// reach more than half round a ring.
    fn along(&self, u: f64, at: f64, way: f64) -> f64 {
        if self.closed {
            way * ((u - at) * way).rem_euclid(self.period())
        } else {
            self.off(u, at)
        }
    }
}

/// One side of one guide.
struct Side {
    guide: usize,
    way: f64,
    /// What every section lacks, of the slope and of the bend.
    nodes: [Vec<DVec3>; 2],
}

/// The guides that have supports.
pub(super) struct GuideSides<'a> {
    supports: &'a [Vec<Surface>],
    curved: bool,
    across: Across,
    sides: Vec<Side>,
}

/// The first and second derivative of `row` on the side `way` of `u`, and
/// the point there.
fn leaving(row: &Row, u: f64, way: f64, h: f64) -> [DVec3; 3] {
    let p = [0.0, 1.0, 2.0, 3.0, 4.0].map(|k| row(u + way * h * k));
    let d1 = (p[0] * -25.0 + p[1] * 48.0 - p[2] * 36.0 + p[3] * 16.0 - p[4] * 3.0) / (12.0 * h);
    let d2 =
        (p[0] * 35.0 - p[1] * 104.0 + p[2] * 114.0 - p[3] * 56.0 + p[4] * 11.0) / (12.0 * h * h);
    [p[0], d1 * way, d2]
}

/// What a row lacks at a guide.
struct Lack {
    /// To be added to the slope and to the bend.
    more: [DVec3; 2],
    /// The sine of the angle off the tangent plane.
    sine: f64,
    /// The row's curvature towards the support's normal and the support's.
    bend: [f64; 2],
}

fn lack(row: &Row, faces: &[Surface], plane: DVec3, u: f64, way: f64, h: f64) -> Lack {
    let [p, d1, d2] = leaving(row, u, way, h);
    let Some((face, uv)) = (faces.iter())
        .map(|s| {
            let (uv, q) = s.closest(p);
            (q.distance(p), s, uv)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| (x.1, x.2))
    else {
        return Lack {
            more: [DVec3::ZERO; 2],
            sine: 0.0,
            bend: [0.0; 2],
        };
    };
    let n = face.normal(uv).normalize_or_zero();
    // Moved within the row's own plane where that turns the row.
    let flat = n - plane * n.dot(plane);
    let push = if flat.length_squared() > 0.1 {
        flat / flat.length_squared()
    } else {
        n
    };
    let speed = d1.length_squared().max(1e-300);
    let way = (d1 - n * d1.dot(n)).normalize_or_zero();
    let wanted = normal_curvature(face, uv, n, way).unwrap_or(0.0);
    let has = d2.dot(n);
    Lack {
        more: [push * -d1.dot(n), push * (wanted * speed - has)],
        sine: d1.dot(n).abs() / speed.sqrt(),
        bend: [has / speed, wanted],
    }
}

/// Nothing from 1 on, with its first two derivatives; flat at 0.
fn fading(x: f64) -> f64 {
    if x >= 1.0 {
        0.0
    } else {
        (1.0 - x * x).powi(3)
    }
}

impl<'a> GuideSides<'a> {
    /// `rows`: the row through every section with the normal of its plane and
    /// the places of all guides there.
    pub fn new(
        supports: &'a [Vec<Surface>],
        curved: bool,
        across: Across,
        rows: &[(Row, DVec3, Vec<f64>)],
    ) -> Result<GuideSides<'a>, SurfError> {
        let h = STEP * across.period();
        let mut sides = Vec::new();
        for (guide, faces) in supports.iter().enumerate() {
            if faces.is_empty() {
                continue;
            }
            // At a corner of the sections only one side may be on the support.
            let mut refused: Option<(usize, f64)> = None;
            let mut taken = false;
            for way in [1.0, -1.0] {
                if rows
                    .iter()
                    .any(|r| across.room(&r.2, guide, way) <= NO_ROOM * across.period())
                {
                    continue;
                }
                let lacks: Vec<Lack> = rows
                    .iter()
                    .map(|(row, plane, places)| lack(row, faces, *plane, places[guide], way, h))
                    .collect();
                let worst = (lacks.iter().enumerate())
                    .map(|(k, l)| (k, l.sine))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap_or((0, 0.0));
                if worst.1 > TANGENT {
                    if refused.is_none_or(|r| worst.1 < r.1) {
                        refused = Some(worst);
                    }
                    continue;
                }
                if curved {
                    let other = lacks.iter().position(|l| {
                        let [has, wanted] = l.bend;
                        let most = BEND_SHARE * has.abs().max(wanted.abs());
                        (has - wanted).abs() > most.max(BEND_NONE)
                    });
                    if let Some(section) = other {
                        return Err(SurfError::GuideBend { guide, section });
                    }
                }
                taken = true;
                sides.push(Side {
                    guide,
                    way,
                    nodes: [0, 1].map(|k| lacks.iter().map(|l| l.more[k]).collect()),
                });
            }
            if let (false, Some((section, sine))) = (taken, refused) {
                return Err(SurfError::GuideTangent {
                    guide,
                    section,
                    angle: sine.min(1.0).asin(),
                });
            }
        }
        Ok(GuideSides {
            supports,
            curved,
            across,
            sides,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.sides.is_empty()
    }

    /// `row` laid onto the supports: the row in the plane of normal `plane`,
    /// with the guides at `places` and the sections' shares `weights` in it.
    pub fn laid<'r>(&self, row: Row<'r>, plane: DVec3, places: &[f64], weights: &[f64]) -> Row<'r> {
        let across = self.across;
        let h = STEP * across.period();
        let mut out = row;
        for order in 0..if self.curved { 2 } else { 1 } {
            let terms: Vec<(f64, f64, f64, DVec3)> = self
                .sides
                .iter()
                .map(|s| {
                    let at = places[s.guide];
                    let own = lack(&out, &self.supports[s.guide], plane, at, s.way, h).more[order];
                    let taken: DVec3 = (s.nodes[order].iter().zip(weights))
                        .map(|(n, w)| *n * *w)
                        .sum();
                    (at, s.way, across.room(places, s.guide, s.way), own - taken)
                })
                .collect();
            let under = out;
            out = std::rc::Rc::new(move |u: f64| {
                let mut p = under(u);
                for &(at, way, room, more) in &terms {
                    let x = across.along(u, at, way);
                    if x * way <= 0.0 || x.abs() >= room {
                        continue;
                    }
                    let rise = if order == 0 { x } else { 0.5 * x * x };
                    p += more * (rise * fading(x.abs() / room));
                }
                p
            });
        }
        out
    }
}
