// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fine study of a detail that a coarse one drives
//! (docs/design/details.md): the detail is a body cut out of the whole, whose
//! cut faces move as the coarse study says there. Afterwards the forces and
//! the stresses on the cut are held against those of the coarse study, and
//! the shape of the detail against that of its body: a cut whose forces
//! balance says nothing about an opening the coarse study does not have.

use crate::compute::{condition_error, solve_error};
use crate::supports::{nodes, normals, sides};
use crate::{AnalysisError, Meshed, Reaction, StaticResult};
use glam::DVec3;
use kangal_fe::conditions::face_points;
use kangal_field::{ElementSearch, Place};
use kangal_geom::brep::{Face, FaceId, Solid};
use std::collections::{BTreeMap, BTreeSet};

/// How far outside the coarse mesh a node of the cut may lie, in sizes of its
/// elements: as much as a round face stands off its flat sides.
const REACH: f64 = 0.25;

/// How near a point of the detail lies to a surface of the whole that it is
/// on, as a part of the size of the detail.
const ON_IT: f64 = 1e-4;

/// The coarse study: its solution at the nodes of its mesh.
pub struct Coarse<'a> {
    pub solid: &'a Solid,
    pub meshed: &'a Meshed,
    /// mm.
    pub displacement: &'a [DVec3],
    /// MPa, as [`StaticResult::stress`].
    pub stress: &'a [[f64; 6]],
}

/// The detail: its body, the mesh of it, and its faces on the cut.
#[derive(Clone, Copy)]
pub struct Detail<'a> {
    pub solid: &'a Solid,
    pub meshed: &'a Meshed,
    pub cut: &'a [FaceId],
}

/// What the cut says of a detail that was computed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutCheck {
    /// How far the force and the moment on the cut are from those of the
    /// coarse study, as parts of all that is carried there whatever its
    /// direction; `None`: nothing is.
    pub force: Option<f64>,
    pub moment: Option<f64>,
    /// The largest difference of the stress on the cut, as a part of the
    /// largest von Mises stress of the coarse study there.
    pub stress: Option<f64>,
}

/// Faces of the detail that lie on no face of the body of the coarse study.
#[derive(Clone, Debug, PartialEq)]
pub struct Lacking {
    pub faces: Vec<FaceId>,
    /// Half of what they measure across, mm: of a hole its radius.
    pub size: f64,
    /// How far their middle is from the cut, mm.
    pub away: f64,
}

/// Where the points of the detail lie among the elements of the coarse one.
struct Reader<'a> {
    search: ElementSearch<'a>,
    reach: f64,
}

impl Reader<'_> {
    fn place(&self, p: DVec3) -> Option<Place> {
        let found = self.search.locate(p.to_array())?;
        (found.distance <= self.reach).then_some(found)
    }

    fn stress(&self, all: &[[f64; 6]], p: DVec3) -> Option<[f64; 6]> {
        let place = self.place(p)?;
        let mut out = [0.0; 6];
        for (n, w) in self.search.weights(&place) {
            let own = all.get(n as usize)?;
            out.iter_mut().zip(own).for_each(|(o, s)| *o += w * s);
        }
        Some(out)
    }

    fn moved(&self, all: &[DVec3], p: DVec3) -> Option<DVec3> {
        let place = self.place(p)?;
        let mut out = DVec3::ZERO;
        for (n, w) in self.search.weights(&place) {
            out += w * *all.get(n as usize)?;
        }
        Some(out)
    }
}

/// The force per area on a face that looks along `n`.
fn traction(s: &[f64; 6], n: DVec3) -> DVec3 {
    let [xx, yy, zz, yz, xz, xy] = *s;
    DVec3::new(
        xx * n.x + xy * n.y + xz * n.z,
        xy * n.x + yy * n.y + yz * n.z,
        xz * n.x + yz * n.y + zz * n.z,
    )
}

fn size_of(meshed: &Meshed) -> f64 {
    (meshed.volume() / meshed.elements().max(1) as f64).cbrt()
}

fn part(of: f64, all: f64) -> Option<f64> {
    (all > 0.0).then(|| of / all)
}

impl Detail<'_> {
    /// The nodes on the cut, each once.
    fn on_cut(&self) -> Result<BTreeSet<u32>, AnalysisError> {
        let mut out = BTreeSet::new();
        for &face in self.cut {
            out.extend(nodes(self.meshed.mesh(), face).map_err(solve_error)?);
        }
        Ok(out)
    }

    /// The faces that are not on the cut, each with its nodes.
    fn own_faces(&self) -> Vec<(FaceId, &[u32])> {
        let own = (0..self.solid.faces.len()).filter(|f| !self.cut.contains(f));
        own.filter_map(|f| Some((f, nodes(self.meshed.mesh(), f).ok()?)))
            .collect()
    }

    fn at(&self, node: u32) -> DVec3 {
        DVec3::from(self.meshed.mesh().nodes[node as usize])
    }
}

impl Coarse<'_> {
    fn reader(&self) -> Result<Reader<'_>, AnalysisError> {
        let nodes = self.meshed.nodes();
        if self.displacement.len() != nodes || self.stress.len() != nodes {
            return Err(AnalysisError::BadInput("the results of the coarse study"));
        }
        let search = ElementSearch::new(self.meshed.mesh())
            .map_err(|e| AnalysisError::Condition(format!("the mesh of the coarse study: {e}")))?;
        Ok(Reader {
            search,
            reach: REACH * size_of(self.meshed),
        })
    }

    /// How the nodes of the cut move, by rising number.
    pub fn moves(&self, detail: Detail) -> Result<Vec<(u32, DVec3)>, AnalysisError> {
        let reader = self.reader()?;
        let on_cut = detail.on_cut()?;
        let mut outside = Vec::new();
        let mut out = Vec::with_capacity(on_cut.len());
        for &n in &on_cut {
            match reader.moved(self.displacement, detail.at(n)) {
                Some(by) => out.push((n, by)),
                None => outside.push(detail.at(n)),
            }
        }
        let Some(first) = outside.first() else {
            return Ok(out);
        };
        Err(AnalysisError::Condition(format!(
            "{} of {} nodes on the cut lie outside the body of the coarse study, the first at \
             ({:.3}, {:.3}, {:.3}) mm: on the cut both bodies must have the same shape",
            outside.len(),
            on_cut.len(),
            first.x,
            first.y,
            first.z
        )))
    }

    /// Holds what the detail gave against the coarse study; `held` are the
    /// reactions on the cut.
    pub fn check(
        &self,
        detail: Detail,
        result: &StaticResult,
        held: &[Reaction],
    ) -> Result<CutCheck, AnalysisError> {
        const OUTSIDE: AnalysisError = AnalysisError::BadInput("the stress on the cut");
        let reader = self.reader()?;
        let mesh = detail.meshed.mesh();
        let mut points = Vec::new();
        for &face in detail.cut {
            let own = sides(mesh, face).map_err(solve_error)?;
            points.extend(face_points(mesh, own).map_err(condition_error)?);
        }
        let area: f64 = points.iter().map(|p| p.1).sum();
        if area <= 0.0 {
            return Err(AnalysisError::BadInput("a cut without an area"));
        }
        let place = |p: &(kangal_fe::conditions::SurfacePoint, f64)| DVec3::from(p.0.position);
        let middle = points.iter().map(|p| place(p) * p.1).sum::<DVec3>() / area;
        let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
        let (mut forces, mut moments) = (0.0, 0.0);
        for p in &points {
            let stress = reader.stress(self.stress, place(p)).ok_or(OUTSIDE)?;
            let own = traction(&stress, DVec3::from(p.0.normal)) * p.1;
            let about = (place(p) - middle).cross(own);
            force += own;
            moment += about;
            forces += own.length();
            moments += about.length();
        }
        for r in held {
            force -= r.force;
            moment -= r.moment + (r.at - middle).cross(r.force);
        }
        Ok(CutCheck {
            force: part(force.length(), forces),
            moment: part(moment.length(), moments),
            stress: self.stress_apart(&reader, detail, &result.stress)?,
        })
    }

    /// The largest difference of the force per area on the cut, away from its
    /// rim, where a stress is not to be trusted.
    fn stress_apart(
        &self,
        reader: &Reader,
        detail: Detail,
        stress: &[[f64; 6]],
    ) -> Result<Option<f64>, AnalysisError> {
        let own = detail.own_faces();
        let rim: BTreeSet<u32> = own.iter().flat_map(|f| f.1).copied().collect();
        let on_cut = detail.on_cut()?;
        let rim: Vec<DVec3> = (on_cut.intersection(&rim)).map(|n| detail.at(*n)).collect();
        let size = size_of(self.meshed);
        // How far each node is from the rim: beyond an element of the coarse
        // mesh, or as far as a thin body has it.
        let mut from_rim = BTreeMap::new();
        for &n in &on_cut {
            let p = detail.at(n);
            let near = rim.iter().map(|r| r.distance(p)).fold(f64::MAX, f64::min);
            from_rim.insert(n, near);
        }
        let farthest = from_rim.values().copied().fold(0.0, kangal_field::larger);
        // Half of it: the farthest of a thin body lie between two nodes of the rim, and
        // with nine tenths of their way only a few places were looked at. At a ring cut
        // at three radii the stress was 42 % off and 7 % was told.
        let enough = size.min(0.5 * farthest);
        let (mut apart, mut largest): (f64, f64) = (0.0, 0.0);
        for &face in detail.cut {
            let own = normals(detail.solid, face, detail.meshed.mesh()).map_err(solve_error)?;
            for (n, normal) in own {
                let Some(coarse) = reader.stress(self.stress, detail.at(n)) else {
                    continue;
                };
                largest = kangal_field::larger(largest, kangal_fe::von_mises(&coarse));
                if from_rim[&n] >= enough {
                    let fine = &stress[n as usize];
                    let by = traction(fine, normal) - traction(&coarse, normal);
                    apart = apart.max(by.length());
                }
            }
        }
        Ok(part(apart, largest))
    }

    /// Does the detail reach one of these faces of the coarse body beside the
    /// cut?
    pub fn touches(&self, detail: Detail, on: &[FaceId]) -> Result<bool, AnalysisError> {
        let [lo, hi] = box_of(detail.meshed.places().into_iter());
        let near = ON_IT * lo.distance(hi);
        let size = size_of(self.meshed);
        let own: Vec<DVec3> = (detail.own_faces().iter())
            .flat_map(|f| f.1.iter().map(|n| detail.at(*n)))
            .collect();
        for &face in on {
            let Some(f) = self.solid.faces.get(face) else {
                continue;
            };
            let mesh = self.meshed.mesh();
            let theirs = nodes(mesh, face).map_err(solve_error)?;
            // The surface goes on beyond the face: its nodes say where it is.
            let is_there = |p: &DVec3| {
                let place = |n: &u32| DVec3::from(mesh.nodes[*n as usize]);
                is_on(f, *p, near) && theirs.iter().any(|n| place(n).distance(*p) <= size)
            };
            if own.iter().any(is_there) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What the detail has and the body of the coarse study has not: `None`
    /// when all faces beside the cut lie on its faces.
    pub fn lacking(&self, detail: Detail) -> Result<Option<Lacking>, AnalysisError> {
        let [lo, hi] = box_of(detail.meshed.places().into_iter());
        let near = ON_IT * lo.distance(hi);
        let mut faces = Vec::new();
        let mut new = BTreeSet::new();
        for (face, own) in detail.own_faces() {
            let lacks = |n: &&u32| {
                !self
                    .solid
                    .faces
                    .iter()
                    .any(|f| is_on(f, detail.at(**n), near))
            };
            // Middle nodes of a bent element may stand a little off its face.
            if 2 * own.iter().filter(lacks).count() > own.len() {
                faces.push(face);
                new.extend(own);
            }
        }
        if faces.is_empty() {
            return Ok(None);
        }
        let [lo, hi] = box_of(new.iter().map(|n| detail.at(*n)));
        // Of a hole through a wall two sides of the box are its diameter: the
        // middle one of the three, however thick the wall is.
        let mut across = (hi - lo).to_array();
        across.sort_unstable_by(f64::total_cmp);
        let middle = 0.5 * (lo + hi);
        let cut = detail.on_cut()?;
        let away = cut.iter().map(|n| detail.at(*n).distance(middle));
        Ok(Some(Lacking {
            faces,
            size: 0.5 * across[1],
            away: away.fold(f64::MAX, f64::min),
        }))
    }
}

/// Does `p` lie on the surface of `f`?
fn is_on(f: &Face, p: DVec3, near: f64) -> bool {
    f.surface.eval(f.surface.project(p)).distance(p) <= near
}

fn box_of(points: impl Iterator<Item = DVec3>) -> [DVec3; 2] {
    let none = [DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)];
    points.fold(none, |[lo, hi], p| [lo.min(p), hi.max(p)])
}
