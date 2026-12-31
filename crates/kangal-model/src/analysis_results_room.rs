// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a step has beside the values on its skin: of a flow the state of the
//! walls as other studies take it and the grid of the room, of a field that
//! loses power the heat it makes, by element or by place
//! (docs/format/kresults.md, section 4). They stand after all other arrays.
//! So do the ways through space of any kind of study.

use super::{put, word_of, Data};
use crate::analysis_fields::{Step, Way};
use glam::DVec3;
use kangal_analysis::electro::KeptLosses;
use kangal_analysis::flow::{RoomGrid, RoomLine, WallPiece, WallState};
use kangal_analysis::heat::PlacedHeat;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A list of the walls or the room: its name and how many numbers it has for
/// each piece or point.
#[derive(Clone, Serialize, Deserialize)]
struct List {
    name: String,
    components: usize,
}

#[derive(Serialize, Deserialize)]
pub(super) struct WallsHeader {
    pieces: usize,
    arrays: Vec<List>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct RoomHeader {
    /// mm.
    origin: [f64; 3],
    step: f64,
    count: [u32; 3],
    arrays: Vec<List>,
}

/// What a header says of both.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Beside {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    walls: Option<WallsHeader>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    room: Option<RoomHeader>,
    /// The points of each line of a grain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grains: Vec<u32>,
    /// The nodes and the elements that make heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    losses: Option<[usize; 2]>,
    /// The places where heat is made.
    #[serde(default, skip_serializing_if = "is_none")]
    placed_heat: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ways: Vec<WayHeader>,
}

#[derive(Serialize, Deserialize)]
struct WayHeader {
    points: u32,
    colour: [u8; 3],
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// Bytes of the corners and the body of an element of the losses.
const OF_ELEMENT: usize = 20;

/// Numbers for each point of a line: its place and the speed there.
const ON_LINE: usize = 4;
/// Numbers for each place where heat is made: where it is, and W.
const ON_PLACE: usize = 4;

type Named = (&'static str, usize, Vec<f64>);

fn lists_of_walls(w: &WallState) -> Vec<Named> {
    let places = |of: fn(&WallPiece) -> [f64; 3]| w.pieces.iter().flat_map(of).collect();
    let mut out: Vec<Named> = vec![
        ("centre", 3, places(|p| p.centre)),
        ("area", 3, places(|p| p.area)),
        ("pressure", 1, w.pressure.clone()),
        ("shear", 3, w.shear.iter().flatten().copied().collect()),
        ("temperature", 1, w.temperature.clone()),
        ("flux", 1, w.flux.clone()),
        ("film", 1, w.film.clone()),
        ("around", 1, w.around.clone()),
    ];
    out.retain(|l| !l.2.is_empty());
    out
}

fn lists_of_room(g: &RoomGrid) -> Vec<Named> {
    let wide = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>();
    let mut out: Vec<Named> = vec![
        ("depth", 1, wide(&g.depth)),
        ("velocity", 3, wide(g.velocity.as_flattened())),
        ("pressure", 1, wide(&g.pressure)),
        ("temperature", 1, wide(&g.temperature)),
        ("share", 1, wide(&g.share)),
        ("mach", 1, wide(&g.mach)),
        ("unburnt", 1, wide(&g.unburnt)),
        ("age", 1, wide(&g.age)),
        ("felt", 1, wide(&g.felt)),
        ("gas_1", 1, wide(&g.gases[0])),
        ("gas_2", 1, wide(&g.gases[1])),
        ("gas_3", 1, wide(&g.gases[2])),
    ];
    out.retain(|l| !l.2.is_empty());
    out
}

fn named(lists: &[Named]) -> Vec<List> {
    let one = |l: &Named| List {
        name: l.0.to_owned(),
        components: l.1,
    };
    lists.iter().map(one).collect()
}

/// The points of a grid; `None`: more than there can be.
fn points(count: [u32; 3]) -> Option<usize> {
    let all = count.into_iter().map(|n| n as usize);
    all.reduce(|a, b| a.checked_mul(b).unwrap_or(usize::MAX))
        .filter(|n| *n < usize::MAX)
}

/// `width`: the bytes of a number.
fn bytes(lists: &[List], each: usize, width: usize) -> Option<usize> {
    let sum = lists
        .iter()
        .try_fold(0_usize, |sum, l| sum.checked_add(l.components))?;
    sum.checked_mul(each)?.checked_mul(width)
}

impl Beside {
    pub(super) fn of(step: &Step) -> Beside {
        Beside {
            walls: step.walls.as_ref().map(|w| WallsHeader {
                pieces: w.pieces.len(),
                arrays: named(&lists_of_walls(w)),
            }),
            room: step.room.as_ref().map(|g| RoomHeader {
                origin: g.origin,
                step: g.step,
                count: g.count,
                arrays: named(&lists_of_room(g)),
            }),
            grains: step.grains.iter().map(|l| l.points.len() as u32).collect(),
            losses: step.losses.as_ref().map(|l| [l.nodes.len(), l.tets.len()]),
            placed_heat: step.placed_heat.as_ref().map_or(0, |l| l.body.len()),
            ways: (step.ways.iter())
                .map(|w| WayHeader {
                    points: w.points.len() as u32,
                    colour: w.colour,
                })
                .collect(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.walls.is_none()
            && self.room.is_none()
            && self.grains.is_empty()
            && self.losses.is_none()
            && self.placed_heat == 0
            && self.ways.is_empty()
    }

    /// How long all are in the file; `None`: more than there can be.
    pub(super) fn size(&self, width: usize) -> Option<usize> {
        let walls = self.walls.as_ref().map_or(Some(0), |w| {
            bytes(&w.arrays, w.pieces, width)?.checked_add(w.pieces.checked_mul(8)?)
        })?;
        let room = self
            .room
            .as_ref()
            .map_or(Some(0), |r| bytes(&r.arrays, points(r.count)?, width))?;
        let points = self.grains.iter().map(|n| *n as usize).sum::<usize>();
        let [nodes, elements] = self.losses.unwrap_or_default();
        let losses = nodes
            .checked_mul(3 * width)?
            .checked_add(elements.checked_mul(OF_ELEMENT + width)?)?;
        let on_ways = self.ways.iter().map(|w| w.points as usize).sum::<usize>();
        walls
            .checked_add(room)?
            .checked_add(points.checked_mul(width * ON_LINE)?)?
            .checked_add(losses)?
            .checked_add(self.placed_heat.checked_mul(4 + width * ON_PLACE)?)?
            .checked_add(on_ways.checked_mul(width * 3)?)
    }

    /// Reads what the header says into `step`.
    pub(super) fn read(&self, data: &mut Data, step: &mut Step) -> Result<(), &'static str> {
        if let Some(w) = &self.walls {
            step.walls = Some(Arc::new(read_walls(w, data)?));
        }
        if let Some(r) = &self.room {
            step.room = Some(Arc::new(read_room(r, data)?));
        }
        let lines = self.grains.iter().map(|n| read_line(*n as usize, data));
        step.grains = lines.collect::<Result<_, _>>()?;
        if let Some(counts) = self.losses {
            step.losses = Some(Arc::new(read_losses(counts, data)?));
        }
        if self.placed_heat > 0 {
            step.placed_heat = Some(Arc::new(read_placed(self.placed_heat, data)?));
        }
        let ways = self.ways.iter().map(|w| {
            Ok(Way {
                points: data.vectors(w.points as usize)?,
                colour: w.colour,
            })
        });
        step.ways = ways.collect::<Result<_, &'static str>>()?;
        Ok(())
    }
}

/// Writes what `step` has beside its skin.
pub(super) fn write(out: &mut Vec<u8>, step: &Step, whole: bool) {
    if let Some(w) = &step.walls {
        for n in w.pieces.iter().flat_map(|p| [p.body, p.face]) {
            out.extend(n.to_le_bytes());
        }
        for (_, _, values) in lists_of_walls(w) {
            put(out, values.into_iter(), whole);
        }
    }
    for (_, _, values) in step.room.iter().flat_map(|g| lists_of_room(g)) {
        put(out, values.into_iter(), whole);
    }
    for l in &step.grains {
        let points = l.points.iter().zip(&l.speed);
        put(
            out,
            points.flat_map(|([x, y, z], s)| [*x, *y, *z, *s]),
            whole,
        );
    }
    if let Some(l) = &step.losses {
        write_losses(out, l, whole);
    }
    if let Some(l) = &step.placed_heat {
        for n in &l.body {
            out.extend(n.to_le_bytes());
        }
        let places = l.at.iter().zip(&l.heat);
        put(
            out,
            places.flat_map(|([x, y, z], w)| [*x, *y, *z, *w]),
            whole,
        );
    }
    for w in &step.ways {
        put(out, w.points.iter().flat_map(DVec3::to_array), whole);
    }
}

fn read_placed(count: usize, data: &mut Data) -> Result<PlacedHeat, &'static str> {
    let body = data.take(count, 4)?.chunks_exact(4).map(word_of).collect();
    let flat: Vec<f64> = data.floats(count, ON_PLACE)?.collect();
    let all = || flat.chunks_exact(ON_PLACE);
    let out = PlacedHeat {
        body,
        at: all().map(|c| [c[0], c[1], c[2]]).collect(),
        heat: all().map(|c| c[3]).collect(),
    };
    match out.is_sound() {
        true => Ok(out),
        false => Err("heat that is none"),
    }
}

/// The nodes, then the numbers of the corners and the body of each element,
/// then the heat of each.
fn write_losses(out: &mut Vec<u8>, l: &KeptLosses, whole: bool) {
    put(out, l.nodes.iter().flatten().copied(), whole);
    for (corners, body) in l.tets.iter().zip(&l.body) {
        for n in corners.iter().chain([body]) {
            out.extend(n.to_le_bytes());
        }
    }
    put(out, l.density.iter().copied(), whole);
}

fn read_losses([nodes, elements]: [usize; 2], data: &mut Data) -> Result<KeptLosses, &'static str> {
    let places: Vec<f64> = data.floats(nodes, 3)?.collect();
    let mut out = KeptLosses {
        nodes: threes(&places),
        ..KeptLosses::default()
    };
    for own in data.take(elements, OF_ELEMENT)?.chunks_exact(OF_ELEMENT) {
        let word = |i: usize| word_of(&own[4 * i..]);
        out.tets.push([word(0), word(1), word(2), word(3)]);
        out.body.push(word(4));
    }
    out.density = data.floats(elements, 1)?.collect();
    if !out.is_sound() {
        return Err("losses without their elements");
    }
    Ok(out)
}

fn read_line(points: usize, data: &mut Data) -> Result<RoomLine, &'static str> {
    let flat: Vec<f64> = data.floats(points, ON_LINE)?.collect();
    let all = || flat.chunks_exact(ON_LINE);
    Ok(RoomLine {
        points: all().map(|c| [c[0], c[1], c[2]]).collect(),
        speed: all().map(|c| c[3]).collect(),
    })
}

fn threes(flat: &[f64]) -> Vec<[f64; 3]> {
    flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn read_walls(h: &WallsHeader, data: &mut Data) -> Result<WallState, &'static str> {
    let whose: Vec<[u32; 2]> = (data.take(h.pieces, 8)?.chunks_exact(8))
        .map(|b| [word_of(b), word_of(&b[4..])])
        .collect();
    let mut out = WallState::default();
    let (mut centre, mut area) = (Vec::new(), Vec::new());
    for l in &h.arrays {
        let flat: Vec<f64> = data.floats(h.pieces, l.components)?.collect();
        match (l.name.as_str(), l.components) {
            ("centre", 3) => centre = threes(&flat),
            ("area", 3) => area = threes(&flat),
            ("shear", 3) => out.shear = threes(&flat),
            ("pressure", 1) => out.pressure = flat,
            ("temperature", 1) => out.temperature = flat,
            ("flux", 1) => out.flux = flat,
            ("film", 1) => out.film = flat,
            ("around", 1) => out.around = flat,
            _ => {}
        }
    }
    if centre.len() != h.pieces || area.len() != h.pieces {
        return Err("walls without their places");
    }
    let places = whose.into_iter().zip(centre).zip(area);
    out.pieces = places
        .map(|(([body, face], centre), area)| WallPiece {
            body,
            face,
            centre,
            area,
        })
        .collect();
    if !out.is_sound() {
        return Err("values at the walls that are none");
    }
    Ok(out)
}

fn read_room(h: &RoomHeader, data: &mut Data) -> Result<RoomGrid, &'static str> {
    let each = points(h.count).ok_or("too short")?;
    let mut out = RoomGrid {
        origin: h.origin,
        step: h.step,
        count: h.count,
        ..RoomGrid::default()
    };
    for l in &h.arrays {
        let flat = data.floats(each, l.components)?.map(|v| v as f32);
        match (l.name.as_str(), l.components) {
            ("depth", 1) => out.depth = flat.collect(),
            ("pressure", 1) => out.pressure = flat.collect(),
            ("temperature", 1) => out.temperature = flat.collect(),
            ("share", 1) => out.share = flat.collect(),
            ("mach", 1) => out.mach = flat.collect(),
            ("unburnt", 1) => out.unburnt = flat.collect(),
            ("age", 1) => out.age = flat.collect(),
            ("felt", 1) => out.felt = flat.collect(),
            ("gas_1", 1) => out.gases[0] = flat.collect(),
            ("gas_2", 1) => out.gases[1] = flat.collect(),
            ("gas_3", 1) => out.gases[2] = flat.collect(),
            ("velocity", 3) => {
                let flat: Vec<f32> = flat.collect();
                let threes = flat.chunks_exact(3);
                out.velocity = threes.map(|c| [c[0], c[1], c[2]]).collect();
            }
            _ => {}
        }
    }
    if !out.is_sound() {
        return Err("a room without its values");
    }
    Ok(out)
}

#[cfg(test)]
#[path = "analysis_results_room_tests.rs"]
mod tests;
