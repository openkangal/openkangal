// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slice of bodies as one flat mesh with the faces of the solids as named
//! lines.

use super::cut::{below, faces, heights, CutFace, NoCut, OFF};
use super::{refuse, SliceSpec, SliceWay};
use crate::machine::Across;
use crate::structure::BodyFace;
use crate::{AnalysisError, MeshSpec};
use glam::DVec3;
use kangal_field::flat::Extent;
use kangal_field::larger;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::measure::solid_properties;
use kangal_volmesh::flat::{line_name, mesh, Domain, FlatMesh, FlatMeshError, Line, Outline, P};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Elements round a full circle at least; a slice can afford them.
const ROUND: f64 = 24.0;
/// A side that lies on no face of its solid.
const NO_FACE: u32 = u32::MAX;
/// So far may the volume of a slice be off that of its body before it is said.
const ALIKE: f64 = 0.01;
/// The middle of bodies further off the axis than this part of their size
/// says on which side they lie.
const ASIDE: f64 = 1e-3;

/// Bodies cut and meshed.
#[derive(Clone, Debug)]
pub struct Section {
    /// Its bodies have the numbers of the solids, its lines the names
    /// [`line`] gives.
    pub mesh: FlatMesh,
    pub extent: Extent,
    /// `x` and `y` of the slice, and `z` across it.
    pub(crate) frame: Frame,
    /// From where to where each body reaches across the plane.
    pub(crate) spans: Vec<[f64; 2]>,
    /// What the slice does not show of the bodies.
    pub notes: Vec<String>,
}

/// The line of a slice in which the plane cuts a face.
pub(crate) fn line(f: BodyFace) -> String {
    line_name([f.body as u32, f.face as u32])
}

impl Section {
    pub(crate) fn is_round(&self) -> bool {
        self.extent.is_round()
    }

    /// The lines of `on`, each once; those of `on` the plane does not meet are
    /// the second.
    pub(crate) fn lines(&self, on: &[BodyFace]) -> (Vec<String>, Vec<BodyFace>) {
        let mut all = on.to_vec();
        all.sort_unstable_by_key(|f| (f.body, f.face));
        all.dedup();
        let met = |f: &BodyFace| self.mesh.sides.contains_key(&line(*f));
        let (met, missed): (Vec<_>, Vec<_>) = all.into_iter().partition(met);
        (met.into_iter().map(line).collect(), missed)
    }

    /// The parts of `v` along `x`, `y` and across.
    pub(crate) fn parts(&self, v: DVec3) -> [f64; 3] {
        [self.frame.x, self.frame.y, self.frame.z].map(|a| v.dot(a))
    }

    /// The place of a point of the slice.
    pub(crate) fn place(&self, [x, y]: P) -> DVec3 {
        self.frame.origin + self.frame.x * x + self.frame.y * y
    }

    /// The area all the lines `names` stand for together.
    pub(crate) fn area(&self, names: &[String]) -> f64 {
        let sides = names.iter().flat_map(|n| &self.mesh.sides[n]);
        let own = |&(t, k): &(u32, u8)| -> f64 {
            let body = self.mesh.bodies[t as usize] as usize;
            let points = self.mesh.triangle(t as usize).side(usize::from(k));
            let of = |p: &kangal_field::flat::SidePoint| {
                p.normal[0].hypot(p.normal[1]) * self.extent.depth(body, p.place[0])
            };
            points.iter().map(of).sum()
        };
        sides.map(own).sum()
    }
}

struct Piece {
    body: usize,
    face: CutFace,
}

/// Cuts and meshes `bodies`, each a name and a solid.
pub fn section(bodies: &[(&str, &Solid)], spec: &SliceSpec) -> Result<Section, AnalysisError> {
    if bodies.is_empty() || spec.sizes.len() != bodies.len() {
        return Err(AnalysisError::BadInput("the bodies of the slice"));
    }
    let is_round = spec.way == SliceWay::Round;
    let (frame, spans) = match is_round {
        true => (half_plane(bodies, spec)?, vec![[0.0; 2]; bodies.len()]),
        false => flat_plane(bodies, spec)?,
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for (body, (name, solid)) in bodies.iter().enumerate() {
        let found = match is_round {
            true => half_of(solid, &frame),
            false => below(solid, &frame).map(|b| b.map_or(Vec::new(), |b| faces(&b, &frame))),
        };
        let found = found.or_else(|why| {
            refuse(
                name,
                match why {
                    NoCut::FaceInPlane => {
                        "one of its faces lies in the plane of the slice: move the plane a little"
                    }
                    NoCut::Failed => "it cannot be cut along this plane",
                },
            )
        })?;
        if found.is_empty() {
            return refuse(name, "the plane of the slice does not meet it");
        }
        pieces.extend(found.into_iter().map(|face| Piece { body, face }));
    }
    let extent = match spec.way {
        SliceWay::Round => Extent::Round,
        SliceWay::FlatStress => Extent::Thick(spans.iter().map(|s| s[1] - s[0]).collect()),
        SliceWay::FlatStrain | SliceWay::FlatEnds => {
            let drawn = spans.iter().map(|s| s[1] - s[0]).reduce(f64::max);
            let depth = spec.depth.or(drawn).unwrap_or_default();
            if !(depth > 0.0 && depth.is_finite()) {
                return Err(AnalysisError::BadInput("the depth of the slice"));
            }
            Extent::Thick(vec![depth; bodies.len()])
        }
    };
    let notes = notes(bodies, &pieces, &spans, spec);
    let mesh = meshed(bodies, &pieces, &spec.sizes, is_round)?;
    Ok(Section {
        mesh,
        extent,
        frame,
        spans,
        notes,
    })
}

/// The plane across the middle of what all bodies have in common, and from
/// where to where each reaches from it.
fn flat_plane(
    bodies: &[(&str, &Solid)],
    spec: &SliceSpec,
) -> Result<(Frame, Vec<[f64; 2]>), AnalysisError> {
    let across = Across::new(DVec3::ZERO, spec.toward)
        .map_err(|_| AnalysisError::BadInput("the direction across the slice"))?;
    let own = bodies
        .iter()
        .map(|(name, solid)| match across.heights(solid) {
            Some(own) => Ok(own),
            None => refuse(name, "it has no size across the slice"),
        });
    let own = own.collect::<Result<Vec<_>, _>>()?;
    let low = own.iter().map(|h| h[0]).fold(f64::NEG_INFINITY, f64::max);
    let high = own.iter().map(|h| h[1]).fold(f64::INFINITY, f64::min);
    let at = 0.5 * (low + high) + spec.off_middle;
    if !(at > low && at < high) {
        return refuse(
            "the slice",
            "no plane there cuts all bodies: choose its direction or its place anew, or leave \
             bodies out",
        );
    }
    let frame = Frame {
        origin: across.out([0.0; 2], at),
        ..across.frame
    };
    Ok((frame, own.iter().map(|h| h.map(|v| v - at)).collect()))
}

/// The plane through the axis: `x` away from it, `y` along it.
fn half_plane(bodies: &[(&str, &Solid)], spec: &SliceSpec) -> Result<Frame, AnalysisError> {
    const BAD: AnalysisError = AnalysisError::BadInput("the axis of the slice");
    let across = Across::new(spec.point, spec.toward).map_err(|_| BAD)?;
    let y = across.frame.z;
    let (mut middle, mut volume, mut size) = (DVec3::ZERO, 0.0, 0.0f64);
    for (_, solid) in bodies {
        if let Some(own) = solid_properties(solid) {
            middle += own.centroid * own.volume;
            volume += own.volume;
        }
        if let Some(e) = kangal_geom::extents::extents(solid) {
            size = size.max(e.lo.distance(e.hi));
        }
    }
    let arm = middle / volume - spec.point;
    let arm = arm - y * arm.dot(y);
    // A part of a round body lies on one side of its axis.
    let x = match arm.length() > ASIDE * size {
        true => arm.normalize(),
        false => across.frame.x,
    };
    Ok(Frame {
        origin: spec.point,
        x,
        y,
        z: x.cross(y),
    })
}

/// What `frame`, a plane through the axis, cuts out of `solid` on the side of
/// its `x`.
fn half_of(solid: &Solid, frame: &Frame) -> Result<Vec<CutFace>, NoCut> {
    let beyond = Frame {
        origin: frame.origin,
        x: frame.y,
        y: -frame.z,
        z: -frame.x,
    };
    let [low, high] = heights(solid, &beyond).ok_or(NoCut::Failed)?;
    if low >= 0.0 {
        return Ok(Vec::new());
    }
    let first = match high > 0.0 {
        true => below(solid, &beyond)?,
        false => None,
    };
    let half = first.as_ref().map_or(solid, |b| &b.solid);
    let [low, high] = heights(half, frame).ok_or(NoCut::Failed)?;
    if low >= 0.0 || high <= 0.0 {
        return Ok(Vec::new());
    }
    let Some(mut rest) = below(half, frame)? else {
        return Ok(Vec::new());
    };
    if let Some(first) = &first {
        for f in &mut rest.from {
            *f = f.and_then(|f| first.from[f]);
        }
    }
    let mut out = faces(&rest, frame);
    // What the first cut left on the axis lies exactly on it.
    let size = kangal_geom::extents::extents(solid).map_or(0.0, |e| e.lo.distance(e.hi));
    for p in out
        .iter_mut()
        .flat_map(|f| f.outline.loops.iter_mut().flatten())
    {
        if p[0].abs() < 1e-7 * size {
            p[0] = 0.0;
        }
    }
    Ok(out)
}

/// Says of each body how its volume differs from what the slice stands for.
fn notes(
    bodies: &[(&str, &Solid)],
    pieces: &[Piece],
    spans: &[[f64; 2]],
    spec: &SliceSpec,
) -> Vec<String> {
    let mut out = Vec::new();
    for (body, (name, solid)) in bodies.iter().enumerate() {
        let Some(own) = solid_properties(solid).map(|p| p.volume) else {
            continue;
        };
        let of = pieces.iter().filter(|p| p.body == body);
        let of = of.map(|p| p.face.outline.area());
        let part = match spec.way {
            SliceWay::Round => own / of.map(|(area, m)| TAU * m[0] * area).sum::<f64>(),
            _ => own / (of.map(|o| o.0).sum::<f64>() * (spans[body][1] - spans[body][0])),
        };
        if (part - 1.0).abs() <= ALIKE {
            continue;
        }
        let part = 100.0 * part;
        out.push(match spec.way {
            SliceWay::Round => format!(
                "{name} has {part:.0} % of the volume its slice has all the way round: holes, keys \
                 and missing parts are not in the slice, and forces and heat count for the whole \
                 round"
            ),
            _ => format!(
                "{name} is not the same over its length: it has {part:.0} % of the volume of its \
                 slice over that length, and only the slice is computed"
            ),
        });
    }
    out
}

fn meshed(
    bodies: &[(&str, &Solid)],
    pieces: &[Piece],
    sizes: &[MeshSpec],
    is_round: bool,
) -> Result<FlatMesh, AnalysisError> {
    let outlines: Vec<&Outline> = pieces.iter().map(|p| &p.face.outline).collect();
    let of = |f: &Option<usize>| f.map_or(NO_FACE, |f| f as u32);
    let marks: Vec<Vec<Vec<u32>>> = (pieces.iter())
        .map(|p| {
            let loops = p.face.beside.iter();
            loops.map(|l| l.iter().map(of).collect()).collect()
        })
        .collect();
    let largest = sizes.iter().map(|s| s.size).fold(0.0, larger);
    let mut wanted: Vec<(Line, f64)> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    for (n, (piece, own)) in (0u32..).zip(pieces.iter().zip(&marks)) {
        let spec = &sizes[piece.body];
        let mut there: Vec<u32> = own.iter().flatten().copied().collect();
        there.sort_unstable();
        there.dedup();
        for mark in there {
            let local = spec.local_sizes.iter();
            let local = local.filter(|(f, _)| *f as u32 == mark).map(|l| l.1);
            let size = local.fold(spec.size, f64::min);
            if size < largest {
                wanted.push(([n, mark], size));
            }
            lines.push([n, mark]);
        }
    }
    let points = || outlines.iter().flat_map(|o| o.loops.iter().flatten());
    let far = points().map(|p| p[0].hypot(p[1])).fold(0.0, larger);
    let around = sizes.iter().filter_map(|s| s.detail.per_circle).max();
    let domain = Domain {
        outlines: &outlines,
        marks: &marks,
        wanted: &wanted,
        per_circle: Some(around.map_or(ROUND, f64::from).max(ROUND)),
        gap: None,
        size: largest,
        off: (OFF * far).max(1e-5),
    };
    let made = mesh(&domain).map_err(|e| match e {
        FlatMeshError::Failed(why) => AnalysisError::Condition(format!("the slice: {why}")),
        FlatMeshError::Overlap([a, b]) => AnalysisError::Condition(format!(
            "{} and {} lie in the same place in the slice: take one out of the other",
            bodies[pieces[a].body].0, bodies[pieces[b].body].0
        )),
    })?;
    // From the pieces to the bodies and their faces.
    let mut out = made.mesh;
    let mut sides: BTreeMap<String, Vec<(u32, u8)>> = BTreeMap::new();
    for [n, mark] in lines {
        let own = out.sides.remove(&line_name([n, mark])).unwrap_or_default();
        if mark != NO_FACE && !own.is_empty() {
            let face = BodyFace {
                body: pieces[n as usize].body,
                face: mark as usize,
            };
            sides.entry(line(face)).or_default().extend(own);
        }
    }
    out.sides = sides;
    for b in &mut out.bodies {
        *b = pieces[*b as usize].body as u32;
    }
    let good = match is_round {
        true => out.check_round(),
        false => out.check(),
    };
    good.map_err(|e| AnalysisError::Condition(format!("the slice: {e}")))?;
    Ok(out)
}
