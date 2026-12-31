// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that shine beside a flow: what each piece of them is to light, what the patches see
//! of each other, the sun on them, and what is said of it (docs/design/flow-shine.md).

mod views;

use super::case::{Does, FlowCase, FluidPlace, Shines, SunOn};
use super::compute::FlowRoom;
use super::{KELVIN, PER_MM};
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Flow, Patches, Piece, Place, Shine, ShineBy};
use kangal_heat::Shadows;
use std::collections::BTreeMap;
use std::sync::Arc;
use views::Views;

/// Light that dies within this part of the size of the room goes too short a way for the
/// equation of a gas; within so many times the other way round it is nearly clear.
const CLEAR: f64 = 0.1;
const THICK: f64 = 100.0;
/// The equation errs by up to 15 % below this.
const FAIR: f64 = 3.0;
/// More of the views missed than this is told, and more than that refused.
const MISSED: f64 = 0.02;
const LEAKS: f64 = 0.15;

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.to_owned())
}

fn told_of(case: &FlowCase) -> Option<Shines> {
    case.warmth.heating().and_then(|h| h.shines)
}

/// Refuses what walls that shine do not go with.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let Some(own) = told_of(case) else {
        let says = |d: &Does| matches!(d, Does::Shines { .. });
        return match case.walls.iter().any(|w| says(&w.does)) {
            true => Err(refused(
                "a Shining Wall counts only where walls shine: switch that on in the study",
            )),
            false => Ok(()),
        };
    };
    if case.gas.is_some() {
        return Err(refused(
            "walls that shine are computed beside a gas that is not pressed together: switch one \
             of the two off",
        ));
    }
    if case.fire.is_some() {
        return Err(refused(
            "a flame has its own light: switch that on there, and that walls shine off",
        ));
    }
    if case.cells.section.is_some() {
        return Err(refused(
            "what walls see of each other is found for whole bodies, not for a section: compute \
             the flow in space",
        ));
    }
    let part = |v: f64| (0.0..=1.0).contains(&v);
    let takes = |d: &Does| match d {
        Does::Shines { gives, takes } => part(*gives) && takes.is_none_or(part),
        _ => true,
    };
    let sun = own.sun.is_none_or(|s| {
        let good = [s.beam, s.sky, s.ground].iter().all(|v| *v >= 0.0);
        good && part(s.taken) && s.towards.length() > 0.0 && s.up.length() > 0.0
    });
    if !(part(own.walls) && own.swallows >= 0.0 && sun)
        || !own.swallows.is_finite()
        || own.around.is_some_and(|t| t <= -KELVIN)
        || !case.walls.iter().all(|w| takes(&w.does))
    {
        return Err(AnalysisError::BadInput("what the walls shine"));
    }
    if own.swallows > 0.0 {
        if own.sun.is_some() {
            return Err(refused(
                "the sun is followed through clear air only: let the fluid swallow no light, or \
                 switch the sun off",
            ));
        }
        if !case.matter.others.is_empty() {
            return Err(refused(
                "with several fluids it is not told which of them swallows light: let it be clear, \
                 or compute each fluid by itself",
            ));
        }
    }
    Ok(())
}

/// What walls send out and take up of each other's light, and of the sun's.
struct Skin {
    walls: BTreeMap<u32, [f64; 2]>,
    usual: [f64; 2],
}

impl Skin {
    fn of(room: &FlowRoom, own: &Shines) -> Skin {
        let usual = [own.walls, own.sun.map_or(0.0, |s| s.taken)];
        let mut walls = BTreeMap::new();
        for w in &room.case.walls {
            let Does::Shines { gives, takes } = w.does else {
                continue;
            };
            for f in &w.faces {
                if let Some(wall) = room.rows.wall(f.body, f.face) {
                    walls.insert(wall, [gives, takes.unwrap_or(gives)]);
                }
            }
        }
        Skin { walls, usual }
    }

    fn at(&self, wall: u32) -> [f64; 2] {
        self.walls.get(&wall).copied().unwrap_or(self.usual)
    }
}

/// Walls that are none for the flow: the plane it is mirrored at, and those it is blown in
/// through, with their temperature, °C.
fn no_walls(room: &FlowRoom) -> BTreeMap<u32, Option<f64>> {
    let mut out = BTreeMap::new();
    for w in &room.case.walls {
        let what = match w.does {
            Does::Slips => None,
            Does::Blows(b) => Some(b.temperature),
            _ => continue,
        };
        for f in &w.faces {
            if let Some(wall) = room.rows.wall(f.body, f.face) {
                out.insert(wall, what);
            }
        }
    }
    out
}

/// What the solver is told of it. `None`: nothing shines.
pub(super) fn of(
    room: &FlowRoom,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<(Arc<Shine>, f64)>, AnalysisError> {
    let Some(own) = told_of(room.case) else {
        return Ok(None);
    };
    let skin = Skin::of(room, &own);
    let no_walls = no_walls(room);
    let around = |t: f64| own.around.unwrap_or(t) + KELVIN;
    let far = match room.case.place {
        FluidPlace::Around(s) => around(s.temperature),
        _ => around(room.closed.temperature(room.case)),
    };
    let mirror = match room.case.place {
        FluidPlace::Around(s) => s.mirror,
        _ => None,
    };
    let of_opening = |id: u32| {
        let o = room.closed.openings.iter().find(|o| o.plane.id == id);
        o.map_or(far, |o| around(room.case.ends[o.end].temperature))
    };
    let mesh = &room.region.mesh;
    let pieces: Vec<Piece> = (mesh.bounds.iter())
        .map(|b| match b.place {
            Place::Side(n) if Some(n) == mirror => Piece::Mirror,
            Place::Side(_) => Piece::Open(far),
            Place::Opening(id) => Piece::Open(of_opening(id)),
            Place::Wall(w) => match no_walls.get(&w) {
                Some(None) => Piece::Mirror,
                Some(Some(t)) => Piece::Open(around(*t)),
                None => Piece::Wall(skin.at(w)[0]),
            },
        })
        .collect();
    let mut out = Shine {
        zero: KELVIN,
        pieces,
        sun: Vec::new(),
        by: ShineBy::Gas(own.swallows),
    };
    if own.swallows > 0.0 {
        let long = own.swallows * size(room);
        if long < CLEAR {
            return Err(refused(&format!(
                "the fluid swallows only about {:.0} % of the light on its way through the room: \
                 let it be clear",
                100.0 * long
            )));
        }
        if long > THICK {
            return Err(refused(
                "light gets less than a hundredth of the way through the room: it adds to how \
                 the fluid conducts heat, 16 s T³ / (3 a), and can be typed there",
            ));
        }
        return Ok(Some((Arc::new(out), 0.0)));
    }
    let views = Views::of(room, &no_walls, &of_opening, &around, stopped)?;
    if views.missed > LEAKS {
        return Err(refused(&format!(
            "what the walls see of each other does not add up: {:.0} % of the views are missing. \
             The skin has a gap, or walls stand closer together than their triangles are flat",
            100.0 * views.missed
        )));
    }
    if let Some(sun) = &own.sun {
        out.sun = in_the_sun(room, sun, &skin, &views, &out.pieces);
    }
    let mut shines = vec![0.0; views.own.len()];
    for ((b, p), piece) in mesh.bounds.iter().zip(&views.of).zip(&out.pieces) {
        if let (Some(all), Piece::Wall(e)) = (shines.get_mut(*p as usize), piece) {
            *all += e * b.area.length() / views.own[*p as usize];
        }
    }
    // An opening takes all of it.
    for (e, t) in shines.iter_mut().zip(&views.given) {
        *e = if t.is_some() { 1.0 } else { e.min(1.0) };
    }
    let missed = views.missed;
    out.by = ShineBy::Faces(Patches {
        of: views.of,
        own: views.own,
        seen: Arc::new(views.seen),
        outside: views.outside,
        around: far,
        shines,
        given: views.given,
    });
    Ok(Some((Arc::new(out), missed)))
}

/// Of the room, m: four times what it holds over its walls.
fn size(room: &FlowRoom) -> f64 {
    let mesh = &room.region.mesh;
    let holds: f64 = mesh.volume[..mesh.fluid].iter().sum();
    let around: f64 = mesh.bounds.iter().map(|b| b.area.length()).sum();
    4.0 * holds / around.max(f64::MIN_POSITIVE)
}

/// What each piece takes up of the sun, W/m²: straight from it where nothing is in the way,
/// from the sky and the ground as much of them as it sees, and what other walls throw back.
fn in_the_sun(
    room: &FlowRoom,
    sun: &SunOn,
    skin: &Skin,
    views: &Views,
    pieces: &[Piece],
) -> Vec<f64> {
    let (way, up) = (sun.towards.normalize(), sun.up.normalize());
    let from_above = |n: DVec3| {
        let up = n.dot(up);
        0.5 * (sun.sky * (1.0 + up) + sun.ground * (1.0 - up))
    };
    let shadows = Shadows::new(views.things.clone());
    let far = way * 3.0 * views.size;
    let mesh = &room.region.mesh;
    let n = views.own.len();
    // Through each opening, as if evenly from all sides.
    let through: Vec<Option<f64>> = (views.looks.iter())
        .map(|out| out.map(from_above))
        .collect();
    let even: Vec<f64> = (0..n)
        .map(|i| {
            let row = views.seen[i * n..(i + 1) * n].iter().zip(&through);
            row.map(|(a, q)| a * q.unwrap_or(0.0)).sum::<f64>() / views.own[i]
        })
        .collect();
    let arrives: Vec<f64> = (mesh.bounds.iter().zip(&views.of).zip(pieces))
        .map(|((b, p), piece)| {
            let (Piece::Wall(_), Some(even)) = (piece, even.get(*p as usize)) else {
                return 0.0;
            };
            // Out of the wall.
            let normal = -b.area.normalize_or_zero();
            let steep = normal.dot(way);
            let at = mesh.bound_centre(b) / PER_MM;
            // From the wall itself, not from the cells before it.
            let at = views.on_skin(*p, at, normal);
            let lit = steep > 0.0 && !shadows.between(at.to_array(), (at + far).to_array());
            let open = views.outside[*p as usize] / views.own[*p as usize];
            f64::from(u8::from(lit)) * sun.beam * steep + even + open * from_above(normal)
        })
        .collect();
    // What is not taken up is thrown on evenly.
    let takes = |k: usize| match mesh.bounds[k].place {
        Place::Wall(w) => skin.at(w)[1],
        _ => 0.0,
    };
    let mut leaves = vec![0.0; n];
    let mut back = vec![0.0; n];
    for (k, (b, p)) in mesh.bounds.iter().zip(&views.of).enumerate() {
        let p = *p as usize;
        if p < n && matches!(pieces[k], Piece::Wall(_)) {
            let part = (1.0 - takes(k)) * b.area.length() / views.own[p];
            leaves[p] += part * arrives[k];
            back[p] += part;
        }
    }
    let first = leaves.clone();
    let mut more = vec![0.0; n];
    for _ in 0..THROWN {
        for i in 0..n {
            let row = views.seen[i * n..(i + 1) * n].iter().zip(&leaves);
            more[i] = row.map(|(a, j)| a * j).sum::<f64>() / views.own[i];
            leaves[i] = first[i] + back[i].min(1.0) * more[i];
        }
    }
    (0..arrives.len())
        .map(|k| match (pieces[k], more.get(views.of[k] as usize)) {
            (Piece::Wall(_), Some(more)) => takes(k) * (arrives[k] + more),
            _ => 0.0,
        })
        .collect()
}

/// Times the light of the sun is thrown on from wall to wall.
const THROWN: usize = 30;

/// What is to be known of walls that shone, and of walls that did not but should have.
pub(super) fn remarks(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let Some(own) = told_of(of.case) else {
        return left_out(of, flow).into_iter().collect();
    };
    let mut out = Vec::new();
    if let Some(s) = flow.shone {
        let mut told = format!(
            "By their shine the walls lose {} W together, of which {} W leave through openings or \
             into the open",
            short(-s.walls),
            short(s.lost)
        );
        if own.swallows > 0.0 {
            told.push_str(&format!(" and {} W stay in the fluid", short(s.gas)));
        }
        if own.sun.is_some() {
            told.push_str(&format!("; the sun brings them {} W", short(s.sun)));
        }
        out.push(told);
        if s.off > 1e-2 {
            out.push(format!(
                "What the walls shine at each other does not balance by {:.1} % of what they send \
                 out: more rounds, or finer cells at the walls",
                100.0 * s.off
            ));
        }
    }
    if of.shine.as_ref().is_some_and(|s| s.1 > MISSED) {
        let missed = of.shine.as_ref().map_or(0.0, |s| s.1);
        out.push(format!(
            "What the walls see of each other missed {:.1} % of the whole view and was made up \
             evenly",
            100.0 * missed
        ));
    }
    let long = own.swallows * size(of);
    if long > 0.0 && long < FAIR {
        out.push(
            "Light through a fluid that swallows only a part of it is computed by its mean over \
             all directions: hot gas before cold walls gives them up to 15 % too much"
                .to_owned(),
        );
    }
    let film = |w: &super::AtWall| matches!(w.does, Does::Film(..));
    if of.case.walls.iter().any(film) {
        out.push(
            "The shine is computed on the side of the fluid alone. What is typed as Convection \
             is on the other side of the wall and may hold its shine there"
                .to_owned(),
        );
    }
    if own.sun.is_some() && of.case.time.is_some() {
        out.push("The sun stands still while the flow is followed over time".to_owned());
    }
    out.push(
        "The heat the walls shine is not handed on to a thermal study with the film: give its \
         faces Radiation there"
            .to_owned(),
    );
    out
}

/// Walls much warmer than others, beside air that hardly moves: their shine counts as much as
/// the air.
fn left_out(of: &FlowRoom, flow: &Flow) -> Option<String> {
    const WARMER: f64 = 20.0;
    let case = of.case;
    let is_gas = case.fluid.density < 20.0 && case.gas.is_none() && case.fire.is_none();
    if !(of.is_warm() && is_gas && case.cells.section.is_none()) {
        return None;
    }
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut film, mut whole) = (0.0, 0.0);
    for w in flow.walls.iter().filter(|w| w.temperature.is_finite()) {
        (low, high) = (low.min(w.temperature), high.max(w.temperature));
        film += w.film * w.area.length();
        whole += w.area.length();
    }
    let warm = 0.5 * (low + high) + KELVIN;
    let shine = 4.0 * 0.9 * 5.67e-8 * warm.powi(3);
    let counts = high - low > WARMER && shine > 0.2 * film / f64::max(whole, f64::MIN_POSITIVE);
    counts.then(|| {
        format!(
            "Walls here differ by {:.0} K, and between painted ones light carries about {:.1} \
             W/(m² K), a good part of what the air does: switch Walls shine on",
            high - low,
            shine
        )
    })
}

/// Three digits.
fn short(v: f64) -> String {
    super::begins::short(v)
}
