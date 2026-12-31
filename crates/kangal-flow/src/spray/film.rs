// SPDX-License-Identifier: AGPL-3.0-or-later
//! The film drops leave on walls, once it runs steadily: its weight and the pull of the gas
//! drive it, its friction on the wall holds it (W. Nusselt 1916). What lands runs from cell to
//! cell along the walls until it finds no way on.

use crate::{Mesh, Place, WallValue};
use glam::DVec3;

/// Below this a film is a wetness and no flow, m.
const THIN: f64 = 1e-6;
/// Thicker than this it is none any more, m.
const FLOODED: f64 = 0.01;
/// Rounds of the ways it runs, and steps along each.
const ROUNDS: usize = 40;
const STEPS: usize = 5000;
/// It stands when no more than this part of what lands still changes.
const STILL: f64 = 1e-6;

/// What lands where, and what drives it.
pub struct Wetting<'a> {
    pub mesh: &'a Mesh,
    /// The pull of the gas on the walls, as the flow tells it.
    pub walls: &'a [WallValue],
    /// kg/s on each piece of the boundary.
    pub lands: &'a [f64],
    /// kg/m³, Pa s.
    pub density: f64,
    pub viscosity: f64,
    /// m/s².
    pub gravity: DVec3,
}

/// By piece of the boundary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Film {
    /// m; 0 where it is only wet.
    pub thick: Vec<f64>,
    /// m/s, the mean over its thickness.
    pub speed: Vec<f64>,
    /// kg/s that come to a place it does not leave: an edge, a flat floor, an end.
    pub gathers: f64,
    /// It is not told where the film goes round and round.
    pub settled: bool,
}

/// How much runs, kg/s for each metre of width, in a film `h` m thick: along the wall `down`,
/// m/s², its weight and by `pull`, Pa, the gas drives it.
fn load(h: f64, density: f64, viscosity: f64, down: DVec3, pull: DVec3) -> DVec3 {
    down * (density * density * h.powi(3) / (3.0 * viscosity))
        + pull * (density * h * h / (2.0 * viscosity))
}

/// How thick a film is that carries `amount` kg/s for each metre of width, m.
pub fn running(amount: f64, density: f64, viscosity: f64, down: DVec3, pull: DVec3) -> f64 {
    let carries = |h: f64| load(h, density, viscosity, down, pull).length();
    if amount <= 0.0 {
        return 0.0;
    }
    let mut high = 1e-7;
    while carries(high) < amount {
        high *= 1.5;
        if high > FLOODED {
            return FLOODED;
        }
    }
    let mut low = 0.0;
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        match carries(middle) < amount {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

/// The walls of one cell, for water that runs along them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallSpot {
    pub cell: u32,
    /// Out of the fluid; and how large the walls are, m².
    pub area: DVec3,
    pub size: f64,
    /// Along the walls, Pa.
    pub pull: DVec3,
    /// Where the pull of the gas drives water, and the part each gets.
    pub next: Vec<(usize, f64)>,
}

/// The walls of a mesh, cell by cell, with the ways of water the gas alone drives.
pub fn wall_spots(mesh: &Mesh, walls: &[WallValue]) -> Vec<WallSpot> {
    let own = Wetting {
        mesh,
        walls,
        lands: &vec![0.0; mesh.bounds.len()],
        density: 1.0,
        viscosity: 1.0,
        gravity: DVec3::ZERO,
    };
    let one = |p: &Patch| {
        let out = p.area.normalize_or_zero();
        let pull = p.pull / p.size.max(f64::MIN_POSITIVE);
        let pull = pull - out * pull.dot(out);
        WallSpot {
            cell: p.cell as u32,
            area: p.area,
            size: p.size,
            pull,
            next: leads(p, pull),
        }
    };
    patches(&own).iter().map(one).collect()
}

/// The walls of one cell.
#[derive(Clone, Default)]
struct Patch {
    cell: usize,
    area: DVec3,
    size: f64,
    pull: DVec3,
    lands: f64,
    /// Along the wall.
    down: DVec3,
    /// Cells next to it that have walls too, with the area between them, out of this one.
    beside: Vec<(usize, DVec3)>,
}

impl Film {
    pub fn of(own: &Wetting) -> Film {
        let mut patches = patches(own);
        for p in &mut patches {
            let out = p.area.normalize_or_zero();
            p.down = own.gravity - out * own.gravity.dot(out);
            p.pull = (p.pull / p.size.max(f64::MIN_POSITIVE)).reject_from_normalized(out);
        }
        let count = patches.len();
        let whole: f64 = patches.iter().map(|p| p.lands).sum();
        let mut runs: Vec<f64> = patches.iter().map(|p| p.lands).collect();
        let mut thick = vec![1e-5; count];
        let mut settled = whole <= 0.0;
        let mut gathers = 0.0;
        for _ in 0..ROUNDS {
            if whole <= 0.0 {
                break;
            }
            let ways: Vec<Vec<(usize, f64)>> = (patches.iter().zip(&thick))
                .map(|(p, h)| leads(p, load(*h, own.density, own.viscosity, p.down, p.pull)))
                .collect();
            let before = runs.clone();
            let still = follow(&patches, &ways, &mut runs, STILL * whole);
            for ((p, h), amount) in patches.iter().zip(&mut thick).zip(&runs) {
                let way = load(*h, own.density, own.viscosity, p.down, p.pull);
                *h = running(
                    amount / width(own.mesh, p, way),
                    own.density,
                    own.viscosity,
                    p.down,
                    p.pull,
                );
            }
            gathers = (runs.iter().zip(&ways))
                .filter(|(_, w)| w.is_empty())
                .map(|(r, _)| r)
                .sum();
            let moved: f64 = runs.iter().zip(&before).map(|(a, b)| (a - b).abs()).sum();
            if still && moved < 1e3 * STILL * whole {
                settled = true;
                break;
            }
        }
        let mut out = Film {
            thick: vec![0.0; own.lands.len()],
            speed: vec![0.0; own.lands.len()],
            gathers,
            settled,
        };
        let mut by_cell = vec![usize::MAX; own.mesh.fluid];
        for (k, p) in patches.iter().enumerate() {
            by_cell[p.cell] = k;
        }
        for (i, b) in own.mesh.bounds.iter().enumerate() {
            let k = by_cell[b.cell as usize];
            if !matches!(b.place, Place::Wall(_)) || k == usize::MAX || thick[k] < THIN {
                continue;
            }
            let p = &patches[k];
            let way = load(thick[k], own.density, own.viscosity, p.down, p.pull);
            out.thick[i] = thick[k];
            out.speed[i] = way.length() / (own.density * thick[k]);
        }
        out
    }
}

/// The cells with walls, in their order.
fn patches(own: &Wetting) -> Vec<Patch> {
    let mesh = own.mesh;
    let mut at = vec![usize::MAX; mesh.fluid];
    let mut out: Vec<Patch> = Vec::new();
    for (b, lands) in mesh.bounds.iter().zip(own.lands) {
        if !matches!(b.place, Place::Wall(_)) {
            continue;
        }
        let cell = b.cell as usize;
        if at[cell] == usize::MAX {
            at[cell] = out.len();
            out.push(Patch {
                cell,
                ..Patch::default()
            });
        }
        let p = &mut out[at[cell]];
        p.area += b.area;
        p.size += b.area.length();
        p.lands += lands;
    }
    for w in own.walls {
        if let Some(p) = at.get(w.cell as usize).and_then(|k| out.get_mut(*k)) {
            p.pull += w.shear * w.area.length();
        }
    }
    for f in &mesh.faces {
        let (a, b) = (at[f.from as usize], at[f.to as usize]);
        if a != usize::MAX && b != usize::MAX {
            out[a].beside.push((b, f.area));
            out[b].beside.push((a, -f.area));
        }
    }
    out
}

/// The cells a film that goes `way` runs on to, with the part each gets.
fn leads(p: &Patch, way: DVec3) -> Vec<(usize, f64)> {
    let Some(way) = way.try_normalize() else {
        return Vec::new();
    };
    // Across a face it only grazes nothing runs.
    let through = |a: &DVec3| way.dot(*a).max(0.0);
    let most = p
        .beside
        .iter()
        .map(|b| b.1.length())
        .fold(0.0, kangal_field::larger);
    let own = p.beside.iter().map(|(k, a)| (*k, through(a)));
    let own: Vec<(usize, f64)> = own.filter(|o| o.1 > 1e-6 * most).collect();
    let whole: f64 = own.iter().map(|o| o.1).sum();
    own.into_iter().map(|(k, t)| (k, t / whole)).collect()
}

/// Fills `runs` with what passes each patch; does it come to rest?
fn follow(patches: &[Patch], ways: &[Vec<(usize, f64)>], runs: &mut Vec<f64>, off: f64) -> bool {
    for _ in 0..STEPS {
        let mut next: Vec<f64> = patches.iter().map(|p| p.lands).collect();
        for (amount, ways) in runs.iter().zip(ways) {
            for (k, part) in ways {
                next[*k] += amount * part;
            }
        }
        let moved: f64 = next.iter().zip(&*runs).map(|(a, b)| (a - b).abs()).sum();
        *runs = next;
        if moved <= off {
            return true;
        }
    }
    false
}

/// Of a patch, square to the way the film goes, m.
fn width(mesh: &Mesh, p: &Patch, way: DVec3) -> f64 {
    let long = mesh.flat.along(p.cell, mesh.volume[p.cell], way);
    (p.area.length().max(1e-3 * p.size) / long).max(f64::MIN_POSITIVE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    const WATER: [f64; 2] = [997.0, 8.9e-4];
    const G: f64 = 9.80665;

    #[test]
    fn a_film_down_an_upright_wall() {
        let [density, viscosity] = WATER;
        let of = |down: f64| running(0.1, density, viscosity, DVec3::X * down, DVec3::ZERO);
        let h = of(G);
        assert!((h / 0.301439e-3 - 1.0).abs() < 1e-5, "{h}");
        assert!((0.1 / (density * h) / 0.3327 - 1.0).abs() < 1e-3);
        // 60 degrees off upright.
        assert!((of(0.5 * G) / 0.379790e-3 - 1.0).abs() < 1e-5);
        // The gas alone: a straight profile, so the mean is half of the speed at its skin.
        let pull = 2.0;
        let dragged = running(0.01, density, viscosity, DVec3::ZERO, DVec3::X * pull);
        let skin = pull * dragged / viscosity;
        assert!((0.5 * skin * density * dragged / 0.01 - 1.0).abs() < 1e-9);
    }

    /// Water lands on the top row of an upright wall and runs down it, all of it.
    #[test]
    fn what_lands_runs_to_the_foot() {
        let mut mesh = blocks([4, 4, 10], [false; 3], |p| p);
        for b in &mut mesh.bounds {
            if b.place == Place::Side(0) {
                b.place = Place::Wall(0);
            }
        }
        let high = |b: &crate::Bound| b.place == Place::Wall(0) && mesh.bound_centre(b).z > 0.9;
        let lands: Vec<f64> = (mesh.bounds.iter())
            .map(|b| if high(b) { 0.025 } else { 0.0 })
            .collect();
        let [density, viscosity] = WATER;
        let film = Film::of(&Wetting {
            mesh: &mesh,
            walls: &[],
            lands: &lands,
            density,
            viscosity,
            gravity: DVec3::NEG_Z * G,
        });
        assert!(film.settled && (film.gathers - 0.1).abs() < 1e-6);
        // 0.1 kg/s over 1 m, as wide as the cells are long along the wall.
        for (b, h) in mesh.bounds.iter().zip(&film.thick) {
            let wide = b.area.length() / mesh.volume[b.cell as usize].cbrt();
            let wanted = running(0.025 / wide, density, viscosity, DVec3::X * G, DVec3::ZERO);
            match b.place {
                Place::Wall(_) => assert!((h / wanted - 1.0).abs() < 1e-3, "{h}"),
                _ => assert_eq!(*h, 0.0),
            }
        }
    }
}
