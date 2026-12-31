// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list for the saw (docs/design/frame.md, "Saw list"): what each bar is cut
//! from, how long, at which angles, and which bars are the same piece.
//!
//! Two bars are the same when one of the turns that leave the profile as it is lays
//! every cut of the one on a cut of the other: also end for end. Mirror images are
//! not the same.

use super::corner::ends;
use super::make::local;
use super::{Bar, Cut, Frame, Made, PlateKind};
use crate::body::Failure;
use glam::{DVec2, DVec3};
use kangal_kernel::extents;
use kangal_kernel::measure::solid_properties;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// Pieces nearer than this in length are one, mm.
const LENGTH: f64 = 0.05;
/// The same for directions: 0.05 degrees.
const ANGLE: f64 = 8.7e-4;

/// Bars that are the same piece.
#[derive(Clone, Debug, PartialEq)]
pub struct SawRow {
    /// The keys of the bars.
    pub bars: Vec<Vec<u32>>,
    pub profile: String,
    /// From the longest point to the longest point, mm.
    pub length: f64,
    /// How far each end leans from the square cut, rad; none: more than one cut, or
    /// one that is not flat.
    pub ends: [Option<f64>; 2],
    /// Between the ways the two ends lean, rad: 0, both sides lean to each other;
    /// half a turn, they run side by side. None unless both lean.
    pub twist: Option<f64>,
    /// mm³ of one.
    pub volume: f64,
    /// mm² of the profile.
    pub area: f64,
}

/// Plates that are the same.
#[derive(Clone, Debug, PartialEq)]
pub struct PlateRow {
    pub plates: Vec<Vec<u32>>,
    pub what: &'static str,
    /// Length and width of the rectangle it is cut from, thickness, mm.
    pub size: [f64; 3],
    pub volume: f64,
}

/// One cut in the frame of its bar: the width and the height of the section from the
/// middle of its box, and the length from the first point of the piece.
#[derive(Clone, Debug)]
enum Cutter {
    Flat {
        normal: DVec3,
        /// Where it meets the middle of the box.
        at: f64,
    },
    Round {
        profile: Known,
        round: bool,
        at: DVec3,
        along: DVec3,
        up: DVec3,
    },
}

/// What a profile is known by: name, area, changed over.
type Known = (String, f64, bool);

fn known(cut: &Cut) -> Known {
    (cut.name.clone(), cut.area, cut.handed)
}

struct Piece<'a> {
    bar: &'a Bar,
    length: f64,
    cutters: Vec<Cutter>,
}

/// A turn of a piece in its own frame.
#[derive(Clone, Copy, Debug)]
enum Turn {
    /// About its length.
    About(f64),
    /// Half a turn about an axis across it, at this angle in the section.
    Over(f64),
}

impl Turn {
    fn section(self, p: DVec2) -> DVec2 {
        match self {
            Turn::About(a) => DVec2::from_angle(a).rotate(p),
            Turn::Over(a) => {
                let axis = DVec2::from_angle(a);
                2.0 * axis * axis.dot(p) - p
            }
        }
    }

    fn vector(self, d: DVec3) -> DVec3 {
        let z = match self {
            Turn::About(_) => d.z,
            Turn::Over(_) => -d.z,
        };
        self.section(d.truncate()).extend(z)
    }

    fn point(self, p: DVec3, length: f64) -> DVec3 {
        let moved = self.vector(p);
        match self {
            Turn::About(_) => moved,
            Turn::Over(_) => moved + DVec3::Z * length,
        }
    }
}

impl Cutter {
    fn turned(&self, turn: Turn, length: f64) -> Cutter {
        match self {
            Cutter::Flat { normal, at } => Cutter::Flat {
                normal: turn.vector(*normal),
                at: match turn {
                    Turn::About(_) => *at,
                    Turn::Over(_) => length - at,
                },
            },
            Cutter::Round {
                profile,
                round,
                at,
                along,
                up,
            } => Cutter::Round {
                profile: profile.clone(),
                round: *round,
                at: turn.point(*at, length),
                along: turn.vector(*along),
                up: turn.vector(*up),
            },
        }
    }

    fn is(&self, other: &Cutter) -> bool {
        let near = |a: DVec3, b: DVec3, by: f64| (a - b).length() < by;
        match (self, other) {
            (Cutter::Flat { normal: a, at: p }, Cutter::Flat { normal: b, at: q }) => {
                near(*a, *b, ANGLE) && (p - q).abs() < LENGTH
            }
            (
                Cutter::Round {
                    profile: a,
                    round: true,
                    at: p,
                    along: d,
                    ..
                },
                Cutter::Round {
                    profile: b,
                    round: true,
                    at: q,
                    along: e,
                    ..
                },
            ) => a == b && near(*p, *q, LENGTH) && (near(*d, *e, ANGLE) || near(*d, -*e, ANGLE)),
            (
                Cutter::Round {
                    profile: a,
                    round: false,
                    at: p,
                    along: d,
                    up: u,
                },
                Cutter::Round {
                    profile: b,
                    round: false,
                    at: q,
                    along: e,
                    up: v,
                },
            ) => a == b && near(*p, *q, LENGTH) && near(*d, *e, ANGLE) && near(*u, *v, ANGLE),
            _ => false,
        }
    }

    /// The way it leans, in the section.
    fn way(&self) -> Option<f64> {
        let d = match self {
            Cutter::Flat { normal, .. } => *normal,
            Cutter::Round { along, .. } => *along,
        };
        let flat = d.truncate();
        (flat.length() > ANGLE).then(|| flat.to_angle())
    }
}

/// The turns that may lay `a` on `b`.
fn turns(a: &Piece, b: &Piece) -> Vec<Turn> {
    if a.bar.cut.is_round() {
        let ways = |p: &Piece| p.cutters.iter().filter_map(Cutter::way).collect::<Vec<_>>();
        let mut out = vec![Turn::About(0.0), Turn::Over(0.0)];
        for x in ways(a) {
            for y in ways(b) {
                // The far end of a line across the tube is as good as its near one.
                for y in [y, y + std::f64::consts::PI] {
                    out.push(Turn::About(y - x));
                    out.push(Turn::Over(0.5 * (x + y)));
                    out.push(Turn::Over(0.5 * (x + y) + FRAC_PI_2));
                }
            }
        }
        return out;
    }
    let quarters = (0..4).map(|k| Turn::About(f64::from(k) * FRAC_PI_2));
    let over = (0..4).map(|k| Turn::Over(f64::from(k) * FRAC_PI_4));
    let all = quarters.chain(over);
    all.filter(|t| a.bar.cut.same_after(|d| t.section(d)))
        .collect()
}

fn same(a: &Piece, b: &Piece) -> bool {
    if known(&a.bar.cut) != known(&b.bar.cut)
        || (a.length - b.length).abs() > LENGTH
        || a.cutters.len() != b.cutters.len()
    {
        return false;
    }
    turns(a, b).into_iter().any(|t| {
        let mut left: Vec<&Cutter> = b.cutters.iter().collect();
        a.cutters.iter().all(|c| {
            let moved = c.turned(t, a.length);
            let at = left.iter().position(|o| moved.is(o));
            at.map(|i| left.swap_remove(i)).is_some()
        })
    })
}

/// The bars, equal ones in one row, and the plates.
pub fn list(data: &Frame, made: &Made) -> Result<(Vec<SawRow>, Vec<PlateRow>), Failure> {
    let layout = &made.layout;
    let (cuts, _) = ends(data, layout)?;
    let mut pieces: Vec<Piece> = Vec::new();
    let mut rows: Vec<SawRow> = Vec::new();
    for ((bar, cut), found) in layout.bars.iter().zip(&cuts).zip(&made.found) {
        let t = bar.along();
        let spans = extents::along(&found.body.solid, &[t]);
        let (spans, _) = spans.ok_or("err_frame_section")?;
        let [from, to] = spans[0].map(|x| x - bar.ends[0].dot(t));
        let length = to - from;
        let middle = 0.5 * (bar.cut.low + bar.cut.high) - bar.cut.origin;
        // The frame of the piece.
        let point = |p: DVec3| local(bar, p) - middle.extend(from);
        let vector = |d: DVec3| DVec3::new(d.dot(bar.u), d.dot(bar.v), d.dot(t));
        let mut cutters = Vec::new();
        let mut lean = [None, None];
        let mut ways = [None, None];
        for (e, end) in cut.iter().enumerate() {
            for [p, normal] in &end.planes {
                let normal = vector(*normal);
                let at = point(*p).dot(normal) / normal.z;
                cutters.push(Cutter::Flat { normal, at });
            }
            for &o in &end.copes {
                let other = &layout.bars[o];
                cutters.push(Cutter::Round {
                    profile: known(&other.cut),
                    round: other.cut.is_round(),
                    at: point(layout.nodes[bar.nodes[e]]),
                    along: vector(other.along()),
                    up: vector(other.v),
                });
            }
            lean[e] = match (&end.planes[..], end.copes.is_empty()) {
                ([], true) => Some(0.0),
                ([[_, normal]], true) => {
                    let normal = vector(*normal);
                    ways[e] = Some(normal.truncate()).filter(|w| w.length() > ANGLE);
                    Some(normal.z.abs().min(1.0).acos())
                }
                _ => None,
            };
        }
        let twist = match ways {
            [Some(a), Some(b)] => Some(a.angle_to(b).abs()),
            _ => None,
        };
        let piece = Piece {
            bar,
            length,
            cutters,
        };
        if let Some(at) = pieces.iter().position(|p| same(p, &piece)) {
            rows[at].bars.push(bar.key.clone());
            continue;
        }
        let whole = solid_properties(&found.body.solid).ok_or("err_frame_section")?;
        rows.push(SawRow {
            bars: vec![bar.key.clone()],
            profile: bar.cut.name.clone(),
            length,
            ends: lean,
            twist,
            volume: whole.volume,
            area: bar.cut.area,
        });
        pieces.push(piece);
    }
    Ok((rows, plates(data, made)))
}

fn plates(data: &Frame, made: &Made) -> Vec<PlateRow> {
    let mut rows: Vec<PlateRow> = Vec::new();
    for plate in &data.plates {
        let key = plate.key();
        let (Some(at), Some(found)) = (
            made.layout.find(&plate.bar),
            made.found.iter().find(|f| f.behind == key),
        ) else {
            continue;
        };
        let bar = &made.layout.bars[at];
        // A gusset is laid with its first leg along the bar.
        let (what, dirs) = match plate.kind {
            PlateKind::Cap => ("frame_plate_cap", [bar.u, bar.v]),
            PlateKind::Inside { .. } => ("frame_plate_inside", [bar.u, bar.v]),
            PlateKind::Foot { .. } => ("frame_plate_foot", [bar.u, bar.v]),
            PlateKind::Gusset { .. } => {
                let along = bar.along();
                let cap = found.body.solid.faces.iter().filter_map(|f| f.plane());
                let mut flat = cap.map(|p| p.normal());
                let normal = flat.find(|n| {
                    let size = extents::along(&found.body.solid, &[*n]);
                    let high = size.map_or(0.0, |s| s.0[0][1] - s.0[0][0]);
                    n.dot(along).abs() < 1e-6 && (high - plate.thickness).abs() < 1e-6
                });
                let normal = normal.unwrap_or(bar.v);
                ("frame_plate_gusset", [along, normal.cross(along)])
            }
        };
        let Some((spans, _)) = extents::along(&found.body.solid, &dirs) else {
            continue;
        };
        let volume = solid_properties(&found.body.solid).map_or(0.0, |p| p.volume);
        let size = [
            spans[0][1] - spans[0][0],
            spans[1][1] - spans[1][0],
            plate.thickness,
        ];
        let alike = |r: &&mut PlateRow| {
            let near = r.size.iter().zip(size).all(|(a, b)| (a - b).abs() < LENGTH);
            r.what == what && near && (r.volume - volume).abs() < 1e-6 * volume
        };
        match rows.iter_mut().find(alike) {
            Some(row) => row.plates.push(key),
            None => rows.push(PlateRow {
                plates: vec![key],
                what,
                size,
                volume,
            }),
        }
    }
    rows
}
