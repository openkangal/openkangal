// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin holds about the volume of the part. The sag allowed is a part
//! of the element size; on a wall thinner than that the chords cut the wall
//! away or fill the room beside it, and the mesh is valid but of another
//! part. The sag is made smaller until the volume is right.
//!
//! The sizes have to know of it. With only the skin split to the smaller sag, a
//! round bar has 26 narrow strips around it where the inside is filled for 13:
//! a third of the elements are doubtful. So the skin is begun again from sizes
//! that hold the smaller sag, as if it had been asked for.
//!
//! Design: `docs/design/mesher-robustness.md`, "Thin curved walls" and "The
//! skin and the sizes".

use crate::mesher::Mesher;
use crate::sizing::Sizing;
use crate::stop::triangles_of;
use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{Face, Solid};
use kangal_geom::geom::{Mesh, Tri};
use kangal_geom::surface::Surface;

/// The volume may be off by this part.
const OFF: f64 = 0.02;
/// And by this part with every face counted by itself. On a thin wall what the
/// chords outside cut away and what those inside add make up for each other,
/// until the middle nodes of one side are put on the exact face.
const OFF_EACH: f64 = 0.04;
/// Times the sag is made smaller, each time at least to a half.
const TIMES: usize = 6;
/// The sag stays above this part of the first.
const LEAST: f64 = 1.0 / 64.0;
/// Places of a face looked at for an estimate.
const ON_FACE: usize = 32;

impl Mesher<'_> {
    /// The skin at the sizes of the field, without what is smaller than the
    /// part `small` of an element.
    pub(crate) fn make_skin(&mut self, small: f64) -> Result<(), MeshError> {
        self.build_skin().map_err(|e| match e {
            MeshError::Surface(reason) => self.fail_skin(reason),
            e => e,
        })?;
        self.leave_out_small(small)?;
        self.check_twins();
        self.refine_skin()?;
        self.part_crossings()
    }

    /// Makes the skin again with a smaller sag until it holds the volume.
    pub(crate) fn hold_volume(&mut self, small: f64) -> Result<(), MeshError> {
        // Of flat faces every skin has the volume.
        let flat = |f: &Face| matches!(f.surface, Surface::Plane(_));
        if !self.has_joined() && self.solid.faces.iter().all(flat) {
            return Ok(());
        }
        // The triangles it is shown with are 0.2 % off themselves.
        let tess = triangles_of(self.solid, self.opts)?;
        let exact = self.volumes(tess.tris.iter().map(|t| (t.face, t.p)));
        let mut before = f64::INFINITY;
        let mut least = None;
        for _ in 0..TIMES {
            let alive = self.subs.iter().filter(|s| s.alive);
            let skin = self.volumes(alive.map(|s| (s.face, s.v.map(|v| self.pt(v)))));
            let (skin, by_joining) = self.without_joined(skin, &exact);
            self.joined_off = by_joining;
            let off = far_off(&skin, &exact);
            if off <= OFF {
                return Ok(());
            }
            if self.has_gaps && self.sag_accounts_for() <= OFF {
                return Ok(());
            }
            // Pieces of an edge with a given number of divisions stay as
            // they are: beside them a smaller sag may be of no use.
            if !self.opts.divisions.is_empty() && off > 0.75 * before {
                return Ok(());
            }
            before = off;
            // The sag there is; the one allowed may be far larger. What the
            // chords cut away goes with it, so the one that is right is
            // known: a tenth is for the chords being unequal.
            let now = self.largest_sag().min(self.sag);
            let least = *least.get_or_insert(LEAST * now);
            let sag = (now * (0.9 * OFF / off).min(0.5)).max(least);
            if !(sag > 0.0 && sag < self.sag) {
                return Ok(());
            }
            self.begin_again(sag)?;
            self.make_skin(small)?;
        }
        Ok(())
    }

    /// Did faces go because they are joined for the mesh?
    fn has_joined(&self) -> bool {
        self.opts.joined.is_set() && !self.gone.is_empty()
    }

    /// `skin` without what the faces joined for the mesh changed, on them and on the
    /// faces beside them, and how much of the whole that is: a smaller sag brings
    /// none of it back.
    fn without_joined(&self, mut skin: Vec<f64>, exact: &[f64]) -> (Vec<f64>, f64) {
        if !self.has_joined() {
            return (skin, 0.0);
        }
        let mut touched = vec![false; skin.len()];
        for &f in &self.gone {
            touched[f] = true;
            for c in self.solid.faces[f].loops.iter().flatten() {
                let beside = self.solid.edge_faces(c.edge);
                beside.into_iter().for_each(|g| touched[g] = true);
            }
        }
        let mut changed = 0.0;
        for f in (0..skin.len()).filter(|f| touched[*f]) {
            changed += skin[f] - exact[f];
            skin[f] = exact[f];
        }
        (skin, changed / exact.iter().sum::<f64>().abs())
    }

    /// The most the chords can have cut away or filled, as a part of the whole. An
    /// import whose edges lie beside its faces is shown with a volume of its own;
    /// what is off by more than this is due to that, and a smaller sag brings
    /// none of it back.
    fn sag_accounts_for(&self) -> f64 {
        let bent = |f: u32| !matches!(self.solid.faces[f as usize].surface, Surface::Plane(_));
        let alive = self.subs.iter().filter(|s| s.alive);
        let (mut area, mut whole) = (0.0, 0.0);
        for s in alive {
            let [a, b, c] = s.v.map(|v| self.pt(v));
            whole += a.dot(b.cross(c)) / 6.0;
            if bent(s.face) {
                area += 0.5 * (b - a).cross(c - a).length();
            }
        }
        // The middle of a triangle is farther away than that of its sides, by a third.
        area * self.largest_sag() * 4.0 / 3.0 / whole.abs()
    }

    /// The largest distance of a chord of the skin from its curve or surface,
    /// where the sag counts.
    fn largest_sag(&self) -> f64 {
        let counts = |&&(a, b): &&(u32, u32)| {
            let segment = self.seg_key.get(&(a, b));
            segment.is_none_or(|&s| !self.segs[s as usize].fixed)
                && !self.size.lifted((self.pt(a) + self.pt(b)) * 0.5)
        };
        let edges = self.edges.keys().filter(counts);
        edges.fold(0.0, |most, &(a, b)| self.off_chord(a, b).max(most))
    }

    /// Everything as before the skin, with sizes that hold `sag` as well.
    fn begin_again(&mut self, sag: f64) -> Result<(), MeshError> {
        self.opts.check_stop()?;
        let tess = triangles_of(self.solid, self.opts)?;
        let mut sizing = Sizing {
            field: self.size.clone(),
            proximity: self.proximity.take(),
            sag: self.sag,
            hmin: self.hmin,
            bends: 0,
            bent: Vec::new(),
        };
        sizing.hold(self.solid, &tess, self.opts, sag)?;
        let feet = std::mem::take(&mut self.feet);
        *self = Mesher::with_sizes(self.solid, self.opts, &tess, sizing);
        self.feet = feet;
        Ok(())
    }

    /// The volume below each face, seen from the middle of the part.
    fn volumes(&self, triangles: impl Iterator<Item = (u32, [DVec3; 3])>) -> Vec<f64> {
        let corners = &self.solid.vertices;
        let middle = corners.iter().copied().sum::<DVec3>() / corners.len().max(1) as f64;
        let mut out = vec![0.0; self.solid.faces.len()];
        for (face, p) in triangles {
            let [a, b, c] = p.map(|p| p - middle);
            out[face as usize] += a.dot(b.cross(c)) / 6.0;
        }
        out
    }
}

/// Makes `sizing` hold the smaller sag [`Mesher::hold_volume`] will come to,
/// for an estimate: nothing is meshed, the volume between a face and its
/// chords follows from how it bends. `tess` comes face by face.
pub(crate) fn foresee(
    sizing: &mut Sizing,
    solid: &Solid,
    tess: &Mesh,
    opts: &MeshOptions,
) -> Result<(), MeshError> {
    let whole = tess.volume().abs();
    if whole <= 0.0 || !opts.divisions.is_empty() {
        return Ok(());
    }
    let bent = bent_pieces(sizing, solid, tess, opts)?;
    let mut least = None;
    for _ in 0..TIMES {
        let mut each = vec![0.0; solid.faces.len()];
        let mut now = 0.0f64;
        for b in &bent {
            // The height of a chord as long as an element, and the mean
            // height of the arc over it.
            let h = sizing.field.at(b.at);
            let high = (b.curvature * h * h / 8.0).min(sizing.sag);
            now = now.max(high);
            each[b.face] += b.signed_area * high * 2.0 / 3.0;
        }
        let sum: f64 = each.iter().sum();
        let all: f64 = each.iter().map(|e| e.abs()).sum();
        let off = sum.abs().max(all * OFF / OFF_EACH) / whole;
        let least = *least.get_or_insert(LEAST * now);
        if off <= OFF {
            break;
        }
        let sag = (now * (0.9 * OFF / off).min(0.5)).max(least);
        if !(sag > 0.0 && sag < sizing.sag) {
            break;
        }
        sizing.hold(solid, tess, opts, sag)?;
    }
    Ok(())
}

/// A piece of a bent face.
struct Bent {
    at: DVec3,
    face: usize,
    curvature: f64,
    /// Below zero where the face is hollow: its chords add material.
    signed_area: f64,
}

/// The bent faces in at most some thousand pieces: neighbouring triangles
/// share one.
fn bent_pieces(
    sizing: &Sizing,
    solid: &Solid,
    tess: &Mesh,
    opts: &MeshOptions,
) -> Result<Vec<Bent>, MeshError> {
    let area = |t: &Tri| 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
    let mut out: Vec<Bent> = Vec::new();
    let mut before = 0;
    for own in tess.tris.chunk_by(|a, b| a.face == b.face) {
        opts.check_stop()?;
        let first = before;
        before += own.len();
        let face = own[0].face as usize;
        let surface = &solid.faces[face].surface;
        if matches!(surface, Surface::Plane(_)) {
            continue;
        }
        let middle = |t: &Tri| (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        // The largest triangle tells best on which side of it the face is.
        let largest = own.iter().max_by(|a, b| area(a).total_cmp(&area(b)));
        let Some(t) = largest else { continue };
        let c = middle(t);
        let beside = (surface.eval(surface.project(c)) - c).dot(t.normal);
        let together = own.len().div_ceil(ON_FACE);
        for (n, some) in own.chunks(together).enumerate() {
            let half = some.len() / 2;
            let at = middle(&some[half]);
            out.push(Bent {
                at,
                face,
                curvature: sizing.bent[first + n * together + half],
                signed_area: some.iter().map(area).sum::<f64>().copysign(beside),
            });
        }
    }
    Ok(out)
}

/// How far the volume of the skin is off, as a part of the whole: 0.02 where
/// one of the two limits is just met.
fn far_off(skin: &[f64], exact: &[f64]) -> f64 {
    let whole = exact.iter().sum::<f64>().abs();
    let off = skin.iter().zip(exact).map(|(s, e)| s - e);
    let (sum, each) = off.fold((0.0, 0.0), |(sum, each), d| (sum + d, each + d.abs()));
    (sum.abs()).max(each * OFF / OFF_EACH) / whole
}
