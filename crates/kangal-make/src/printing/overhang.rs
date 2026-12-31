// SPDX-License-Identifier: AGPL-3.0-or-later
//! Undersides that hang in the air: too flat to carry themselves and too
//! wide to be bridged.

use crate::part::Part;
use crate::shop::PrintLimits;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::parallel;

/// The part stands on what lies this near to its lowest point, mm.
const BED: f64 = 0.02;
/// Bridges are looked for along so many lines through a spot.
const LINES: usize = 8;
/// Below this angle to the horizontal an underside is a ceiling, which can be
/// a bridge; steeper ones hang from their edge.
const CEILING: f64 = 10.0 * std::f64::consts::PI / 180.0;

/// What hangs of one face.
#[derive(Clone, Debug)]
pub struct Hanging {
    pub face: FaceId,
    /// The flattest place, from the horizontal.
    pub angle: f64,
    /// The widest bridge, when both its ends are held.
    pub span: Option<f64>,
    /// The area that needs support.
    pub area: f64,
    pub at: DVec3,
}

/// The overhangs of a part in one direction, and what holds them.
#[derive(Clone, Debug, Default)]
pub struct Overhangs {
    pub hanging: Vec<Hanging>,
    /// The room below the hanging places, mm³.
    pub below: f64,
    /// The area the part stands on.
    pub bed: f64,
    /// Which faces those are, and how much of each, mm².
    pub laid: Vec<(FaceId, f64)>,
    /// The faces supports would stand on instead of the plate, mm² seen from
    /// above.
    pub on: Vec<(FaceId, f64)>,
    pub height: f64,
}

/// A spot that hangs: its angle, bridge and the room below it.
struct Hung {
    angle: f64,
    span: Option<f64>,
    room: f64,
    /// What the support stands on, unless it is the plate, and the area seen
    /// from above.
    on: Option<(FaceId, f64)>,
}

pub fn overhangs(part: &Part, limits: &PrintLimits, up: DVec3) -> Overhangs {
    let [low, high] = part.spans(&[up])[0];
    let spots = parallel::map(part.spots.len(), |i| {
        let s = &part.spots[i];
        let down = -s.n.dot(up);
        if down <= 0.0 || s.p.dot(up) - low < BED {
            return None;
        }
        let angle = down.min(1.0).acos();
        if angle >= limits.overhang - 1e-6 {
            return None;
        }
        let span = bridge(part, s.p - up * (1e-3 * part.size()), up);
        if span.is_some_and(|w| w <= limits.bridge) {
            return None;
        }
        // Support stands on the bed or on the part below.
        let free = part.hit(s.p + s.n * part.off(), -up);
        let far = free.map_or(s.p.dot(up) - low, |h| h.0);
        Some(Hung {
            angle,
            span,
            room: s.area * down * far,
            on: free.map(|h| (h.1, s.area * down)),
        })
    });
    let mut out = Overhangs {
        height: high - low,
        ..Overhangs::default()
    };
    for (s, hung) in part.spots.iter().zip(spots) {
        if s.n.dot(up) < -0.999 && s.p.dot(up) - low < BED {
            out.bed += s.area;
            count(&mut out.laid, s.face, s.area);
        }
        let Some(hung) = hung else { continue };
        out.below += hung.room;
        if let Some((face, area)) = hung.on {
            count(&mut out.on, face, area);
        }
        match out.hanging.last_mut().filter(|h| h.face == s.face) {
            Some(h) => {
                h.area += s.area;
                if hung.angle < h.angle {
                    (h.angle, h.at) = (hung.angle, s.p);
                }
                h.span = match (h.span, hung.span) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    // One place held on one side only: no bridge.
                    _ => None,
                };
            }
            None => out.hanging.push(Hanging {
                face: s.face,
                angle: hung.angle,
                span: hung.span,
                area: s.area,
                at: s.p,
            }),
        }
    }
    out
}

fn count(all: &mut Vec<(FaceId, f64)>, face: FaceId, area: f64) {
    match all.iter_mut().find(|a| a.0 == face) {
        Some(own) => own.1 += area,
        None => all.push((face, area)),
    }
}

impl Hanging {
    /// A ceiling held at both ends.
    pub fn is_bridge(&self) -> bool {
        self.span.is_some() && self.angle < CEILING
    }
}

/// The shortest way across through `p`, just below a ceiling, with something
/// to stand on at both ends.
fn bridge(part: &Part, p: DVec3, up: DVec3) -> Option<f64> {
    let (x, y) = up.any_orthonormal_pair();
    let ways = (0..LINES).filter_map(|k| {
        let (s, c) = (std::f64::consts::PI * k as f64 / LINES as f64).sin_cos();
        let d = x * c + y * s;
        Some(part.hit(p, d)?.0 + part.hit(p, -d)?.0)
    });
    ways.reduce(f64::min)
}
