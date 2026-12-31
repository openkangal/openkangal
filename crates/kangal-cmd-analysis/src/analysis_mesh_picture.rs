// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of a mesh (docs/design/analysis-options.md, "Mesh"): its
//! elements with their edges, coloured by their size or by a measure of
//! quality, one element marked, and the faces where no mesh could be made.

use crate::build::Shape;
use crate::command::{Legend, Overlay};
use crate::picture::Scale;
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_analysis::{BadSide, Measure, Meshed, Outside, Paint};
use kangal_kernel::geom::Mesh;
use std::sync::Arc;

/// What only a cut lets see, while the elements have no colours of their own.
const INSIDE: [u8; 3] = [245, 200, 90];
/// The outside of a mesh without colours.
const SKIN: [u8; 3] = [150, 170, 200];
/// A marked element, and faces that could not be meshed.
const MARK: [u8; 3] = [220, 30, 30];

/// The colours of the elements of a mesh.
pub(crate) struct Colours {
    values: Vec<Option<f64>>,
    /// The bad end is red, also where it is the low one.
    scale: Scale,
    pub(crate) legend: Legend,
}

impl Colours {
    /// `title` says what `paint` is.
    pub(crate) fn of(
        meshed: &Meshed,
        paint: Paint,
        title: &str,
        f: &NumberFormat,
    ) -> Option<Colours> {
        let values = meshed.values(paint).ok()?;
        let (quantity, title, turned) = match paint {
            Paint::Size => (Q::Length, title.to_owned(), true),
            Paint::Measure(m) => {
                let quantity = match m {
                    Measure::Volume => Q::Volume,
                    _ => Q::Real,
                };
                // A volume says nothing good or bad.
                let turned = m.bad_side() == BadSide::Low;
                (quantity, with_unit(title, m), turned)
            }
        };
        Colours::of_values(values, &title, quantity, turned, f)
    }

    /// Of a value for each element; `turned`: the small ones are red.
    pub(crate) fn of_values(
        values: Vec<Option<f64>>,
        title: &str,
        quantity: Q,
        turned: bool,
        f: &NumberFormat,
    ) -> Option<Colours> {
        let known = || values.iter().flatten().copied().filter(|v| v.is_finite());
        let least = known().fold(f64::INFINITY, f64::min);
        let most = known().fold(f64::NEG_INFINITY, f64::max);
        if least > most {
            return None;
        }
        let scale = Scale::even([least, most], turned);
        Some(Colours {
            values,
            scale,
            legend: scale.legend(title, quantity, f),
        })
    }

    fn element(&self, e: usize) -> Option<[u8; 3]> {
        let v = self.values.get(e).copied().flatten()?;
        Some(self.scale.colour(v, v))
    }
}

fn with_unit(title: &str, m: Measure) -> String {
    match m {
        Measure::MinDihedral | Measure::MaxDihedral => format!("{title} ({})", m.unit()),
        _ => title.to_owned(),
    }
}

/// The elements shown, as the part drawn in place of the body.
pub(crate) fn part(outside: &Outside) -> Mesh {
    let mut mesh = Mesh::default();
    for ([a, b, c], _) in &outside.triangles {
        mesh.push_tri(*a, *b, *c, 0);
    }
    for edge in &outside.edges {
        mesh.edges.push(*edge);
        mesh.edge_of.push(0);
    }
    mesh
}

/// The colours over the elements shown.
pub(crate) fn paint(outside: &Outside, colours: Option<&Colours>, out: &mut Overlay) {
    let Some(colours) = colours else {
        // Filled, so that the edges behind do not show through.
        let own = |cut: bool| if cut { INSIDE } else { SKIN };
        let all = outside.triangles.iter();
        Arc::make_mut(&mut out.shaded).extend(all.map(|t| (t.0, [own(t.1); 3])));
        return;
    };
    let shaded = Arc::make_mut(&mut out.shaded);
    for ((corners, _), e) in outside.triangles.iter().zip(&outside.owners) {
        if let Some(c) = colours.element(*e) {
            shaded.push((*corners, [c; 3]));
        }
    }
    out.legend = Some(colours.legend.clone());
}

/// Marks an element and says what is wrong with it.
pub(crate) fn mark(edges: &[[DVec3; 2]], place: DVec3, text: String, out: &mut Overlay) {
    out.coloured.extend(edges.iter().map(|e| (*e, MARK)));
    out.points.push(place);
    out.labels.push((place, text));
}

/// The display triangles of `faces` of `solid`.
pub(crate) fn triangles(solid: &Shape, faces: &[usize]) -> Vec<[DVec3; 3]> {
    let on = |f: u32| faces.contains(&(f as usize));
    let of = solid.mesh.tris.iter().filter(|t| on(t.face));
    of.map(|t| t.p).collect()
}

/// Shows where the meshing failed.
pub(crate) fn failed(faces: &[[DVec3; 3]], at: DVec3, out: &mut Overlay) {
    Arc::make_mut(&mut out.shaded).extend(faces.iter().map(|t| (*t, [MARK; 3])));
    out.points.push(at);
}

/// The corners of a box around `points`, wider by `margin`.
pub(crate) fn around(points: impl Iterator<Item = DVec3>, margin: f64) -> Option<[DVec3; 2]> {
    let bounds = points.fold(None, |b: Option<[DVec3; 2]>, p| {
        let [lo, hi] = b.unwrap_or([p, p]);
        Some([lo.min(p), hi.max(p)])
    });
    bounds.map(|[lo, hi]| [lo - margin, hi + margin])
}
