// SPDX-License-Identifier: AGPL-3.0-or-later
//! Datums of a part as constraint elements (docs/design/assembly.md "Planes,
//! axes and points of a part"): the part's reference planes, lines and points,
//! the axes and planes of its axis systems and of its origin. They are picked
//! in the product's tree, below the part's instance, and are found again by
//! their feature.

use crate::asm_constraint::Element;
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::naming::SubName;
use crate::reference::{frame_part, FramePart, PartGeometry, Resolved};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};

/// A plane, line, axis or point of a part that is no face, edge or
/// vertex: a reference element by its feature, or `part` of the axis system
/// `feature` (of the part's origin without one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Datum {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<FeatureId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<FramePart>,
}

impl Datum {
    pub fn feature(id: FeatureId) -> Datum {
        Datum {
            feature: Some(id),
            part: None,
        }
    }

    /// The part's origin with its axes, as a whole.
    pub fn origin() -> Datum {
        Datum {
            feature: None,
            part: None,
        }
    }

    pub fn axis_of(system: Option<FeatureId>, part: FramePart) -> Datum {
        Datum {
            feature: system,
            part: Some(part),
        }
    }
}

/// The stable name of a constraint's element in its part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ElementName {
    /// A face, edge or vertex, by its topological name (naming.rs).
    Topology(SubName),
    Datum {
        #[serde(rename = "Datum")]
        datum: Datum,
    },
}

impl From<SubName> for ElementName {
    fn from(name: SubName) -> ElementName {
        ElementName::Topology(name)
    }
}

impl From<Datum> for ElementName {
    fn from(datum: Datum) -> ElementName {
        ElementName::Datum { datum }
    }
}

/// The datums of the parts a product's view shows, each in the frame of
/// the product: the view part (`product::part_id`), the datum, what it is.
pub type Data = Vec<(u64, Datum, Element)>;

/// Adds the datums of part `doc`, updated to `build` and placed by `at`, as
/// those of view part `part`.
pub fn collect(doc: &Document, build: &Build, part: u64, at: &Transform, out: &mut Data) {
    let mut add = |datum, element: Element| out.push((part, datum, element.moved(at)));
    let world = [DVec3::X, DVec3::Y, DVec3::Z];
    let frame = |origin, [x, _, z]: [DVec3; 3]| Element::Frame { origin, x, z };
    add(Datum::origin(), frame(DVec3::ZERO, world));
    for p in FramePart::ALL {
        add(Datum::axis_of(None, p), of_part(DVec3::ZERO, world, p));
    }
    for f in &doc.state.features {
        if let FeatureKind::Plane(plane) = &f.kind {
            add(Datum::feature(f.id), of_plane(plane));
            continue;
        }
        if !f.kind.is_reference_element() {
            continue;
        }
        match build.resolved(f.id) {
            Some(Resolved::Point(p)) => add(Datum::feature(f.id), Element::Point(p)),
            Some(Resolved::Line { start, end }) => {
                if let Some(dir) = (end - start).try_normalize() {
                    let line = Element::Line { origin: start, dir };
                    add(Datum::feature(f.id), line);
                }
            }
            Some(Resolved::Plane(plane)) => add(Datum::feature(f.id), of_plane(&plane)),
            Some(Resolved::Frame { origin, x, y, z }) => {
                add(Datum::feature(f.id), frame(origin, [x, y, z]));
                for p in FramePart::ALL {
                    let datum = Datum::axis_of(Some(f.id), p);
                    add(datum, of_part(origin, [x, y, z], p));
                }
            }
            None => {}
        }
    }
}

fn of_plane(plane: &Plane) -> Element {
    Element::Plane {
        origin: plane.origin,
        normal: plane.normal(),
    }
}

fn of_part(origin: DVec3, axes: [DVec3; 3], part: FramePart) -> Element {
    match frame_part(origin, axes, part) {
        PartGeometry::Point(p) => Element::Point(p),
        PartGeometry::Axis(origin, dir) => Element::Line { origin, dir },
        PartGeometry::Plane(plane) => of_plane(&plane),
    }
}

/// The datums feature `id` of part `doc` offers in the product's tree,
/// with the i18n keys of their rows: the element itself, or for an axis
/// system its axes and planes. Empty for a feature that is none.
pub fn rows_of(doc: &Document, id: FeatureId) -> Vec<(Datum, Option<&'static str>)> {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::AxisSystem(_)) => std::iter::once((Datum::feature(id), None))
            .chain(
                FramePart::TREE
                    .iter()
                    .map(|p| (Datum::axis_of(Some(id), *p), Some(p.name_key()))),
            )
            .collect(),
        Some(FeatureKind::Plane(_)) => vec![(Datum::feature(id), None)],
        Some(kind) if kind.is_reference_element() => vec![(Datum::feature(id), None)],
        _ => Vec::new(),
    }
}
