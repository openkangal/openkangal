// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size field of a solid: the sizes asked for, the bending of its faces
//! and edges, and its walls and gaps, as sources of one [`SizeField`].
//!
//! Design: `docs/design/mesh-sizing.md`.

use crate::bends::Bends;
use crate::controls::Controls;
use crate::joined;
use crate::proximity::{proximity_sources, ProximityReport, ProximitySpec};
use crate::size::{curvature_size, SizeField};
use crate::stop::stoppable;
use crate::{MeshError, MeshOptions};
use kangal_geom::brep::Solid;
use kangal_geom::curve::Curve;
use kangal_geom::geom::Mesh;
use kangal_geom::surface::Surface;

/// The sizes of a mesh, before there is one.
pub(crate) struct Sizing {
    pub field: SizeField,
    pub proximity: Option<ProximityReport>,
    /// Largest distance of a chord from its curve or surface.
    pub sag: f64,
    pub hmin: f64,
    /// Curvatures of faces worked out ([`Bends`]).
    pub bends: usize,
    /// The curvature at each triangle the solid is shown with, zero on flat
    /// faces.
    pub bent: Vec<f64>,
}

/// A curvature below this is none.
const FLAT: f64 = 1e-12;

/// Curvature asks for nothing smaller; the other controls go below it.
fn curved_min(opts: &MeshOptions) -> f64 {
    let size = opts.size;
    let local = opts.local_sizes.iter().map(|c| c.1).fold(size, f64::min);
    let least = opts.min_size.unwrap_or(size / 50.0).min(local / 4.0);
    least.max(opts.leave_out.unwrap_or(0.0).min(size))
}

impl Sizing {
    /// The sizes `opts` asks for on `solid`, `tess` being its triangles.
    /// `exact`: walls and gaps are measured on the exact faces, for elements
    /// across them.
    pub fn new(
        solid: &Solid,
        tess: &Mesh,
        opts: &MeshOptions,
        exact: bool,
    ) -> Result<Sizing, MeshError> {
        let controls = Controls::new(solid, opts)?;
        let size = opts.size;
        let curved_min = curved_min(opts);
        let hmin = curved_min.min(controls.smallest() / 4.0);
        let far = opts.max_size.unwrap_or(size);
        let mut out = Sizing {
            field: SizeField::new(far, hmin, opts.growth),
            proximity: None,
            sag: opts.sag.unwrap_or(size / 20.0),
            hmin,
            bends: 0,
            bent: Vec::new(),
        };
        // The skin keeps the global size when the inside may be coarser.
        if far > size {
            for t in &tess.tris {
                out.field.add(t.p, size);
            }
        }
        // Local sizes on faces.
        for &(f, h) in &opts.local_sizes {
            for t in tess.tris.iter().filter(|t| t.face as usize == f) {
                out.field.face_control(t.p, h);
            }
        }
        out.bent_faces(solid, tess, opts, curved_min)?;
        out.bent_edges(solid, tess, opts, curved_min)?;
        controls.apply(&mut out.field, opts.max_size);
        if let Some(elements) = opts.elements_across.filter(|_| exact) {
            let spec = ProximitySpec {
                elements,
                size,
                min_size: hmin,
                growth: opts.growth,
            };
            let (sources, report) = stoppable(opts, || proximity_sources(solid, tess, &spec))?;
            for s in sources {
                out.field.add(s.tri, s.size);
            }
            out.proximity = Some(report);
        }
        out.field.finish();
        Ok(out)
    }

    /// Makes the sizes hold a smaller `sag` as well.
    pub fn hold(
        &mut self,
        solid: &Solid,
        tess: &Mesh,
        opts: &MeshOptions,
        sag: f64,
    ) -> Result<(), MeshError> {
        self.sag = sag;
        let least = curved_min(opts);
        self.bent_faces(solid, tess, opts, least)?;
        self.bent_edges(solid, tess, opts, least)?;
        self.field.finish();
        Ok(())
    }

    fn bent_faces(
        &mut self,
        solid: &Solid,
        tess: &Mesh,
        opts: &MeshOptions,
        least: f64,
    ) -> Result<(), MeshError> {
        if self.bent.len() != tess.tris.len() {
            self.look_at_bends(solid, tess, opts)?;
        }
        let going = joined::going(solid, tess, opts);
        for (i, (t, &k)) in tess.tris.iter().zip(&self.bent).enumerate() {
            if i % 1024 == 0 {
                opts.check_stop()?;
            }
            if going.get(t.face as usize) == Some(&true) {
                continue;
            }
            if k > FLAT {
                let h = curvature_size(1.0 / k, self.sag, opts.turn());
                self.field.add(t.p, h.max(least));
            }
        }
        Ok(())
    }

    /// Works out the curvature at every triangle, once for all that ask. The
    /// triangles come face by face.
    fn look_at_bends(
        &mut self,
        solid: &Solid,
        tess: &Mesh,
        opts: &MeshOptions,
    ) -> Result<(), MeshError> {
        self.bent.clear();
        for own in tess.tris.chunk_by(|a, b| a.face == b.face) {
            let surface = &solid.faces[own[0].face as usize].surface;
            if matches!(surface, Surface::Plane(_)) {
                self.bent.resize(self.bent.len() + own.len(), 0.0);
                continue;
            }
            let mut bends = Bends::new(surface);
            for (i, t) in own.iter().enumerate() {
                if i % 1024 == 0 {
                    opts.check_stop()?;
                }
                let middle = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
                self.bent.push(bends.at(middle));
            }
            self.bends += bends.worked_out;
        }
        Ok(())
    }

    fn bent_edges(
        &mut self,
        solid: &Solid,
        tess: &Mesh,
        opts: &MeshOptions,
        least: f64,
    ) -> Result<(), MeshError> {
        let going = joined::going(solid, tess, opts);
        // Short enough pieces for the size to be right on the curve.
        let n = 32u32.max(opts.per_circle.unwrap_or(0).saturating_mul(2).min(4096));
        for (i, e) in solid.edges.iter().enumerate() {
            opts.check_stop()?;
            let line = matches!(e.curve, Curve::Line(_));
            if line || joined::ends_one(solid, &going, i, opts.size) {
                continue;
            }
            let mut prev = e.eval(e.t0);
            for i in 1..=n {
                let t = e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(n);
                let p = e.eval(t);
                let (d1, d2) = (e.curve.d1(t), e.curve.d2(t));
                let l = d1.length();
                if l > 1e-300 && p.is_finite() && prev.is_finite() {
                    let k = d1.cross(d2).length() / (l * l * l);
                    if k > FLAT {
                        let h = curvature_size(1.0 / k, self.sag, opts.turn());
                        self.field.add([prev, p, p], h.max(least));
                    }
                }
                prev = p;
            }
        }
        Ok(())
    }
}
