// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blade of a sector as strips of thin plates
//! (docs/design/blades-in-the-stream.md): its faces are cut at the middle
//! radius of each strip, and the chord is the main direction of the cut.

use super::super::{BodyFace, WheelPlan};
use super::stream::BladeStream;
use crate::compute::solve_error;
use crate::supports::sides;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::loaded::WheelWave;
use kangal_response::stream::{Moves, Strip};
use kangal_response::Complex;

/// The stream meets a blade within this angle, rad (20 degrees): beyond, it
/// does not stay on it.
const MET: f64 = 0.35;
/// A chord is less turned from the axis than this, rad (80 degrees).
const LEANT: f64 = 1.396;

/// A point of a cut: between two nodes, how near to the second, and how the
/// motion square to the chord is read there.
struct Point {
    nodes: [usize; 2],
    part: f64,
    /// Up, as the lift of a gust counts.
    up: DVec3,
    /// Along the chord, -1 at the front to 1 at the back.
    along: f64,
    /// So much of the outline is its own, mm.
    weight: f64,
}

/// A strip with where it is and what it is made of.
pub(super) struct Section {
    /// At 1 rad/s.
    pub strip: Strip,
    pub radius: f64,
    /// The angle of its middle about the axis, rad, and how far down the
    /// stream it lies, mm.
    pub angle: f64,
    pub down: f64,
    /// The angle between the stream and the chord, rad.
    pub met: f64,
    /// Speeds of the stream through the row and along it, against the
    /// turning, mm/s at 1 rad/s.
    pub stream: [f64; 2],
    points: Vec<Point>,
}

/// The axes about which the wheel turns, as [`super::force`] has them.
struct About {
    point: DVec3,
    axis: DVec3,
    /// Down the stream.
    down: DVec3,
    first: DVec3,
}

impl About {
    fn radius(&self, p: DVec3) -> f64 {
        (p - self.point).reject_from_normalized(self.axis).length()
    }

    fn angle(&self, p: DVec3) -> f64 {
        let out = (p - self.point).reject_from_normalized(self.axis);
        out.dot(self.axis.cross(self.first))
            .atan2(out.dot(self.first))
    }

    /// With the turning, at `p`.
    fn ahead(&self, p: DVec3) -> DVec3 {
        self.axis.cross(p - self.point).normalize_or_zero()
    }
}

/// An angle in `(-pi, pi]`.
fn half_turn(angle: f64) -> f64 {
    let (s, c) = angle.sin_cos();
    s.atan2(c)
}

fn refuse(why: String) -> AnalysisError {
    AnalysisError::Condition(why)
}

/// The flat triangles of `faces`.
fn triangles(meshed: &Meshed, faces: &[BodyFace]) -> Result<Vec<[u32; 3]>, AnalysisError> {
    let mut out = Vec::new();
    for f in faces {
        for (e, side) in sides(&meshed.mesh, f.face).map_err(solve_error)? {
            out.extend(meshed.mesh.face_triangles(*e as usize, *side as usize));
        }
    }
    Ok(out)
}

/// The strips of the blade, from the hub outwards.
pub(super) fn sections(
    meshed: &Meshed,
    wheel: &WheelPlan,
    stream: &BladeStream,
) -> Result<Vec<Section>, AnalysisError> {
    let axis = wheel.direction.normalize();
    let about = About {
        point: wheel.point,
        axis,
        down: axis * stream.along.signum(),
        first: axis.any_orthonormal_vector(),
    };
    let places = meshed.places();
    let triangles = triangles(meshed, &stream.faces)?;
    let radii: Vec<f64> = places.iter().map(|p| about.radius(*p)).collect();
    let own = || triangles.iter().flatten().map(|n| radii[*n as usize]);
    let low = own().fold(f64::INFINITY, f64::min);
    let high = own().fold(0.0, kangal_field::larger);
    if !(low > 0.0 && high > low) {
        return Err(refuse(
            "the stream passes no blade: pick the faces of the blade on both sides, from the hub \
             to the tip"
                .into(),
        ));
    }
    let width = (high - low) / stream.strips as f64;
    (0..stream.strips)
        .map(|i| {
            let radius = low + (i as f64 + 0.5) * width;
            let mut cut = Vec::new();
            for t in &triangles {
                let mut ends = Vec::new();
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let nodes = [a as usize, b as usize];
                    let [from, to] = nodes.map(|n| radii[n] - radius);
                    if from * to < 0.0 || (from == 0.0 && to != 0.0) {
                        let part = from / (from - to);
                        let place = places[nodes[0]].lerp(places[nodes[1]], part);
                        ends.push((nodes, part, place));
                    }
                }
                if let [a, b] = ends[..] {
                    let weight = 0.5 * a.2.distance(b.2);
                    cut.extend([a, b].map(|(n, p, at)| (n, p, at, weight)));
                }
            }
            section(&about, wheel.sectors, stream, radius, width, cut)
        })
        .collect()
}

/// Two nodes, the part of the way between them, the place, its weight.
type Cut = ([usize; 2], f64, DVec3, f64);

fn section(
    about: &About,
    sectors: usize,
    stream: &BladeStream,
    radius: f64,
    width: f64,
    cut: Vec<Cut>,
) -> Result<Section, AnalysisError> {
    let at = format!("the blade at the radius {radius:.1} mm");
    let Some(first) = cut.first() else {
        return Err(refuse(format!("{at} is not cut by its strip")));
    };
    // The cylinder laid flat: down the stream, and against the turning.
    let start = about.angle(first.2);
    let flat = |p: DVec3| {
        let turned = half_turn(about.angle(p) - start);
        [(p - about.point).dot(about.down), -radius * turned]
    };
    let places: Vec<[f64; 2]> = cut.iter().map(|c| flat(c.2)).collect();
    let mean = |of: &dyn Fn(&[f64; 2]) -> f64| {
        let all = places.iter().zip(&cut);
        let sum: f64 = all.map(|(p, c)| of(p) * c.3).sum();
        sum / cut.iter().map(|c| c.3).sum::<f64>()
    };
    let [x, y] = [mean(&|p| p[0]), mean(&|p| p[1])];
    let [xx, yy] = [mean(&|p| (p[0] - x).powi(2)), mean(&|p| (p[1] - y).powi(2))];
    let xy = mean(&|p| (p[0] - x) * (p[1] - y));
    // Between a quarter turn back and one ahead: down the stream.
    let stagger = 0.5 * (2.0 * xy).atan2(xx - yy);
    let (s, c) = stagger.sin_cos();
    let along = |p: &[f64; 2]| (p[0] - x) * c + (p[1] - y) * s;
    let front = places.iter().map(along).fold(f64::INFINITY, f64::min);
    let back = places.iter().map(along).fold(f64::NEG_INFINITY, f64::max);
    let half = 0.5 * (back - front);
    if !(half > 0.0 && stagger.abs() < LEANT) {
        return Err(refuse(format!(
            "{at} stands across the axis, not along a stream through the wheel"
        )));
    }
    let off = 0.5 * (front + back);
    let middle = [x + off * c, y + off * s];
    let speeds = stream.at(radius);
    let comes = speeds[1].atan2(speeds[0]);
    let met = comes - stagger;
    if met.abs() > MET {
        return Err(refuse(format!(
            "the stream comes to {at} at {:.0} degrees to the axis, and the blade stands at {:.0}: \
             it does not stay on it. Correct the speed of the stream, its turn ahead of the blades \
             or the direction of turning",
            comes.to_degrees(),
            stagger.to_degrees()
        )));
    }
    let points = cut.iter().zip(&places).map(|(cut, flat)| Point {
        nodes: cut.0,
        part: cut.1,
        up: about.down * -s - about.ahead(cut.2) * c,
        along: (along(flat) - off) / half,
        weight: cut.3,
    });
    Ok(Section {
        strip: Strip {
            width,
            half_chord: half,
            distance: std::f64::consts::TAU * radius / sectors as f64,
            stagger,
            speed: speeds[0].hypot(speeds[1]),
            density: stream.density,
        },
        radius,
        angle: start - middle[1] / radius,
        down: middle[0],
        met,
        stream: speeds,
        points: points.collect(),
    })
}

impl Section {
    /// How `wave` moves it, `back`: run the other way than its shape says.
    /// The straight line that comes nearest to the motion of its points.
    pub fn moved(&self, wave: &WheelWave, back: bool) -> Moves {
        let way = if back { -1.0 } else { 1.0 };
        let half = self.strip.half_chord;
        let at = |shape: &[f64], n: usize| DVec3::from_slice(&shape[3 * n..3 * n + 3]);
        let [mut count, mut arm, mut square] = [0.0; 3];
        let [mut sum, mut turn] = [Complex::ZERO; 2];
        for p in &self.points {
            let of = |shape: &[f64]| {
                let [a, b] = p.nodes.map(|n| at(shape, n));
                a.lerp(b, p.part).dot(p.up) / half
            };
            let up = Complex::new(of(&wave.re), way * of(&wave.im));
            let arms = p.weight * p.along;
            count += p.weight;
            arm += arms;
            square += arms * p.along;
            sum += up * p.weight;
            turn += up * arms;
        }
        // up = -down - turned x
        let size = count * square - arm * arm;
        Moves {
            down: (turn * arm - sum * square) * (1.0 / size),
            turned: (sum * arm - turn * count) * (1.0 / size),
        }
    }
}
