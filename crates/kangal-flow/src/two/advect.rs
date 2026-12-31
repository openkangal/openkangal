// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of the liquid passes each face in a step: the part of the fluid that leaves a cell
//! that lies behind the plane in it. Where that would take more than there is, or fill a
//! cell beyond all, as much of it is taken back as is needed (Zalesak 1979). What one cell
//! loses the next one gets, so the volume is kept to rounding.

use super::boxes::{Across, Boxes};
use super::front::Plane;
use super::plane::part_behind;
use crate::parallel;
use crate::scheme::Cells;
use glam::DVec3;

/// The liquid through faces and boundary in a step, m³, and the share it leaves in the cells.
pub(super) struct Passed {
    pub faces: Vec<f64>,
    pub bounds: Vec<f64>,
    pub share: Vec<f64>,
}

pub(super) struct Flows<'a> {
    /// m³/s from the first cell to the second.
    pub faces: &'a [f64],
    /// m³/s out of the room.
    pub bounds: &'a [f64],
    /// Share of liquid in what enters, by piece of the boundary.
    pub enters: &'a [f64],
}

/// The part of liquid in what a cell sends through a face: `to`: from its middle to that of
/// the face; `deep`: how thick the layer is that passes.
fn sent(
    share: f64,
    plane: Option<&Plane>,
    across: &Across,
    to: DVec3,
    out: DVec3,
    deep: f64,
) -> f64 {
    let Some(p) = plane.filter(|_| deep > 0.0) else {
        return share;
    };
    let (normal, size) = across.turned(p.normal, deep);
    part_behind(normal, size, -p.before(to - out * (0.5 * deep)))
}

pub(super) fn advect(
    cells: &Cells,
    boxes: &Boxes,
    share: &[f64],
    planes: &[Option<Plane>],
    flows: &Flows,
    step: f64,
) -> Passed {
    let faces = cells.faces.len();
    // The share of the cell the fluid comes from, and what the plane says beyond it.
    let both: Vec<[f64; 2]> = parallel::collect(faces, 60, |f| {
        let (face, across) = (&cells.faces[f], &boxes.face[f]);
        let volume = flows.faces[f] * step;
        let deep = volume.abs() / cells.face[f].size;
        let (from, to, out) = match volume >= 0.0 {
            true => (face.from as usize, face.start, across.unit),
            false => (face.to as usize, face.end, -across.unit),
        };
        let part = sent(share[from], planes[from].as_ref(), across, to, out, deep);
        [volume * share[from], volume * (part - share[from])]
    });
    let bounds: Vec<f64> = parallel::collect(cells.bounds.len(), 60, |k| {
        let (b, across) = (&cells.bounds[k], &boxes.bound[k]);
        let volume = flows.bounds[k] * step;
        if volume <= 0.0 {
            return volume * flows.enters[k];
        }
        let c = b.cell as usize;
        let deep = volume / cells.bound[k].size;
        // No more than it has left after the faces took theirs: seen below.
        volume
            * sent(
                share[c],
                planes[c].as_ref(),
                across,
                b.offset,
                across.unit,
                deep,
            )
    });
    let mut plain = parallel::collect(cells.count(), 60, |c| {
        let sum: f64 = (cells.skin.faces(c))
            .map(|(f, second)| if second { -both[f][0] } else { both[f][0] })
            .sum();
        share[c] - sum / cells.volume[c]
    });
    // At the boundary there is no second cell to answer to.
    let mut bounds = bounds;
    for (k, b) in cells.bounds.iter().enumerate() {
        let c = b.cell as usize;
        if bounds[k] > 0.0 {
            let volume = flows.bounds[k] * step;
            let least = (volume - (1.0 - plain[c]).max(0.0) * cells.volume[c]).max(0.0);
            let most = plain[c].max(0.0) * cells.volume[c];
            bounds[k] = bounds[k].max(least.min(most)).min(most);
        }
        plain[c] -= bounds[k] / cells.volume[c];
    }
    // By cell: which part of what comes in beyond its share, and goes out, it can bear.
    let bears: Vec<[f64; 2]> = parallel::collect(cells.count(), 80, |c| {
        let (mut comes, mut goes) = (0.0, 0.0);
        for (f, second) in cells.skin.faces(c) {
            let more = if second { both[f][1] } else { -both[f][1] };
            if more > 0.0 {
                comes += more;
            } else {
                goes -= more;
            }
        }
        let part = |room: f64, asked: f64| match asked > 0.0 {
            true => (room.max(0.0) * cells.volume[c] / asked).min(1.0),
            false => 1.0,
        };
        [part(1.0 - plain[c], comes), part(plain[c], goes)]
    });
    let passed: Vec<f64> = parallel::collect(faces, 10, |f| {
        let (a, b) = (cells.faces[f].from as usize, cells.faces[f].to as usize);
        let [low, more] = both[f];
        let (gets, gives) = if more > 0.0 { (b, a) } else { (a, b) };
        low + more * bears[gets][0].min(bears[gives][1])
    });
    let after = parallel::collect(cells.count(), 60, |c| {
        let sum: f64 = (cells.skin.faces(c))
            .map(|(f, second)| match second {
                true => low_of(&both, &passed, f),
                false => -low_of(&both, &passed, f),
            })
            .sum();
        plain[c] + sum / cells.volume[c]
    });
    Passed {
        faces: passed,
        bounds,
        share: after,
    }
}

/// What passes a face beyond the share of the cell it comes from.
fn low_of(both: &[[f64; 2]], passed: &[f64], f: usize) -> f64 {
    passed[f] - both[f][0]
}
