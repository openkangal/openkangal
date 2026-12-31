// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh export: STL (binary and ASCII), OBJ and 3MF; B-rep export: IGES
//! (`iges`) and STEP AP214 / AP242 (`step`); a light copy of a whole product as glTF (`gltf`),
//! alone or in a page with a viewer (`page`); a product as a mesh file (`assembly`); drawing sheets as PDF and DXF, and DXF read back into sheet
//! strokes (`pdf`, `dxf`, `dxf_import`).
//!
//! Pure functions from triangle meshes to bytes, so they run on every
//! platform (the front end only stores the bytes, `FileRequest::Export`).
//! Units are millimetres in the model's own coordinate system (Z up).
//!
//! The mesh of a solid comes from the kernel's tessellation; [`mesh_of`] picks
//! its resolution from a linear (sag) and an angular tolerance, so a finer
//! tolerance really gives a finer mesh.

pub mod assembly;
pub mod budget;
pub mod dashes;
pub mod dxf;
pub mod dxf_import;
pub mod gltf;
pub mod iges;
pub mod names;
mod obj;
pub mod page;
pub mod pdf;
pub mod picture_pdf;
mod settings;
pub mod sheet2d;
pub mod step;
mod stl;
pub mod svg;
#[doc(hidden)]
pub mod threemf;
pub mod ttf;
pub mod zip;

pub use settings::{ExportSettings, Quality};

use glam::DVec3;
use kangal_kernel::brep::{Curve, Solid};
use kangal_kernel::geom::Mesh;
use kangal_kernel::surface::Surface;
use std::collections::HashMap;

/// A file format of [`encode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    StlBinary,
    StlAscii,
    Obj,
    ThreeMf,
    /// IGES 5.3, faces as trimmed surfaces (144).
    Iges,
    /// IGES 5.3, solids as manifold solid B-rep objects (186).
    IgesBrep,
    /// STEP AP214 (`AUTOMOTIVE_DESIGN`), the exact B-rep with colours.
    Step,
    /// STEP AP242, the exact B-rep with colours.
    StepAp242,
    /// Binary glTF 2.0: a light copy with tree, names, places and colours.
    Glb,
    /// The light copy with a viewer round it: a page that turns in a browser.
    Page,
}

impl Format {
    pub const ALL: [Format; 10] = [
        Format::StlBinary,
        Format::StlAscii,
        Format::Obj,
        Format::ThreeMf,
        Format::Iges,
        Format::IgesBrep,
        Format::Step,
        Format::StepAp242,
        Format::Glb,
        Format::Page,
    ];

    /// Whether the format holds the exact B-rep (written by
    /// [`iges::write`] or [`step::write`] from the bodies, not from
    /// meshes).
    pub fn is_brep(self) -> bool {
        matches!(
            self,
            Format::Iges | Format::IgesBrep | Format::Step | Format::StepAp242
        )
    }

    /// Whether it is a copy to look at, which says its unit and axes itself.
    pub fn is_light(self) -> bool {
        matches!(self, Format::Glb | Format::Page)
    }

    /// The STEP schema of a STEP format.
    pub fn step_schema(self) -> Option<step::Schema> {
        match self {
            Format::Step => Some(step::Schema::Ap214),
            Format::StepAp242 => Some(step::Schema::Ap242),
            _ => None,
        }
    }

    /// The name MCP tools use.
    pub fn id(self) -> &'static str {
        match self {
            Format::StlBinary => "stl_binary",
            Format::StlAscii => "stl_ascii",
            Format::Obj => "obj",
            Format::ThreeMf => "3mf",
            Format::Iges => "iges",
            Format::IgesBrep => "iges_brep",
            Format::Step => "step",
            Format::StepAp242 => "step_ap242",
            Format::Glb => "glb",
            Format::Page => "page",
        }
    }

    pub fn from_id(id: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.id() == id)
    }

    /// The format a file name suggests (`.stl` is binary STL).
    pub fn from_path(path: &str) -> Option<Format> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "stl" => Some(Format::StlBinary),
            "obj" => Some(Format::Obj),
            "3mf" => Some(Format::ThreeMf),
            "igs" | "iges" => Some(Format::Iges),
            "stp" | "step" => Some(Format::Step),
            "glb" => Some(Format::Glb),
            "html" | "htm" => Some(Format::Page),
            _ => None,
        }
    }

    /// File name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::StlBinary | Format::StlAscii => "stl",
            Format::Obj => "obj",
            Format::ThreeMf => "3mf",
            Format::Iges | Format::IgesBrep => "igs",
            Format::Step | Format::StepAp242 => "stp",
            Format::Glb => "glb",
            Format::Page => "html",
        }
    }

    /// i18n key of the name shown in the dialog.
    pub fn text_key(self) -> &'static str {
        match self {
            Format::StlBinary => "fmt_stl_binary",
            Format::StlAscii => "fmt_stl_ascii",
            Format::Obj => "fmt_obj",
            Format::ThreeMf => "fmt_3mf",
            Format::Iges => "fmt_iges",
            Format::IgesBrep => "fmt_iges_brep",
            Format::Step => "fmt_step",
            Format::StepAp242 => "fmt_step_ap242",
            Format::Glb => "fmt_glb",
            Format::Page => "fmt_page",
        }
    }
}

/// One body to export: a name and its triangles (outward counter-clockwise).
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub mesh: Mesh,
    /// A beam lattice: 3MF writes it as beams (its Beam Lattice extension)
    /// with the skin as triangles instead of `mesh`; the other formats
    /// write `mesh`.
    pub beams: Option<std::sync::Arc<Beams>>,
    /// Its colour and material, where the format carries them (3MF base
    /// materials); `None` writes none.
    pub appearance: Option<Appearance>,
}

/// What a body looks like and is made of, as exporters write it: the
/// colour it is shown in (its graphic colour, else its material's) and
/// the name of its material (`material::export_material`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub colour: Option<[u8; 3]>,
    pub material: Option<String>,
}

impl Appearance {
    /// Nothing to write.
    pub fn is_empty(&self) -> bool {
        self.colour.is_none() && self.material.is_none()
    }
}

/// A body made of beams: its triangles besides the beams (a skin; may be
/// empty) and the beams.
#[derive(Clone, Debug)]
pub struct Beams {
    pub skin: Mesh,
    pub lattice: kangal_implicit::lattice::BeamLattice,
    /// Balls at lattice nodes, a node blend's stand-in (3MF Beam Lattice
    /// balls): the lattice vertex and the ball's radius, mm.
    pub balls: Vec<(u32, f64)>,
}

/// How finely curved geometry is meshed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Largest distance, mm, between a curve or surface and its mesh.
    pub linear: f64,
    /// Largest angle, radians, one segment of a curve may turn.
    pub angular: f64,
}

impl Default for Tolerance {
    fn default() -> Self {
        Tolerance {
            linear: 0.01,
            angular: 10f64.to_radians(),
        }
    }
}

/// Fewest and most segments per full turn of a circle.
const MIN_SEGMENTS: usize = 8;
const MAX_SEGMENTS: usize = 4096;

/// The largest radius of any curved face or circular edge of `solid`.
fn largest_radius(solid: &Solid) -> f64 {
    let mut r = 0.0f64;
    for face in &solid.faces {
        r = r.max(match face.surface {
            Surface::Plane(_) => 0.0,
            Surface::Cylinder(c) => c.radius,
            Surface::Cone(c) => c.radius.max(c.radius_at(1.0)),
            Surface::Sphere(s) => s.radius,
            Surface::Torus(t) => t.major + t.minor,
            // The size of the curve bounds the radius of its rounder parts.
            Surface::Extrusion(ref x) => x.bounds2().0.distance(x.bounds2().1),
            // Bounded by the sizes of its rows below (the section is small).
            Surface::Sweep(_) => 0.0,
            // The size of the control net bounds the radius of its rounder
            // parts.
            Surface::Bspline(ref b) => {
                let (lo, hi) = b.bbox();
                lo.distance(hi)
            }
        });
    }
    for e in &solid.edges {
        r = r.max(match &e.curve {
            Curve::Line(_) => 0.0,
            Curve::Circle(c) => c.radius,
            Curve::Ellipse(el) => el.a.max(el.b),
            // It lies on two of the faces above, whose radii bound its sag.
            Curve::Intersection(_) => 0.0,
            Curve::Spline(s) => s.bounds2().0.distance(s.bounds2().1),
            Curve::Bspline(b) => {
                let (lo, hi) = b.bbox();
                lo.distance(hi)
            }
        });
    }
    r
}

/// Segments per full turn that keep a circle of the solid's largest radius
/// within the tolerances: the chord of `n` segments sags by
/// `r (1 - cos(pi / n))`, and one segment turns `2 pi / n`.
pub fn segments_for(solid: &Solid, tol: Tolerance) -> usize {
    let r = largest_radius(solid);
    let mut n = MIN_SEGMENTS as f64;
    if r > 0.0 && tol.linear > 0.0 {
        let ratio = (1.0 - tol.linear / r).clamp(-1.0, 1.0);
        n = n.max((std::f64::consts::PI / ratio.acos()).ceil());
    }
    if tol.angular > 0.0 {
        n = n.max((std::f64::consts::TAU / tol.angular).ceil());
    }
    (n as usize).clamp(MIN_SEGMENTS, MAX_SEGMENTS)
}

/// The mesh of `solid` at the given tolerance, as far as [`budget::MOST`]
/// triangles go.
pub fn mesh_of(solid: &Solid, tol: Tolerance) -> Mesh {
    budget::mesh_within(solid, tol).0
}

/// The file of `bodies` in a mesh `format`. A B-rep format
/// ([`Format::is_brep`]) is written from the bodies themselves
/// ([`iges::write`]): of meshes it gives no bytes. Nor does the light copy,
/// which is written from a model with its tree ([`gltf::write`]).
pub fn encode(format: Format, bodies: &[Body]) -> Vec<u8> {
    match format {
        Format::StlBinary => stl::binary(bodies),
        Format::StlAscii => stl::ascii(bodies),
        Format::Obj => obj::encode(bodies),
        Format::ThreeMf => threemf::encode(bodies),
        Format::Iges
        | Format::IgesBrep
        | Format::Step
        | Format::StepAp242
        | Format::Glb
        | Format::Page => Vec::new(),
    }
}

/// A mesh with shared vertices: triangles index into `vertices`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Welded {
    pub vertices: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Welded {
    /// Whether every side of a triangle is that of another one the other way
    /// round, so that it encloses a volume.
    pub fn is_closed(&self) -> bool {
        let mut open: HashMap<(u32, u32), i64> = HashMap::new();
        for t in &self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *open.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        !self.triangles.is_empty() && open.values().all(|n| *n == 0)
    }
}

/// Merges vertices that lie at the same place (within 1e-7 mm) and drops
/// triangles that collapse to a line or point.
pub fn weld(mesh: &Mesh) -> Welded {
    const GRID: f64 = 1e7;
    let key = |p: DVec3| {
        [
            (p.x * GRID).round() as i64,
            (p.y * GRID).round() as i64,
            (p.z * GRID).round() as i64,
        ]
    };
    let mut index: HashMap<[i64; 3], u32> = HashMap::new();
    let mut out = Welded::default();
    for t in &mesh.tris {
        let ids = t.p.map(|p| {
            *index.entry(key(p)).or_insert_with(|| {
                out.vertices.push(p);
                (out.vertices.len() - 1) as u32
            })
        });
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[2] != ids[0] {
            out.triangles.push(ids);
        }
    }
    out
}

/// A number without `-0`.
pub(crate) fn clean(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

/// The unit normal of a triangle (zero for a degenerate one).
pub(crate) fn normal_of(p: [DVec3; 3]) -> DVec3 {
    (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero()
}

#[cfg(test)]
mod tests;
