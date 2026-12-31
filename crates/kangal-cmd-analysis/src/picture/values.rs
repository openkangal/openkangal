// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value a picture shows at each node, and with values of single
//! elements at each corner of each triangle.

use super::Solved;
use crate::analysis::{Shown, SystemAxes};
use crate::analysis_fields::{Quantity, Step};
use crate::analysis_reference::ReferenceGeometry;
use crate::analysis_sensors::safety;
use crate::units::Quantity as Q;
use glam::{DMat3, DVec3};
use kangal_analysis::flow::RoomGrid;
use kangal_analysis::Axes;
use std::sync::Arc;

/// Above this the safety factor does not matter.
pub(crate) const SAFE: f64 = 10.0;

/// The directions of components at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Frame {
    /// X, Y and Z of the part.
    Part,
    Turned(DMat3),
    /// Radial, tangential and axial about a line.
    Around {
        point: DVec3,
        direction: DVec3,
    },
}

impl From<Axes> for Frame {
    fn from(axes: Axes) -> Frame {
        match axes {
            Axes::Part => Frame::Part,
            Axes::Turned([x, y, z]) => Frame::Turned(DMat3::from_cols(x, y, z)),
            Axes::Around { point, direction } => Frame::Around { point, direction },
        }
    }
}

impl Frame {
    /// The axes `s` says; those of the part when its axis system is gone.
    pub(super) fn of_system(s: SystemAxes, all: &ReferenceGeometry) -> Frame {
        let own = s.system.and_then(|id| all.system(id));
        if s.system.is_some() && own.is_none() {
            return Frame::Part;
        }
        let (origin, axes) = own.map_or((DVec3::ZERO, DVec3::AXES), |o| (o.origin, o.axes));
        match s.about {
            Some(axis) => Frame::Around {
                point: origin,
                direction: axes[usize::from(axis.min(2))],
            },
            None => Frame::Turned(DMat3::from_cols(axes[0], axes[1], axes[2])),
        }
    }

    /// The three directions at `p`, as columns.
    pub(crate) fn at(&self, p: DVec3) -> DMat3 {
        match *self {
            Frame::Part => DMat3::IDENTITY,
            Frame::Turned(m) => m,
            Frame::Around { point, direction } => {
                let axial = direction.normalize_or(DVec3::Z);
                let off = (p - point).reject_from_normalized(axial);
                // On the axis no direction is radial: any one will do.
                let radial = off.try_normalize();
                let radial = radial.unwrap_or_else(|| axial.any_orthonormal_vector());
                DMat3::from_cols(radial, axial.cross(radial), axial)
            }
        }
    }
}

/// The components of a stress: xx, yy, zz, yz, xz, xy.
const PLACES: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)];

fn component(s: &[f64; 6], i: usize, frame: &DMat3) -> f64 {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let tensor = DMat3::from_cols(
        DVec3::new(xx, xy, xz),
        DVec3::new(xy, yy, yz),
        DVec3::new(xz, yz, zz),
    );
    let (row, column) = PLACES[i.min(5)];
    frame.col(row).dot(tensor * frame.col(column))
}

/// What a picture shows, in the units of the document.
#[derive(Clone, Debug)]
pub(crate) struct Values {
    /// On every node, averaged over the elements that meet there.
    pub(crate) on_nodes: Vec<f64>,
    /// At the corners of every triangle of the skin, of its own element.
    pub(crate) corners: Option<Vec<[f64; 3]>>,
    pub(crate) what: Q,
    /// It is never negative.
    pub(crate) is_size: bool,
    /// The small values are the ones to look at (a safety factor).
    pub(crate) small_is_bad: bool,
}

/// The value of `shown` for the stress `s`, components along `frame`.
pub(crate) fn of_stress(shown: Shown, yields: f64, s: &[f64; 6], frame: &DMat3) -> f64 {
    match shown {
        Shown::Stress(i) => component(s, i.into(), frame),
        Shown::Safety => factor(yields, Quantity::VonMises.of_stress(s).unwrap_or(0.0)),
        shown => {
            let quantity = shown.quantity();
            quantity.and_then(|q| q.of_stress(s)).unwrap_or(0.0)
        }
    }
}

/// The safety factor, no higher than [`SAFE`].
fn factor(yields: f64, von_mises: f64) -> f64 {
    safety(yields, von_mises).map_or(SAFE, |f| f.min(SAFE))
}

/// Has `step` values of `shown`? Shapes, for one, have no stresses.
pub(crate) fn has_values(step: &Step, shown: Shown) -> bool {
    let own = shown.quantity().and_then(|q| step.values(q));
    own.is_some_and(|v| !v.is_empty())
}

/// The values of `shown` in `step`, components along `frame`; with
/// `each_element` also those of the elements alone, while the mesh is at
/// hand. `None`: the step has none, or the material no strength.
pub(crate) fn values(
    solved: &Solved,
    step: &Step,
    shown: Shown,
    frame: &Frame,
    each_element: bool,
) -> Option<Values> {
    let yields = solved.yields();
    let by_place = !step.reserve.is_empty();
    if shown == Shown::Safety && yields <= 0.0 && !by_place {
        return None;
    }
    let nodes = &solved.fields.skin.nodes;
    let on_nodes: Vec<f64> = match shown {
        // The fluid stands still on its walls.
        Shown::Speed => vec![0.0; step.room.as_ref().map_or(0, |_| nodes.len())],
        // Known in the room alone.
        Shown::Share | Shown::Mach | Shown::Unburnt | Shown::Gas(_) | Shown::Age | Shown::Felt => {
            let has = |r: &&Arc<RoomGrid>| match shown {
                Shown::Share => !r.share.is_empty(),
                Shown::Unburnt => !r.unburnt.is_empty(),
                Shown::Age => !r.age.is_empty(),
                Shown::Felt => !r.felt.is_empty(),
                Shown::Gas(i) => r.gases.get(usize::from(i)).is_some_and(|g| !g.is_empty()),
                _ => !r.mach.is_empty(),
            };
            let known = step.room.as_ref().filter(has);
            vec![0.0; known.map_or(0, |_| nodes.len())]
        }
        Shown::Safety if by_place => step.reserve.iter().map(|f| f.min(SAFE)).collect(),
        Shown::Safety => {
            let own = step.von_mises.iter().zip(solved.strengths());
            own.map(|(s, yields)| factor(yields, *s)).collect()
        }
        Shown::Stress(i) if *frame != Frame::Part => {
            let of = |(s, p): (&[f64; 6], &DVec3)| component(s, i.into(), &frame.at(*p));
            step.stress.iter().zip(nodes).map(of).collect()
        }
        Shown::Along(i) if *frame != Frame::Part => {
            let of = |(d, p): (&DVec3, &DVec3)| frame.at(*p).col(i.min(2).into()).dot(*d);
            step.displacement.iter().zip(nodes).map(of).collect()
        }
        shown => step.values(shown.quantity()?)?,
    };
    if on_nodes.is_empty() {
        return None;
    }
    let corners = if each_element && shown.of_stress() {
        let triangles = &solved.fields.skin.triangles;
        solved.corner_stress(step).map(|all| {
            let of = |(stress, t): (&[[f64; 6]; 3], &[u32; 3])| {
                [0, 1, 2]
                    .map(|k| of_stress(shown, yields, &stress[k], &frame.at(nodes[t[k] as usize])))
            };
            all.iter().zip(triangles).map(of).collect()
        })
    } else {
        None
    };
    Some(Values {
        on_nodes,
        corners,
        what: shown.quantity().map_or(Q::Real, |q| q.measures(step)),
        is_size: shown == Shown::Safety
            || shown.is_of_room()
            || shown.quantity().is_some_and(|q| q.is_size()),
        small_is_bad: match shown {
            Shown::Form(f) => f.0.small_is_bad,
            shown => matches!(shown, Shown::Safety | Shown::Life | Shown::FatigueSafety),
        },
    })
}
