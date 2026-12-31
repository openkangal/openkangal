// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mass properties of what Measure Inertia measures (docs/design/
//! materials.md): a body, the whole part, or a component or the whole of a
//! product. Volumes in mm³, densities from the materials (kg/mm³ here,
//! kg/m³ in the library), masses in kg, inertia in kg·mm². B-rep solids are
//! integrated exactly on their faces (`kangal_kernel::measure::
//! solid_mass_properties`), meshes by their signed tetrahedra; a body
//! without a material weighs 1000 kg/m³.

use crate::build::{Build, Shape, ShapeData};
use crate::component_state::Weights;
use crate::doc::{Document, FeatureId};
use crate::material::{Material, DEFAULT_DENSITY};
use crate::product::part_of;
use crate::welds::Metal;
use glam::{DMat3, DVec3};
use kangal_kernel::brep::{BodyKind, Curve, Face, Solid, Surface};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::{mesh_mass_properties, principal_axes, MassProperties, MassSum};
use kangal_kernel::parallel;

/// The volume properties of one shown body: exact for a B-rep solid, those
/// of the triangles for a mesh body. `None` for what has no volume
/// (surfaces, curves, points) or an open mesh's nothing.
pub fn shape_properties(shape: &ShapeData) -> Option<MassProperties> {
    if shape.is_mesh() {
        return mesh_mass_properties(shape.mesh.each_corners());
    }
    if shape.solid.kind() != Some(BodyKind::Solid) {
        return None;
    }
    crate::measure::solid_mass_properties(&shape.solid)
}

/// The most free-form or marched faces a body has whose volume is still
/// integrated for an answer nobody waits for: each may take a second.
const SLOW_FACES: usize = 40;

/// Takes integrating the volume of `solid` long?
pub fn measures_slowly(solid: &Solid) -> bool {
    let marched = |f: &Face| {
        let edges = f.loops.iter().flatten();
        let mut curves = edges.map(|e| &solid.edges[e.edge].curve);
        curves.any(|c| matches!(c, Curve::Intersection(_) | Curve::Bspline(_)))
    };
    let slow =
        |f: &&Face| matches!(f.surface, Surface::Bspline(_) | Surface::Sweep(_)) || marched(f);
    solid.faces.iter().filter(slow).nth(SLOW_FACES).is_some()
}

/// [`shape_properties`] for a report of what is there: those of the display
/// mesh, not exact, for a body whose faces would take minutes (a bladed
/// wheel). Measure Inertia always integrates.
pub fn quick_properties(shape: &ShapeData) -> Option<MassProperties> {
    if shape.solid.kind() == Some(BodyKind::Solid) && measures_slowly(&shape.solid) {
        return mesh_mass_properties(shape.mesh.each_corners());
    }
    shape_properties(shape)
}

/// [`quick_properties`] of each of `shapes`, side by side: a product that was
/// just opened has none of them yet, and a body can take a second.
pub fn quick_properties_of(shapes: &[Shape]) -> Vec<Option<MassProperties>> {
    parallel::map_if(shapes.len() > 1, shapes.len(), |k| {
        quick_properties(&shapes[k])
    })
}

/// What Measure Inertia shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Inertia {
    pub sum: MassSum,
    /// The bodies measured.
    pub bodies: usize,
    /// Some body has no material: it weighs [`DEFAULT_DENSITY`].
    pub default_density: bool,
    /// The one density of every body measured, kg/m³, if they share one.
    pub density: Option<f64>,
}

impl Inertia {
    fn new() -> Inertia {
        Inertia {
            sum: MassSum::default(),
            bodies: 0,
            default_density: false,
            density: None,
        }
    }

    /// Adds body `p` of `material` (`None`, or one without a density: the
    /// default density), or of the density `own` whatever its material.
    fn add(&mut self, p: &MassProperties, material: Option<&Material>, own: Option<f64>) {
        let given = own.or_else(|| material.and_then(Material::usable_density));
        let density = given.unwrap_or(DEFAULT_DENSITY);
        self.default_density |= given.is_none();
        self.density = match (self.bodies, self.density) {
            (0, _) => Some(density),
            (_, Some(d)) if d == density => Some(d),
            _ => None,
        };
        self.sum.add(p, density * 1e-9);
        self.bodies += 1;
    }

    /// Adds the metal of a weld, each straight piece of it as a line; `own`: of
    /// this density, kg/m³. It is no body, and as a line not exact.
    pub fn add_metal(&mut self, metal: &Metal, own: Option<f64>) {
        let density = own.unwrap_or(metal.density);
        self.density = self.density.filter(|d| *d == density);
        for bar in &metal.bars {
            let [a, b] = bar.ends;
            let d = b - a;
            let along = DMat3::from_cols(d * d.x, d * d.y, d * d.z);
            let p = MassProperties {
                volume: bar.volume,
                area: 0.0,
                centroid: a.lerp(b, 0.5),
                second: along * (bar.volume / 12.0),
                exact: false,
            };
            self.sum.add(&p, density * 1e-9);
        }
    }

    /// The centre of gravity, mm.
    pub fn cog(&self) -> Option<DVec3> {
        self.sum.centroid()
    }

    /// The inertia tensor at the centre of gravity, kg·mm² (off the
    /// diagonal: the tensor's own −∫xy dm).
    pub fn matrix(&self) -> DMat3 {
        self.sum.inertia()
    }

    /// The inertia tensor about `p`, in the axes of the part, kg·mm².
    pub fn matrix_at(&self, p: DVec3) -> DMat3 {
        let Some(g) = self.cog() else {
            return DMat3::ZERO;
        };
        let r = g - p;
        let outer = DMat3::from_cols(r * r.x, r * r.y, r * r.z);
        let shift = DMat3::from_diagonal(DVec3::splat(r.length_squared())) - outer;
        self.matrix() + shift * self.sum.mass
    }

    /// The inertia tensor about the origin of `f`, in its axes, kg·mm².
    pub fn matrix_in(&self, f: &Frame) -> DMat3 {
        let turn = DMat3::from_cols(f.x, f.y, f.z);
        turn.transpose() * self.matrix_at(f.origin) * turn
    }

    /// The moment of inertia about the axis through `origin` along the unit
    /// vector `dir`, kg·mm².
    pub fn about_axis(&self, origin: DVec3, dir: DVec3) -> f64 {
        dir.dot(self.matrix_at(origin) * dir)
    }

    /// The principal moments (smallest first), kg·mm², and their axes.
    pub fn principal(&self) -> ([f64; 3], [DVec3; 3]) {
        principal_axes(&self.matrix())
    }
}

/// The bodies of a part shown in the view (`shown` says which), or only
/// those of `bodies`; `own`: weighed with this density, kg/m³.
pub fn of_part(
    doc: &Document,
    build: &Build,
    bodies: &[FeatureId],
    own: Option<f64>,
    shown: impl Fn(FeatureId) -> bool,
) -> Inertia {
    let mut out = Inertia::new();
    for shape in &build.shapes {
        let wanted = match bodies {
            [] => shown(shape.feature),
            some => some.contains(&shape.feature),
        };
        if !wanted {
            continue;
        }
        if let Some(p) = shape_properties(shape) {
            out.add(&p, doc.state.materials.of_body(shape.feature), own);
        }
    }
    out
}

/// The solids of a product's view (placed in the product) for which `take`
/// says yes, each with the material its part gave it, or the density `own`.
/// `weights`: which weigh nothing, and which have a mass typed for them; that
/// is shared out as their materials would share it.
pub fn of_product(
    build: &Build,
    weights: &Weights,
    own: Option<f64>,
    take: impl Fn(FeatureId) -> bool,
) -> Inertia {
    let material = |shape: &Shape| {
        let mut all = build.materials.iter();
        all.find(|(id, _)| *id == shape.feature).map(|(_, m)| m)
    };
    let density = |shape: &Shape| {
        let known = material(shape).and_then(Material::usable_density);
        known.unwrap_or(DEFAULT_DENSITY)
    };
    let counts = |shape: &&Shape| !weights.none.contains(&part_of(shape.feature));
    // How much heavier each group is than its materials say.
    let typed = weights.typed.iter().filter(|_| own.is_none());
    let factors: Vec<(&[u64], f64)> = typed
        .filter_map(|(parts, mass)| {
            let of = |s: &&Shape| parts.contains(&part_of(s.feature));
            let shapes = build.shapes.iter().filter(counts).filter(of);
            let by_material: f64 = shapes
                .filter_map(|s| Some(shape_properties(s)?.volume * density(s) * 1e-9))
                .sum();
            (by_material > 0.0).then(|| (&parts[..], mass / by_material))
        })
        .collect();
    let mut out = Inertia::new();
    for shape in (build.shapes.iter().filter(counts)).filter(|s| take(s.feature)) {
        if let Some(p) = shape_properties(shape) {
            let part = part_of(shape.feature);
            let factor = factors.iter().find(|(parts, _)| parts.contains(&part));
            let given = factor.map(|(_, k)| density(shape) * k);
            out.add(&p, material(shape), own.or(given));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::measure::solid_mass_properties;
    use kangal_kernel::primitive::make_cylinder;

    /// A steel roller beside the origin about its own axis, about a hinge
    /// and in turned axes: the closed forms of a cylinder.
    #[test]
    fn a_roller_about_a_hinge() {
        let at = Frame {
            origin: DVec3::new(40.0, 0.0, 0.0),
            ..Frame::WORLD
        };
        let roller = make_cylinder(&at, 10.0, 60.0).unwrap();
        assert!(!measures_slowly(&roller));
        let mut sum = Inertia::new();
        sum.add(&solid_mass_properties(&roller).unwrap(), None, Some(7850.0));
        assert!(!sum.default_density);
        let mass = std::f64::consts::PI * 100.0 * 60.0 * 7850.0e-9;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * (1.0 + b.abs()), "{a} {b}");
        near(sum.sum.mass, mass);
        let own = mass * 100.0 / 2.0;
        near(sum.about_axis(at.origin, DVec3::Z), own);
        near(sum.about_axis(DVec3::ZERO, DVec3::Z), own + mass * 1600.0);
        // Axes whose x is the part's z: the hinge moment stands first.
        let turned = Frame {
            origin: DVec3::ZERO,
            x: DVec3::Z,
            y: DVec3::X,
            z: DVec3::Y,
        };
        let m = sum.matrix_in(&turned);
        near(m.x_axis.x, own + mass * 1600.0);
        // -∫ x z dm = -m 40 · 30.
        near(m.x_axis.y, -mass * 1200.0);
    }

    /// A line of 0.6 kg, 30 mm long and 40 mm off the axis: m L² / 12 about its
    /// middle, nothing about itself, m 40² more about the axis.
    #[test]
    fn the_metal_of_a_weld_is_a_line() {
        let bar = crate::welds::Bar {
            ends: [DVec3::new(40.0, 0.0, 0.0), DVec3::new(40.0, 30.0, 0.0)],
            volume: 1000.0,
        };
        let metal = Metal {
            components: vec![1, 2],
            density: 6.0e5,
            bars: vec![bar],
        };
        let mut sum = Inertia::new();
        sum.add_metal(&metal, None);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * (1.0 + b.abs()), "{a} {b}");
        near(sum.sum.mass, 0.6);
        near(sum.cog().unwrap().y, 15.0);
        let m = sum.matrix();
        near(m.x_axis.x, 45.0);
        near(m.y_axis.y, 0.0);
        near(m.z_axis.z, 45.0);
        near(
            sum.about_axis(DVec3::new(0.0, 15.0, 0.0), DVec3::Z),
            45.0 + 960.0,
        );
        // Another density for all.
        let mut half = Inertia::new();
        half.add_metal(&metal, Some(3.0e5));
        near(half.sum.mass, 0.3);
    }

    /// A wheel's worth of faces between marched edges is not integrated for
    /// a report.
    #[test]
    fn a_body_of_many_free_form_faces_measures_slowly() {
        let mut solid = make_cylinder(&Frame::WORLD, 10.0, 60.0).unwrap();
        let ends = [DVec3::ZERO, DVec3::X];
        let curve =
            kangal_kernel::bspline::BsplineCurve::line_segment(ends[0], ends[1], 0.0, 1.0).unwrap();
        solid.edges[0].curve = Curve::Bspline(std::sync::Arc::new(curve));
        assert!(!measures_slowly(&solid), "a few faces are worth it");
        let face = solid.faces.iter().find(|f| {
            let mut edges = f.loops.iter().flatten();
            edges.any(|e| e.edge == 0)
        });
        let face = face.unwrap().clone();
        solid.faces.extend(vec![face; SLOW_FACES + 1]);
        assert!(measures_slowly(&solid));
    }
}
