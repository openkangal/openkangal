// SPDX-License-Identifier: AGPL-3.0-or-later
//! About how many elements a mesh will have, without making it.
//!
//! The elements fill the volume, so their number is the integral of one
//! over the cube of the size, times a constant of the mesher. The volume is
//! summed as columns from the skin inwards, each half as long as the
//! material is thick there: that puts the samples where sizes are small.
//! What the columns of a round part count twice or miss is put right by the
//! known volume. The same field of sizes tells the size on a face.
//!
//! A coarse skin of a round part is made finer until it holds the volume;
//! the estimate foresees that ([`foresee`]).
//!
//! It works on the triangles the part is shown with, never on the exact
//! faces, and the number of columns does not follow that of the triangles:
//! a wheel with blades has hundreds of thousands of them.
//!
//! Design: `docs/design/mesh-sizing.md`, "How many elements".

use crate::hold_volume::foresee;
use crate::proximity::ProximitySpec;
use crate::size::SizeField;
use crate::sizing::Sizing;
use crate::stop::triangles_of;
use crate::thickness::{cross, longest, Space, OPPOSED_ANGLE};
use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::bvh::Bvh;
use kangal_geom::geom::{Mesh, Ray};

/// Elements in a cube as long as the size: measured on finished meshes
/// (`tests/estimate.rs`).
const PER_CUBE: f64 = 13.0;
/// Triangles in a square of the skin as long as the size.
const PER_SQUARE: f64 = 2.6;
/// The columns the skin is cut into, about.
const COLUMNS: f64 = 3000.0;
/// A face has at least about so many of its own.
const ON_FACE: f64 = 16.0;
/// Places looked at in a column.
const STEPS: usize = 8;
/// Two sides that lean against each other more than this (cosine) run
/// together: sizes between them do not follow the thickness down to zero.
const PARALLEL: f64 = 0.99;
/// They stop at this part of the size.
const SHARP_FLOOR: f64 = 0.1;

/// The number of elements told, and the work it took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estimate {
    pub elements: usize,
    /// Triangles the solid is shown with.
    pub triangles: usize,
    pub columns: usize,
    /// Curvatures of faces worked out.
    pub curvatures: usize,
}

/// About how many elements `solid` will have with `opts`; within a third of
/// the number on usual parts. Wrong settings are refused as the mesher does.
pub fn estimate(solid: &Solid, opts: &MeshOptions) -> Result<usize, MeshError> {
    Ok(estimate_in_detail(solid, opts)?.elements)
}

/// [`estimate`] with the work it took.
pub fn estimate_in_detail(solid: &Solid, opts: &MeshOptions) -> Result<Estimate, MeshError> {
    let swept = opts.method.sweep();
    if let Some(elements) = swept.and_then(|s| crate::sweep::estimate(solid, opts, s)) {
        return Ok(Estimate {
            elements,
            ..Estimate::default()
        });
    }
    if !opts.rings.is_empty() {
        return estimate_in_detail(solid, &crate::rings::as_layers(solid, opts)?);
    }
    let skin = triangles_of(solid, opts)?;
    let mut sizing = Sizing::new(solid, &skin, opts, false)?;
    foresee(&mut sizing, solid, &skin, opts)?;
    let boxes: Vec<(DVec3, DVec3)> = (skin.tris.iter())
        .map(|t| {
            let [a, b, c] = t.p;
            (a.min(b).min(c), a.max(b).max(c))
        })
        .collect();
    let mut areas = vec![0.0; solid.faces.len()];
    for t in &skin.tris {
        areas[t.face as usize] += area(&t.p);
    }
    let whole: f64 = areas.iter().sum();
    let mut sum = Sum {
        opts,
        across: opts.elements_across.map(|elements| ProximitySpec {
            elements,
            size: opts.size,
            min_size: sizing.hmin,
            growth: opts.growth,
        }),
        sizing: &sizing,
        skin: &skin,
        tree: Bvh::new(&boxes),
        volume: 0.0,
        elements: 0.0,
        layered: 0.0,
        columns: Vec::new(),
    };
    // The triangles come face by face; small ones share a column.
    let mut waiting = 0.0;
    for (i, t) in skin.tris.iter().enumerate() {
        if i % 1024 == 0 {
            opts.check_stop()?;
        }
        let face = t.face as usize;
        let most = (whole / COLUMNS).min(areas[face] / ON_FACE);
        let own = area(&t.p);
        if own > most {
            sum.cut(t.p, t.normal, face, most);
        } else {
            waiting += own;
        }
        let ends = skin.tris.get(i + 1).is_none_or(|n| n.face != t.face);
        if waiting > 0.0 && (waiting >= most || ends) {
            sum.add(t.p, t.normal, face, waiting);
            waiting = 0.0;
        }
    }
    sum.fill()?;
    if sum.volume <= 0.0 {
        return Err(MeshError::Surface("the solid has no volume".into()));
    }
    let filled = PER_CUBE * sum.elements * skin.volume().abs() / sum.volume;
    Ok(Estimate {
        elements: (filled + sum.layered).round() as usize,
        triangles: skin.tris.len(),
        columns: sum.columns.len(),
        curvatures: sizing.bends,
    })
}

/// The element size on each of `faces`: the mean over its area, as sizes,
/// curves and controls ask for it. Two bodies that touch get the same mesh
/// size on both sides by giving both the smaller one.
pub fn face_sizes(
    solid: &Solid,
    opts: &MeshOptions,
    faces: &[usize],
) -> Result<Vec<f64>, MeshError> {
    let skin = triangles_of(solid, opts)?;
    let sizing = Sizing::new(solid, &skin, opts, true)?;
    let mean = |face: &usize| {
        let on = skin.tris.iter().filter(|t| t.face as usize == *face);
        let (area, sum) = on.fold((0.0, 0.0), |(whole, sum), t| {
            let own = area(&t.p);
            let h = sizing.field.at((t.p[0] + t.p[1] + t.p[2]) / 3.0);
            (whole + own, sum + own * h)
        });
        if area > 0.0 {
            sum / area
        } else {
            opts.size
        }
    };
    Ok(faces.iter().map(mean).collect())
}

fn area(p: &[DVec3; 3]) -> f64 {
    0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()
}

struct Sum<'a> {
    opts: &'a MeshOptions,
    /// Elements wanted across walls.
    across: Option<ProximitySpec>,
    sizing: &'a Sizing,
    skin: &'a Mesh,
    tree: Bvh,
    /// Of all the columns together.
    volume: f64,
    /// The integral over them.
    elements: f64,
    /// Elements in layers along faces.
    layered: f64,
    columns: Vec<Column>,
}

/// Material below a piece of the skin, half as deep as it is thick there.
struct Column {
    at: DVec3,
    /// To its other end.
    way: DVec3,
    face: usize,
    /// What it stands for of the face.
    own: f64,
    /// The size the elements wanted across a wall ask for.
    wall: f64,
}

impl Sum<'_> {
    /// Adds the columns below a triangle, cut until it is no larger than
    /// `most`.
    fn cut(&mut self, p: [DVec3; 3], normal: DVec3, face: usize, most: f64) {
        let own = area(&p);
        if own <= most {
            self.add(p, normal, face, own);
            return;
        }
        let (i, _) = longest(&p);
        let (a, b, c) = (p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
        let m = (a + b) * 0.5;
        self.cut([a, m, c], normal, face, most);
        self.cut([m, b, c], normal, face, most);
    }

    /// Adds the column below the middle of a triangle; it stands for `own`
    /// of the face.
    fn add(&mut self, p: [DVec3; 3], normal: DVec3, face: usize, own: f64) {
        let at = (p[0] + p[1] + p[2]) / 3.0;
        let (thick, facing) = self.thickness(at, -normal);
        let half = 0.5 * thick;
        self.volume += own * half;
        self.columns.push(Column {
            at,
            way: -normal * half,
            face,
            own,
            wall: self.wall_size(thick, facing),
        });
    }

    /// The sizes of the walls. A column that goes into a plate from its narrow
    /// side sees no wall; the ones across the plate tell it.
    fn walls(&self) -> Option<SizeField> {
        self.across.as_ref()?;
        let (size, growth) = (self.opts.size, self.opts.growth);
        let mut out = SizeField::new(size, self.sizing.hmin, growth);
        for c in &self.columns {
            let end = c.at + c.way;
            out.add([c.at, end, end], c.wall);
        }
        out.finish();
        Some(out)
    }

    /// Counts the elements in all the columns.
    fn fill(&mut self) -> Result<(), MeshError> {
        let walls = self.walls();
        for (i, c) in self.columns.iter().enumerate() {
            if i % 1024 == 0 {
                self.opts.check_stop()?;
            }
            let size = |p: DVec3| {
                let wall = walls.as_ref().map_or(c.wall, |w| w.at(p).min(c.wall));
                self.sizing.field.at(p).min(wall)
            };
            // Closer together at the skin, where the small sizes are.
            let depth = |i: usize| (i as f64 / STEPS as f64).powi(2);
            let long = c.way.length();
            for i in 0..STEPS {
                let (from, to) = (depth(i), depth(i + 1));
                let h = size(c.at + c.way * (0.5 * (from + to)));
                self.elements += c.own * long * (to - from) / h.powi(3);
            }
            let mut layers = self.opts.layers.iter().rev();
            if let Some(l) = layers.find(|l| l.faces.contains(&c.face)) {
                let h = size(c.at);
                self.layered += 3.0 * l.count as f64 * PER_SQUARE * c.own / (h * h);
            }
        }
        Ok(())
    }

    /// The size the elements wanted across a wall ask for, its sides
    /// `facing` each other (the cosine).
    fn wall_size(&self, thick: f64, facing: f64) -> f64 {
        let Some(across) = &self.across else {
            return f64::INFINITY;
        };
        if thick <= 0.0 || facing < OPPOSED_ANGLE.to_radians().cos() {
            return f64::INFINITY;
        }
        let floor = match facing > PARALLEL {
            true => across.min_size,
            false => across.min_size.max(SHARP_FLOOR * across.size),
        };
        across.wanted_size(Space::Wall, thick).max(floor)
    }

    /// How far the material goes on from `at` along `dir`, and the cosine
    /// between `dir` and the normal of the skin there.
    fn thickness(&self, at: DVec3, dir: DVec3) -> (f64, f64) {
        let ray = Ray { origin: at, dir };
        let (lo, hi) = self.skin.bounds().unwrap_or_default();
        let whole = lo.distance(hi);
        let mut near = (f64::INFINITY, 0.0);
        self.tree.query(
            &ray,
            |_| 1e-9 * whole,
            |i| {
                if let Some((t, n)) = cross(at, dir, &self.skin.tris[i].p) {
                    if t > 1e-7 * whole && t < near.0 && n.dot(dir) > 0.0 {
                        near = (t, n.dot(dir));
                    }
                }
            },
        );
        match near.0.is_finite() {
            true => near,
            false => (0.0, 0.0),
        }
    }
}
