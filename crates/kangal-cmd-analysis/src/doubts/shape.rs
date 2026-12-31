// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size of the elements against the thinnest wall and the short edges of
//! each body.

use super::{Doubt, Mend, Weight, Words};
use crate::analysis::{Analysis, ElementOrder, Study};
use crate::analysis_bodies::{is_structure, mesh_of_body, taking};
use crate::analysis_case::size_of;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::tr;
use crate::units::Quantity as Q;
use crate::worked_out;

/// An edge shorter than this part of the elements makes them small.
const SHORT: f64 = 0.2;
/// So many faces are named.
const NAMED: usize = 3;

/// What was measured of a solid.
struct Measured {
    shape: Shape,
    /// The shortest edge of every face that has one.
    shortest: Vec<(usize, f64)>,
}

/// What was looked at so far, since it takes a moment: a window asks again
/// whenever something in it changes.
#[derive(Default)]
pub(crate) struct Shapes {
    solids: Vec<Measured>,
    /// The doubts by hand and of the shape, by the stamp of the study.
    pub(super) asked: Vec<(String, Vec<Doubt>)>,
    /// Only what is known is told, and nothing that may take long is looked at.
    pub(crate) only_known: bool,
    /// Something was left out, for that reason or since the work was stopped.
    pub(crate) open: bool,
}

impl Shapes {
    fn of(&mut self, shape: &Shape) -> &Measured {
        let known = self
            .solids
            .iter()
            .position(|m| Shape::ptr_eq(&m.shape, shape));
        let at = known.unwrap_or_else(|| {
            self.solids.push(measure(shape));
            self.solids.len() - 1
        });
        &self.solids[at]
    }
}

fn measure(shape: &Shape) -> Measured {
    let solid = &shape.solid;
    let lengths: Vec<Option<f64>> = (solid.edges.iter())
        .map(|e| (!e.seam).then(|| kangal_kernel::measure::edge_length(e).value))
        .collect();
    let shortest = |(i, face): (usize, &kangal_kernel::brep::Face)| {
        let own = face.loops.iter().flatten();
        let own = own.filter_map(|c| *lengths.get(c.edge)?);
        // One without length is where a round face runs to a point.
        let own = own.filter(|l| *l > 0.0).reduce(f64::min)?;
        Some((i, own))
    };
    Measured {
        shape: shape.clone(),
        shortest: solid
            .faces
            .iter()
            .enumerate()
            .filter_map(shortest)
            .collect(),
    }
}

/// `sheets`: the bodies that were told of as sheets; `None`: the only one.
pub(super) fn doubts(
    a: &Analysis,
    study: &Study,
    source: &Source,
    words: Words,
    shapes: &mut Shapes,
    sheets: &[Option<String>],
) -> Vec<Doubt> {
    if !study.needs_mesh() {
        return Vec::new();
    }
    let on: Vec<_> = match is_structure(a) {
        true => (taking(a, source).iter())
            .map(|t| {
                (
                    t.solid,
                    t.entry.name.clone(),
                    mesh_of_body(a, study, t.entry),
                )
            })
            .collect(),
        false => {
            let mesh = a.mesh_of(study);
            let solid = source.solid(mesh.body).into_iter();
            solid
                .map(|s| (s, source.name(s.feature), mesh.clone()))
                .collect()
        }
    };
    let (lang, f) = (words.lang, words.f);
    let length = |v: f64| f.result(Q::Length, v);
    let mut out = Vec::new();
    for (solid, name, mesh) in on {
        let own = shapes.of(solid);
        let size = size_of(&mesh, solid);
        let mend = Some(Mend::Item(mesh.id));
        let across = match mesh.order {
            ElementOrder::Linear => 3.0,
            ElementOrder::Parabolic => 2.0,
        };
        // Asked for by itself, or finer in single places: it was thought of.
        let is_seen_to = mesh.detail.across.is_some() || !mesh.local_sizes.is_empty();
        let mut all = sheets.iter();
        let is_sheet = all.any(|s| s.as_ref().is_none_or(|s| *s == name));
        // Decision: the wall is looked for only where it could be told of. Between
        // the blades of a wheel that takes most of a minute.
        let wall = match is_seen_to || is_sheet {
            true => None,
            false => worked_out::smallest_wall(solid),
        };
        if let Some(wall) = wall.filter(|w| across * size > 1.001 * w) {
            out.push(Doubt {
                id: "thin_wall",
                weight: Weight::Look,
                text: tr(lang, "doubt_thin")
                    .replacen("{}", &name, 1)
                    .replacen("{}", &length(wall), 1)
                    .replacen("{}", &length(size), 1),
                mend,
            });
        }
        let short = own.shortest.iter().filter(|s| s.1 < SHORT * size);
        let mut short: Vec<(usize, f64)> = short.copied().collect();
        short.sort_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(least) = short.first() {
            // Two faces at the same edge have the same length: by the name.
            let faces = short.iter().take(NAMED).map(|(face, l)| {
                let label = source.label(lang, solid.feature, &solid.faces[*face]);
                format!("{label} ({})", length(*l))
            });
            let mut faces: Vec<String> = faces.collect();
            if short.len() > NAMED {
                faces.push(format!("+ {}", short.len() - NAMED));
            }
            out.push(Doubt {
                id: "short_edges",
                weight: Weight::Look,
                text: tr(lang, "doubt_short")
                    .replacen("{}", &name, 1)
                    .replacen("{}", &length(least.1), 1)
                    .replacen("{}", &faces.join(", "), 1),
                mend,
            });
        }
    }
    out
}
