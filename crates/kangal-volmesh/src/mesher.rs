// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshing pipeline: the shared construction state (`Mesher`), the
//! order of the stages of one try (the tries: `tries`). The sizes come from `sizing`; the stages live in
//! `skin` with `edge_points` and `hold_volume` (surface mesh), `recovery` (tetrahedralisation, boundary recovery,
//! classification), `refine` (Delaunay refinement), `improve` (smoothing
//! and flips; `smooth`, `flips`) and `output` with `curved` (the `kangal-field` mesh, Tet10 nodes
//! and named sets). Design: `docs/design/simulation-core.md`,
//! `docs/design/mesher-robustness.md`.

use crate::delaunay::{Delaunay, SUPER};
use crate::feet::Feet;
use crate::growth::Growth;
use crate::proximity::ProximityReport;
use crate::size::SizeField;
use crate::sizing::Sizing;
use crate::skin::{Seg, Sub};
use crate::stop::triangles_of;
use crate::turned::Twins;
use crate::work::MeshStage;
use crate::HashMap;
use crate::{MeshError, MeshOptions, VolumeMesh};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Mesh;
use std::time::Instant;

/// Where a vertex of the construction lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum On {
    Super,
    Interior,
    Face(u32),
    Edge(u32),
    Vertex(u32),
}

/// A recovery check.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Item {
    Sub(u32),
    Seg(u32),
}

pub(crate) struct Mesher<'a> {
    pub solid: &'a Solid,
    pub opts: &'a MeshOptions,
    pub size: SizeField,
    pub proximity: Option<ProximityReport>,
    pub sag: f64,
    pub hmin: f64,
    pub feet: Feet,
    pub dt: Delaunay,
    pub dt_active: bool,
    pub on: Vec<On>,
    pub subs: Vec<Sub>,
    pub sub_free: Vec<u32>,
    pub sub_key: HashMap<[u32; 3], u32>,
    pub edges: HashMap<(u32, u32), [u32; 2]>,
    pub segs: Vec<Seg>,
    pub seg_key: HashMap<(u32, u32), u32>,
    pub queue: Vec<Item>,
    pub recent: Vec<u32>,
    /// Tets made by the last boundary insertion (for the refinement queue).
    pub fresh: Vec<u32>,
    /// Vertices of the first skin that went with small details, sorted.
    pub left_out: Vec<u32>,
    /// Does an edge of the part lie beside its faces, as an import may have it?
    pub has_gaps: bool,
    /// Were details drawn together? Then corners may lie beside their curves and
    /// faces ([`crate::led_over`]).
    pub drawn: bool,
    pub growth: Growth,
    /// The faces that went with them.
    pub gone: Vec<usize>,
    /// The part of the volume the faces joined for the mesh take away or add.
    pub joined_off: f64,
    /// Element edges in layers below a curved face, with the edge of the
    /// face each follows ([`crate::layers_fill`]).
    pub follows: HashMap<(u32, u32), (u32, u32)>,
    /// Two sides that get the same skin, as long as they have it.
    pub twins: Option<Twins>,
    /// Why a boundary vertex could not be inserted, until someone returns it.
    pub refusal: Option<MeshError>,
    /// What had to be done differently ([`crate::MeshStats::notes`]).
    pub notes: Vec<String>,
}

/// Monotonic time in seconds (zero where the platform has no clock).
pub(crate) fn now() -> Option<Instant> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(Instant::now())
    }
}

pub(crate) fn since(t: Option<Instant>) -> f64 {
    t.map_or(0.0, |t| t.elapsed().as_secs_f64())
}

/// `small`: the part of an element below which details are left out.
pub(crate) fn attempt(
    solid: &Solid,
    opts: &MeshOptions,
    small: f64,
) -> Result<VolumeMesh, MeshError> {
    if opts.elements_across == Some(0) {
        return Err(MeshError::BadInput(
            "at least one element across is needed".into(),
        ));
    }
    let mut m = Mesher::new(solid, opts)?;
    opts.work.stage(MeshStage::Skin);
    m.make_skin(small)?;
    m.hold_volume(small)?;
    opts.check_stop()?;
    opts.work.stage(MeshStage::Inside);
    m.tetrahedralize()?;
    m.recover()?;
    m.classify();
    opts.check_stop()?;
    opts.work.stage(MeshStage::Sizes);
    m.refine()?;
    // Recovery during refinement can leave a tet with the side it took
    // while a boundary triangle was still missing: flood again.
    m.classify();
    m.check_boundary()?;
    opts.check_stop()?;
    opts.work.stage(MeshStage::Shapes);
    if opts.improve {
        m.improve()?;
        m.check_sides()?;
    }
    m.add_layers()?;
    opts.check_stop()?;
    opts.work.stage(MeshStage::Check);
    m.check_twins();
    m.output()
}

impl<'a> Mesher<'a> {
    pub(crate) fn new(solid: &'a Solid, opts: &'a MeshOptions) -> Result<Mesher<'a>, MeshError> {
        let tess = triangles_of(solid, opts)?;
        let sizing = Sizing::new(solid, &tess, opts, true)?;
        Ok(Mesher::with_sizes(solid, opts, &tess, sizing))
    }

    /// Nothing made yet; `tess` are the triangles `solid` is shown with.
    pub(crate) fn with_sizes(
        solid: &'a Solid,
        opts: &'a MeshOptions,
        tess: &Mesh,
        sizing: Sizing,
    ) -> Mesher<'a> {
        let corners = tess.tris.iter().flat_map(|t| t.p);
        let (lo, hi) = corners.chain(solid.vertices.iter().copied()).fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        let dt = Delaunay::new(lo, hi);
        Mesher {
            solid,
            opts,
            size: sizing.field,
            proximity: sizing.proximity,
            sag: sizing.sag,
            hmin: sizing.hmin,
            feet: Feet::default(),
            dt,
            dt_active: false,
            on: vec![On::Super; SUPER as usize],
            subs: Vec::new(),
            sub_free: Vec::new(),
            sub_key: HashMap::default(),
            edges: HashMap::default(),
            segs: Vec::new(),
            seg_key: HashMap::default(),
            queue: Vec::new(),
            recent: Vec::new(),
            fresh: Vec::new(),
            left_out: Vec::new(),
            has_gaps: solid.edges.iter().any(|e| e.gap > 0.0),
            drawn: false,
            growth: Growth::default(),
            gone: Vec::new(),
            joined_off: 0.0,
            follows: HashMap::default(),
            twins: None,
            refusal: None,
            notes: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn pt(&self, v: u32) -> DVec3 {
        self.dt.pts[v as usize]
    }

    pub(crate) fn new_vertex(&mut self, p: DVec3, on: On) -> u32 {
        let v = self.dt.add_point(p);
        self.on.push(on);
        v
    }
}
