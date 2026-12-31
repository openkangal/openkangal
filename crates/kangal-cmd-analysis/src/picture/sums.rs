// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the value of a picture adds up to: over the plane that cuts it open
//! and over the bodies shown, by area, by what flows and by volume
//! (docs/design/looking-inside.md).

use super::room::{section, speed_through};
use super::{cut_of, values_of, Solved};
use crate::analysis::{CutAt, Picture};
use kangal_analysis::{over_body, over_section, Summed};
use kangal_field::RoomGrid;
use kangal_post::Through;

/// mm² in m².
const MM2: f64 = 1e-6;

/// What flows through the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flowing {
    /// m³/s, towards what is taken away.
    pub(crate) volume: f64,
    /// The mean by what flows; why there is none.
    pub(crate) mean: Result<f64, &'static str>,
}

/// The sums of a picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sums {
    /// On the plane.
    pub(crate) on_plane: Option<Summed>,
    pub(crate) flowing: Option<Flowing>,
    /// In the bodies shown.
    pub(crate) inside: Option<Summed>,
    /// Of that what lies beyond the limit of the picture.
    pub(crate) beyond: Option<Summed>,
}

/// `None` where the picture shows no value; parts of it are missing without
/// the mesh.
pub(crate) fn sums(solved: &Solved, picture: &Picture) -> Option<Sums> {
    let step = solved.fields.steps.get(picture.step)?;
    if let Some(room) = &step.room {
        // Of a flow the plane alone adds up.
        return in_flow(solved, picture, room, cut_of(solved, picture)?);
    }
    // Of the nodes: a mean over a volume asks for one value at a place.
    let mut whole = picture.clone();
    whole.each_element = false;
    let values = values_of(solved, &whole)?.on_nodes;
    let limit = picture.beyond.map(|b| (b.value, b.above));
    let mut out = Sums::default();
    let mut on_plane = Summed::default();
    let (mut inside, mut beyond) = (Summed::default(), Summed::default());
    for part in solved.parts.iter().filter(|p| p.is_among(&picture.bodies)) {
        let meshed = &part.inside.as_ref()?.meshed;
        let own = values.get(part.nodes[0]..part.nodes[1])?;
        if let Some([point, normal]) = picture.cut.map(|c| c.plane()) {
            if let Some(s) = over_section(meshed, point, normal, own).ok()? {
                on_plane.add(&s);
            }
        }
        inside.add(&over_body(meshed, own, None).ok()?);
        if limit.is_some() {
            beyond.add(&over_body(meshed, own, limit).ok()?);
        }
    }
    out.on_plane = (on_plane.size > 0.0).then_some(on_plane);
    out.inside = (inside.size > 0.0).then_some(inside);
    out.beyond = limit.map(|_| beyond);
    Some(out)
}

fn in_flow(solved: &Solved, picture: &Picture, room: &RoomGrid, cut: CutAt) -> Option<Sums> {
    // Both have the same triangles: they are cut by the depth alone.
    let speed = speed_through(room, cut)?;
    let value = section(solved, picture, cut).filter(|v| v.triangles == speed.triangles);
    let mut through = Through::default();
    let mut on_plane = Summed::default();
    for (i, t) in speed.triangles.iter().enumerate() {
        let [a, b, c] = t.map(|n| speed.at[n as usize]);
        let area = (b - a).cross(c - a).length() / 2.0;
        let goes = t.map(|n| speed.values[n as usize]);
        let own = value.as_ref().map_or([f64::NAN; 3], |v| {
            v.triangles[i].map(|n| v.values[n as usize])
        });
        // Where the value is not known, or on the walls alone, only what flows
        // counts.
        let known = own.iter().all(|v| v.is_finite());
        let own = if known { own } else { [0.0; 3] };
        through.add(area, goes, own);
        on_plane.size += area;
        if known {
            on_plane.known += area;
            on_plane.integral += area * own.iter().sum::<f64>() / 3.0;
            for v in own {
                on_plane.range = [on_plane.range[0].min(v), on_plane.range[1].max(v)];
            }
        }
    }
    let mean = if on_plane.mean().is_none() {
        Err("ana_mean_no_value")
    } else if !room.mach.is_empty() {
        // The density of the gas is not kept with the picture.
        Err("ana_mean_no_density")
    } else {
        through.by_flow().ok_or("ana_mean_back_and_forth")
    };
    Some(Sums {
        on_plane: (on_plane.size > 0.0).then_some(on_plane),
        flowing: (through.area > 0.0).then_some(Flowing {
            volume: MM2 * through.flow,
            mean,
        }),
        ..Sums::default()
    })
}
