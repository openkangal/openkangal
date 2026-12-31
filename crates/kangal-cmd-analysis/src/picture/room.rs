// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of a flow in a picture (docs/design/flow-case.md, "Pictures"):
//! the plane that cuts it open with a value on it, arrows of the way the
//! fluid goes there, and the lines it follows.

use super::arrows::arrow;
use super::colours::Scale;
use super::own;
use super::scene::Scene;
use super::surface::Surface;
use super::Solved;
use crate::analysis::{CutAt, Picture, Shown};
use crate::analysis_fields::Step;
use glam::DVec3;
use kangal_analysis::flow::{RoomGrid, RoomLine, RoomPoint};
use kangal_field::streak;

/// A room that is larger than the bodies by this part of their size lies
/// around them.
const AROUND: f64 = 0.3;
/// Places with an arrow along the longer side of the plane.
const ARROWS: f64 = 32.0;
/// The longest arrow, in the distance between two of them.
const LONGEST: f64 = 1.6;
/// Slower than this part of the fastest there is no arrow.
const SLOW: f64 = 0.02;
/// Half the width of a line, in the size of the room.
const WIDE: f64 = 0.0015;

/// The value of `shown` at a place of the room; `None`: it is known on the
/// walls only.
fn value(shown: Shown, room: &RoomGrid) -> Option<fn(&RoomPoint) -> f64> {
    match shown {
        Shown::Speed => Some(RoomPoint::speed),
        Shown::FlowPressure => Some(|p| p.pressure),
        Shown::Mach if !room.mach.is_empty() => Some(|p| p.mach),
        Shown::Share if !room.share.is_empty() => Some(|p| p.share),
        Shown::Unburnt if !room.unburnt.is_empty() => Some(|p| p.unburnt),
        Shown::Age if !room.age.is_empty() => Some(|p| p.age),
        Shown::Felt if !room.felt.is_empty() => Some(|p| p.felt),
        Shown::Gas(i)
            if room
                .gases
                .get(usize::from(i))
                .is_some_and(|g| !g.is_empty()) =>
        {
            Some(match i {
                0 => |p| p.gases[0],
                1 => |p| p.gases[1],
                _ => |p| p.gases[2],
            })
        }
        Shown::Temperature if !room.temperature.is_empty() => Some(|p| p.temperature),
        _ => None,
    }
}

fn room(solved: &Solved, step: usize) -> Option<&RoomGrid> {
    solved.fields.steps.get(step)?.room.as_deref()
}

/// The part of a plane that reaches over a room: a corner of it, its two
/// directions, so that they and what the plane is square to turn right, and
/// how far it goes along each.
struct Sheet {
    corner: DVec3,
    along: [DVec3; 2],
    wide: [f64; 2],
    normal: DVec3,
}

fn sheet_of(room: &RoomGrid, cut: CutAt) -> Sheet {
    let (low, high) = room.bounds();
    let (low, high) = (DVec3::from(low), DVec3::from(high));
    let normal = cut.direction();
    if cut.normal.is_none() {
        // Along the lines of the grid, so that its own points are met.
        let axis = usize::from(cut.axis.min(2));
        let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
        let mut corner = low;
        corner[axis] = cut.at;
        return Sheet {
            corner,
            along: [DVec3::AXES[u], DVec3::AXES[v]],
            wide: [(high - low)[u], (high - low)[v]],
            normal,
        };
    }
    let u = normal.any_orthonormal_vector();
    let along = [u, normal.cross(u)];
    // What the eight corners of the room span on the plane.
    let corner = |i: u32| {
        let side = |k: u32, a: f64, b: f64| if i >> k & 1 == 0 { a } else { b };
        DVec3::new(
            side(0, low.x, high.x),
            side(1, low.y, high.y),
            side(2, low.z, high.z),
        )
    };
    let span = along.map(|d| {
        let all = (0..8).map(|i| corner(i).dot(d));
        all.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
            [lo.min(v), hi.max(v)]
        })
    });
    Sheet {
        corner: normal * cut.at + along[0] * span[0][0] + along[1] * span[1][0],
        along,
        wide: span.map(|[lo, hi]| hi - lo),
        normal,
    }
}

/// Does the fluid lie inside the bodies, hidden by them?
pub(super) fn is_inside(solved: &Solved, step: usize) -> bool {
    room(solved, step).is_some_and(|room| !lies_around(solved, room))
}

fn lies_around(solved: &Solved, room: &RoomGrid) -> bool {
    let (low, high) = room.bounds();
    let (first, last) = solved.fields.skin.bounds();
    let size = (last - first).max_element();
    (0..3).any(|k| high[k] - low[k] > (last - first)[k] + 2.0 * AROUND * size)
}

/// Where a room is cut when nobody says it: across its shortest side, where
/// the most fluid is; around bodies through their middle.
pub(super) fn usual_cut(solved: &Solved, step: usize) -> Option<CutAt> {
    let room = room(solved, step)?;
    let (low, high) = room.bounds();
    let long = |k: usize| high[k] - low[k];
    let axis = (0..3).fold(0, |best, k| if long(k) < long(best) { k } else { best });
    let (first, last) = solved.fields.skin.bounds();
    let middle = 0.5 * (first + last)[axis];
    if lies_around(solved, room) {
        return Some(CutAt {
            axis: axis as u8,
            at: middle,
            far: false,
            normal: None,
        });
    }
    let mut fluid = vec![0_usize; room.count[axis] as usize];
    for (i, depth) in room.depth.iter().enumerate() {
        if *depth > 0.0 {
            fluid[numbers(room, i)[axis] as usize] += 1;
        }
    }
    let at = |layer: usize| room.origin[axis] + room.step * layer as f64;
    let most = *fluid.iter().max()?;
    // Of those that are alike the one nearest to the middle.
    let alike = (0..fluid.len()).filter(|k| fluid[*k] as f64 >= 0.98 * most as f64);
    let far = |k: &usize| (at(*k) - middle).abs();
    let best = alike.min_by(|a, b| far(a).total_cmp(&far(b)))?;
    Some(CutAt {
        axis: axis as u8,
        at: at(best),
        far: false,
        normal: None,
    })
}

/// The numbers along x, y and z of point `i`.
fn numbers(room: &RoomGrid, i: usize) -> [u32; 3] {
    let [nx, ny, _] = room.count.map(|n| n as usize);
    [i % nx, i / nx % ny, i / (nx * ny)].map(|n| n as u32)
}

/// The fluid on the plane of `cut` with what `picture` shows, seen from the
/// side that is taken away.
pub(super) fn section(solved: &Solved, picture: &Picture, cut: CutAt) -> Option<Surface> {
    let step = solved.fields.steps.get(picture.step)?;
    let room = step.room.as_deref()?;
    if picture.shown == Shown::Own {
        let formula = picture.own.as_ref()?;
        return on_plane(room, cut, &|all| own::in_room(solved, step, formula, all));
    }
    let of = value(picture.shown, room)?;
    on_plane(room, cut, &|all| {
        Some(all.iter().map(|p| of(&p.1)).collect())
    })
}

/// The speed through the plane of `cut`, along the direction it is square to,
/// at the same points as those of [`section`].
pub(super) fn speed_through(room: &RoomGrid, cut: CutAt) -> Option<Surface> {
    let along = cut.direction();
    let of = |p: &([f64; 3], RoomPoint)| DVec3::from(p.1.velocity).dot(along);
    on_plane(room, cut, &|all| Some(all.iter().map(of).collect()))
}

/// Places in a room with what is known there.
type Places<'a> = &'a [([f64; 3], RoomPoint)];

/// The fluid on the plane of `cut` with the values `of` gives at the places it
/// is handed.
fn on_plane(
    room: &RoomGrid,
    cut: CutAt,
    of: &dyn Fn(Places) -> Option<Vec<f64>>,
) -> Option<Surface> {
    let sheet = sheet_of(room, cut);
    let [u, v] = sheet.along;
    // A step that is met but for a rounding is met.
    let count = sheet
        .wide
        .map(|w| (w / room.step - 1e-6).ceil().max(0.0) as u32 + 1);
    let outside = RoomPoint {
        depth: -room.step,
        ..RoomPoint::default()
    };
    let mut places = Vec::new();
    let mut met = false;
    for j in 0..count[1] {
        for i in 0..count[0] {
            let on = u * (room.step * f64::from(i)) + v * (room.step * f64::from(j));
            let p = (sheet.corner + on).to_array();
            let here = room.at(p);
            met |= here.is_some();
            places.push((p, here.unwrap_or(outside)));
        }
    }
    if !met {
        return None;
    }
    let mut out = Surface {
        at: places.iter().map(|p| p.0.into()).collect(),
        moves: vec![DVec3::ZERO; places.len()],
        values: of(&places)?,
        triangles: Vec::new(),
    };
    let fluid: Vec<bool> = places.iter().map(|p| p.1.fluid > 0.0).collect();
    let depth: Vec<f64> = places.iter().map(|p| p.1.depth).collect();
    carry_on(&mut out.values, &fluid, count);
    for j in 0..count[1].saturating_sub(1) {
        for i in 0..count[0].saturating_sub(1) {
            let n = i + count[0] * j;
            let [a, b, c, d] = [n, n + 1, n + 1 + count[0], n + count[0]];
            for t in [[a, b, c], [a, c, d]] {
                out.triangles.push(match cut.far {
                    false => t,
                    true => [t[0], t[2], t[1]],
                });
            }
        }
    }
    Some(out.where_positive(&depth))
}

/// Gives points beside the fluid the mean of those in it round them, so that the colours up to
/// the wall are those of the fluid and do not run to nothing.
fn carry_on(values: &mut [f64], fluid: &[bool], [wide, high]: [u32; 2]) {
    let [wide, high] = [wide as usize, high as usize];
    for n in (0..values.len()).filter(|n| !fluid[*n]) {
        let (i, j) = (n % wide, n / wide);
        let near = (j.saturating_sub(1)..(j + 2).min(high))
            .flat_map(|j| (i.saturating_sub(1)..(i + 2).min(wide)).map(move |i| i + wide * j));
        let (sum, count) = near
            .filter(|k| fluid[*k])
            .fold((0.0, 0.0), |(s, c), k| (s + values[k], c + 1.0));
        if count > 0.0 {
            values[n] = sum / count;
        }
    }
}

/// Arrows on the plane of `cut`.
pub(super) fn add_arrows(
    scene: &mut Scene,
    solved: &Solved,
    step: usize,
    cut: CutAt,
    ink: [u8; 3],
) {
    let Some(room) = room(solved, step) else {
        return;
    };
    let fastest = room.fastest();
    let sheet = sheet_of(room, cut);
    let apart = sheet.wide[0].max(sheet.wide[1]) / ARROWS;
    if fastest <= 0.0 || apart <= 0.0 {
        return;
    }
    // Just before the plane, else half of each lies in it.
    let off = sheet.normal * 0.05 * apart * if cut.far { -1.0 } else { 1.0 };
    let count = |k: usize| (sheet.wide[k] / apart).floor() as usize;
    for j in 0..=count(1) {
        for i in 0..=count(0) {
            let half = |n: usize| apart * (n as f64 + 0.5);
            let p = sheet.corner + sheet.along[0] * half(i) + sheet.along[1] * half(j);
            let Some(here) = room.at(p.to_array()).filter(|h| h.depth > 0.0) else {
                continue;
            };
            if here.speed() < SLOW * fastest {
                continue;
            }
            let along = DVec3::from(here.velocity) * (LONGEST * apart / fastest);
            let from = p - 0.5 * along + off;
            scene.add_solid(&arrow(from, along), DVec3::ZERO, ink);
        }
    }
}

/// `count` lines the fluid follows, spread over the room; in the colours of
/// `scale` where it is one of speeds.
pub(super) fn add_lines(
    scene: &mut Scene,
    solved: &Solved,
    step: usize,
    count: u32,
    scale: Option<&Scale>,
    ink: [u8; 3],
) {
    let Some(room) = room(solved, step) else {
        return;
    };
    let (low, high) = room.bounds();
    let wide = WIDE * DVec3::from(low).distance(DVec3::from(high));
    for start in starts(room, count as usize) {
        let line = room.line(start);
        let tube = tube(&line, wide);
        match scale {
            Some(scale) => scene.paint(&tube, scale),
            None => scene.fill(&tube, ink),
        }
    }
}

/// What dye shows that has been let in at `count` places of the room since the
/// first moment kept, seen at `step`: between two moments the velocity changes
/// evenly.
pub(super) fn add_dye(
    scene: &mut Scene,
    solved: &Solved,
    step: usize,
    count: u32,
    scale: Option<&Scale>,
    ink: [u8; 3],
) {
    /// Grains set free one after the other, for one line.
    const GRAINS: usize = 200;
    let all = &solved.fields.steps[..=step.min(solved.fields.steps.len() - 1)];
    let moments: Vec<(f64, &RoomGrid)> = all
        .iter()
        .filter(|s| s.at != Step::OF_ALL)
        .filter_map(|s| Some((s.at, s.room.as_deref()?)))
        .collect();
    let (Some((from, _)), Some((now, room))) = (moments.first(), moments.last()) else {
        return;
    };
    // mm/s.
    let velocity = |p: [f64; 3], t: f64| {
        let after = moments
            .partition_point(|m| m.0 <= t)
            .clamp(1, moments.len() - 1);
        let ((t0, first), (t1, second)) = (moments[after - 1], moments[after]);
        let part = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
        let wet = |g: &RoomGrid| g.at(p).filter(|v| v.depth > 0.0).map(|v| v.velocity);
        let (a, b) = (wet(first)?, wet(second)?);
        Some([0, 1, 2].map(|k| 1e3 * (a[k] + (b[k] - a[k]) * part)))
    };
    if moments.len() < 2 || *now <= *from {
        return;
    }
    let fastest = moments
        .iter()
        .map(|m| m.1.fastest())
        .fold(0.0, kangal_field::larger);
    if fastest <= 0.0 {
        return;
    }
    // At most half a step of the grid at once.
    let longest = 0.5 * room.step / (1e3 * fastest);
    let (low, high) = room.bounds();
    let wide = WIDE * DVec3::from(low).distance(DVec3::from(high));
    for start in starts(room, count as usize) {
        let points = streak(&velocity, start, [*from, *now], GRAINS, longest);
        let speed = points
            .iter()
            .map(|p| room.at(*p).map_or(0.0, |v| v.speed()));
        let line = RoomLine {
            speed: speed.collect(),
            points,
        };
        let tube = tube(&line, wide);
        match scale {
            Some(scale) => scene.paint(&tube, scale),
            None => scene.fill(&tube, ink),
        }
    }
}

/// The ways the grains took.
pub(super) fn add_grains(scene: &mut Scene, solved: &Solved, step: usize, ink: [u8; 3]) {
    let Some(step) = solved.fields.steps.get(step) else {
        return;
    };
    let (low, high) = solved.fields.skin.bounds();
    for line in &step.grains {
        scene.fill(&tube(line, WIDE * low.distance(high)), ink);
    }
}

/// Places in the fluid, spread so that any number of them is even: each takes
/// the next step of a sequence that never repeats (Roberts 2018).
fn starts(room: &RoomGrid, count: usize) -> Vec<[f64; 3]> {
    /// The root of x⁴ = x + 1.
    const G: f64 = 1.220_744_084_605_759_5;
    let (low, high) = room.bounds();
    let steps = [1.0 / G, 1.0 / (G * G), 1.0 / (G * G * G)];
    let place = |n: usize| {
        [0, 1, 2].map(|k| low[k] + (high[k] - low[k]) * (0.5 + steps[k] * n as f64).fract())
    };
    let moves = SLOW * room.fastest();
    let inside = |p: &[f64; 3]| {
        let here = room.at(*p);
        here.is_some_and(|h| h.depth > 0.5 * room.step && h.speed() > moves)
    };
    // Narrow passages are met rarely, so many are tried.
    let tried = (400 * count).min(200_000);
    (0..tried).map(place).filter(inside).take(count).collect()
}

/// `line` as a thin tube of three sides; its values are the speeds.
fn tube(line: &RoomLine, wide: f64) -> Surface {
    let mut out = Surface::default();
    let last = line.points.len().saturating_sub(1);
    let each = 3;
    let kept: Vec<usize> = (0..=last).filter(|i| i % each == 0 || *i == last).collect();
    if line.points.len() < 2 || kept.len() < 2 {
        return out;
    }
    let at = |i: usize| DVec3::from(line.points[i]);
    for (n, i) in kept.iter().enumerate() {
        let before = kept[n.saturating_sub(1)];
        let after = kept[(n + 1).min(kept.len() - 1)];
        let along = (at(after) - at(before)).normalize_or(DVec3::X);
        // The same sides all the way, as long as the line does not turn far.
        let u = DVec3::new(0.31, 0.53, 0.79).reject_from_normalized(along);
        let u = u
            .try_normalize()
            .unwrap_or_else(|| along.any_orthonormal_vector());
        let v = along.cross(u);
        for k in 0..3 {
            let (s, c) = (f64::from(k) * std::f64::consts::TAU / 3.0).sin_cos();
            out.at.push(at(*i) + wide * (c * u + s * v));
            out.moves.push(DVec3::ZERO);
            out.values.push(line.speed[*i]);
        }
        if n == 0 {
            continue;
        }
        let ring = 3 * (n as u32 - 1);
        for k in 0..3 {
            let m = (k + 1) % 3;
            let [a, b, c, d] = [ring + k, ring + m, ring + 3 + m, ring + 3 + k];
            out.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    out
}

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;
