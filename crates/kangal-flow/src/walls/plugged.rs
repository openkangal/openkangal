// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gaps in the walls, closed up to a width: a ball as wide as that rolls through the room from
//! a place in it, and what it cannot reach is cut off where it leads out
//! (docs/design/flow-sections.md).

use super::Triangles;
use crate::region::{Nearest, Opening, Walls};
use crate::{parallel, FlowError};
use glam::{DVec3, IVec3};

/// Steps of the grid in the width of the ball.
const FINE: f64 = 4.0;
/// Places of the grid at most: a byte each.
const MOST: f64 = 6e7;
/// Closed places that are told one by one, at most.
const TOLD: usize = 100;

/// A place that was closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedGap {
    pub at: DVec3,
    /// m², as the steps of the grid show it: a little too large.
    pub area: f64,
}

/// Walls with their gaps closed.
pub struct Plugged {
    walls: Box<dyn Walls>,
    grid: Grid,
    /// The skin of the plugs; `None`: nothing had to be closed.
    skin: Option<Triangles>,
    /// The largest first, a hundred at most.
    pub closed: Vec<ClosedGap>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    Wall,
    Free,
    Plug,
}

struct Grid {
    low: DVec3,
    step: f64,
    count: IVec3,
    is: Vec<Is>,
}

impl Grid {
    fn index(&self, c: IVec3) -> Option<usize> {
        let within = c.cmpge(IVec3::ZERO).all() && c.cmplt(self.count).all();
        let [x, y, z] = c.to_array().map(|v| v as usize);
        let [nx, ny] = [self.count.x as usize, self.count.y as usize];
        within.then(|| x + nx * (y + ny * z))
    }

    fn cell(&self, i: usize) -> IVec3 {
        let [nx, ny] = [self.count.x as usize, self.count.y as usize];
        IVec3::new(
            (i % nx) as i32,
            (i / nx % ny) as i32,
            (i / (nx * ny)) as i32,
        )
    }

    fn middle(&self, c: IVec3) -> DVec3 {
        self.low + (c.as_dvec3() + 0.5) * self.step
    }

    fn holds(&self, p: DVec3) -> Option<usize> {
        self.index(((p - self.low) / self.step).floor().as_ivec3())
    }

    fn beside(&self, i: usize) -> impl Iterator<Item = (IVec3, usize)> + '_ {
        let c = self.cell(i);
        let ways = [IVec3::X, IVec3::Y, IVec3::Z];
        let all = ways.into_iter().flat_map(|w| [w, -w]);
        all.filter_map(move |w| Some((w, self.index(c + w)?)))
    }

    /// All that hangs together with `from` by steps that `may` be taken.
    fn flood(
        &self,
        from: usize,
        seen: &mut [bool],
        may: &dyn Fn(usize, usize) -> bool,
    ) -> Vec<usize> {
        let mut out = vec![from];
        seen[from] = true;
        let mut next = 0;
        while let Some(&i) = out.get(next) {
            next += 1;
            for (_, j) in self.beside(i) {
                if !seen[j] && may(i, j) {
                    seen[j] = true;
                    out.push(j);
                }
            }
        }
        out
    }
}

impl Plugged {
    /// Closes all gaps narrower than `width` between the room that holds `inner` and the
    /// outside. The openings end the room where they are. `face`: the number of the new walls.
    pub fn new(
        walls: Box<dyn Walls>,
        openings: &[Opening],
        (inner, width): (DVec3, f64),
        face: u32,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Plugged, FlowError> {
        if !(width > 0.0 && width.is_finite() && inner.is_finite()) {
            return Err(FlowError::BadInput("the width of the gaps to close"));
        }
        let (low, high) = walls.bounds();
        let step = width / FINE;
        // Room for the ball all around.
        let low = low - DVec3::splat(1.5 * width);
        let count = ((high + DVec3::splat(1.5 * width) - low) / step).ceil();
        if !(count.element_product() <= MOST) {
            return Err(FlowError::BadInput(
                "the width of the gaps to close, which is too small beside the part",
            ));
        }
        let mut grid = Grid {
            low,
            step,
            count: count.as_ivec3(),
            is: Vec::new(),
        };
        let whole = count.element_product() as usize;
        let away: Vec<f32> = parallel::collect(whole, 3000, |i| {
            walls.nearest(grid.middle(grid.cell(i))).distance as f32
        });
        if stopped() {
            return Err(FlowError::Stopped);
        }
        grid.is = (away.iter())
            .map(|d| if *d > 0.0 { Is::Free } else { Is::Wall })
            .collect();
        let radius = 0.5 * width;
        let goes = |i: usize| f64::from(away[i]) >= radius;
        let start = (grid.holds(inner))
            .filter(|i| goes(*i))
            .ok_or(FlowError::BadInput(
            "the place in the room to be closed: the room is narrower there than the gaps to close",
        ))?;
        let gates: Vec<Gate> = openings.iter().map(|o| Gate::of(o, 0.5 * step)).collect();
        let passes = |i: usize, j: usize| {
            let [a, b] = [i, j].map(|k| grid.middle(grid.cell(k)));
            !gates.iter().any(|g| g.between(a, b))
        };
        let mut seen = vec![false; whole];
        let core = grid.flood(start, &mut seen, &|i, j| goes(j) && passes(i, j));
        let at_end = |i: usize| {
            let c = grid.cell(i);
            c.cmpeq(IVec3::ZERO).any() || c.cmpeq(grid.count - 1).any()
        };
        if core.iter().any(|i| at_end(*i)) {
            // The ball gets out: the widest way is wider than what is to be closed.
            return Err(FlowError::Leak {
                at: neck(&grid, start, &away, &goes, &passes, &at_end),
                width,
            });
        }
        let mut room = seen;
        // Where the ball is, not only its middle.
        let far = (radius / step).ceil() as i32;
        let near: Vec<IVec3> = (-far..=far)
            .flat_map(|x| {
                (-far..=far).flat_map(move |y| (-far..=far).map(move |z| IVec3::new(x, y, z)))
            })
            .filter(|o| o.as_dvec3().length() * step < radius)
            .collect();
        for &i in &core {
            if grid.beside(i).all(|(_, j)| goes(j) && room[j]) {
                continue;
            }
            for o in &near {
                // The ball does not reach through an opening either: behind it the outside
                // would count as room, and plugs would stand round the rim.
                if let Some(j) = grid.index(grid.cell(i) + *o) {
                    room[j] |= grid.is[j] == Is::Free && passes(i, j);
                }
            }
        }
        // Is there no wall between two places beside each other, however thin?
        let open = |i: usize, j: usize| {
            let [a, b] = [i, j].map(|k| grid.middle(grid.cell(k)));
            let known = f64::from(away[i]) + f64::from(away[j]) >= a.distance(b);
            passes(i, j) && (known || is_clear(&*walls, a, b))
        };
        // Into the corners, where the ball does not reach: 0.73 of its radius at most.
        let mut last = core;
        last.extend((0..whole).filter(|i| room[*i]));
        for _ in 0..(0.75 * radius / step).ceil() as usize {
            let mut next = Vec::new();
            for &i in &last {
                for o in near_by() {
                    let Some(j) = grid.index(grid.cell(i) + o) else {
                        continue;
                    };
                    if !room[j] && grid.is[j] == Is::Free && open(i, j) {
                        room[j] = true;
                        next.push(j);
                    }
                }
            }
            last = next;
        }
        // Blind grooves are given back; ways out and other rooms are not.
        let mut seen = room.clone();
        for i in 0..whole {
            if seen[i] || grid.is[i] != Is::Free {
                continue;
            }
            let piece = grid.flood(i, &mut seen, &|i, j| grid.is[j] == Is::Free && open(i, j));
            let shut = !piece.iter().any(|i| at_end(*i) || goes(*i));
            let meets = |i: &usize| grid.beside(*i).any(|(_, j)| room[j] && open(*i, j));
            if shut && piece.iter().any(meets) {
                piece.iter().for_each(|i| room[*i] = true);
            }
        }
        let (mut plugs, mut faces) = (vec![false; whole], Vec::new());
        for i in (0..whole).filter(|i| room[*i]) {
            for (_, j) in grid.beside(i) {
                // Behind an opening the outside begins as it should.
                if !room[j] && grid.is[j] == Is::Free && open(i, j) {
                    plugs[j] = true;
                    faces.push((i, j));
                }
            }
        }
        for (own, plug) in grid.is.iter_mut().zip(&plugs) {
            if *plug {
                *own = Is::Plug;
            }
        }
        let closed = told(&grid, &plugs, &faces);
        let skin = skin(&grid, face)?;
        Ok(Plugged {
            walls,
            grid,
            skin,
            closed,
        })
    }
}

/// The 26 steps to the places around one.
fn near_by() -> impl Iterator<Item = IVec3> {
    let step = |k: i32| IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
    (0..27).filter(|k| *k != 13).map(step)
}

/// Does no wall stand between two places near each other?
fn is_clear(walls: &dyn Walls, a: DVec3, b: DVec3) -> bool {
    let way = b - a;
    let long = way.length();
    [0.25, 0.5, 0.75].iter().all(|t| {
        let n = walls.nearest(a + way * *t);
        // One without thickness is seen by its point on the way.
        let along = (n.point - a).dot(way) / long;
        let aside = (n.point - a - way * (along / long)).length();
        n.distance > 0.0 && !((0.0..=long).contains(&along) && aside < 1e-3 * long)
    })
}

/// Where the way of the ball to the outside is narrowest.
fn neck(
    grid: &Grid,
    start: usize,
    away: &[f32],
    goes: &dyn Fn(usize) -> bool,
    passes: &dyn Fn(usize, usize) -> bool,
    at_end: &dyn Fn(usize) -> bool,
) -> DVec3 {
    // The widest ball that still gets out, by halves.
    let mut widths = [0.0f32, away[start]];
    let mut at = grid.middle(grid.cell(start));
    for _ in 0..12 {
        let least = 0.5 * (widths[0] + widths[1]);
        let mut seen = vec![false; away.len()];
        let all = grid.flood(start, &mut seen, &|i, j| {
            goes(j) && away[j] >= least && passes(i, j)
        });
        if all.iter().any(|i| at_end(*i)) {
            widths[0] = least;
            let next = |i: &usize| (away[*i] - least).abs();
            let narrow = all.iter().min_by(|a, b| next(a).total_cmp(&next(b)));
            at = narrow.map_or(at, |i| grid.middle(grid.cell(*i)));
        } else {
            widths[1] = least;
        }
    }
    at
}

/// An opening of the flow: the ball does not roll through it.
struct Gate<'a> {
    of: &'a Opening,
    along: [DVec3; 2],
    /// So far beside the rim still counts as through it: a round one has straight sides, and
    /// between these and the wall is a sliver, m.
    beside: f64,
}

impl Gate<'_> {
    fn of(of: &Opening, beside: f64) -> Gate<'_> {
        let x = of.outward.any_orthonormal_vector();
        Gate {
            of,
            along: [x, of.outward.cross(x)],
            beside,
        }
    }

    /// Does the way from `a` to `b` lead through it?
    fn between(&self, a: DVec3, b: DVec3) -> bool {
        let [before, after] = [a, b].map(|p| (p - self.of.through).dot(self.of.outward));
        if (before >= 0.0) == (after >= 0.0) {
            return false;
        }
        let p = a.lerp(b, before / (before - after));
        let flat = |p: DVec3| self.along.map(|w| (p - self.of.through).dot(w));
        let [x, y] = flat(p);
        let mut inside = false;
        for ring in &self.of.rim {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let way = *b - *a;
                let part = (p - *a).dot(way) / way.length_squared().max(f64::MIN_POSITIVE);
                if p.distance(*a + way * part.clamp(0.0, 1.0)) < self.beside {
                    return true;
                }
                let (p, q) = (a, b);
                let ([px, py], [qx, qy]) = (flat(*p), flat(*q));
                if (py > y) != (qy > y) && x < px + (y - py) / (qy - py) * (qx - px) {
                    inside = !inside;
                }
            }
        }
        inside
    }
}

/// The closed places: those whose plugs touch are one.
fn told(grid: &Grid, plugs: &[bool], faces: &[(usize, usize)]) -> Vec<ClosedGap> {
    let mut whose = std::collections::HashMap::new();
    let mut seen = vec![false; plugs.len()];
    let mut out: Vec<(DVec3, f64)> = Vec::new();
    for (_, plug) in faces {
        if !seen[*plug] {
            // Plugs that touch at an edge or a corner are one too: near the end of a slit they
            // stand a step farther in.
            let mut next = vec![*plug];
            seen[*plug] = true;
            while let Some(i) = next.pop() {
                whose.insert(i, out.len());
                for j in near_by().filter_map(|o| grid.index(grid.cell(i) + o)) {
                    if plugs[j] && !std::mem::replace(&mut seen[j], true) {
                        next.push(j);
                    }
                }
            }
            out.push((DVec3::ZERO, 0.0));
        }
    }
    let area = grid.step * grid.step;
    for (room, plug) in faces {
        let own = &mut out[whose[plug]];
        let [a, b] = [room, plug].map(|i| grid.middle(grid.cell(*i)));
        own.0 += 0.5 * (a + b) * area;
        own.1 += area;
    }
    let mut out: Vec<ClosedGap> = (out.into_iter())
        .map(|(sum, area)| ClosedGap {
            at: sum / area,
            area,
        })
        .collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out.truncate(TOLD);
    out
}

/// The sides of the plugs that are not in the material.
fn skin(grid: &Grid, face: u32) -> Result<Option<Triangles>, FlowError> {
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    for i in (0..grid.is.len()).filter(|i| grid.is[*i] == Is::Plug) {
        let middle = grid.middle(grid.cell(i));
        for (way, j) in grid.beside(i) {
            if grid.is[j] != Is::Free {
                continue;
            }
            let out = way.as_dvec3() * 0.5 * grid.step;
            let x = DVec3::new(out.y, out.z, out.x);
            let y = way.as_dvec3().cross(x);
            let first = points.len() as u32;
            let at = middle + out;
            points.extend([at - x - y, at + x - y, at + x + y, at - x + y]);
            triangles.extend([[0, 1, 2], [0, 2, 3]].map(|t| t.map(|k| first + k)));
        }
    }
    if triangles.is_empty() {
        return Ok(None);
    }
    let faces = vec![face; triangles.len()];
    Triangles::new(&points, &triangles, &faces, false).map(Some)
}

impl Walls for Plugged {
    fn nearest(&self, p: DVec3) -> Nearest {
        let own = self.walls.nearest(p);
        let Some(skin) = &self.skin else { return own };
        if own.distance <= 0.0 {
            return own;
        }
        let plug = skin.nearest(p);
        let within = (self.grid.holds(p)).is_some_and(|i| self.grid.is[i] == Is::Plug);
        if within {
            return Nearest {
                distance: -plug.distance.abs(),
                ..plug
            };
        }
        if plug.distance.abs() < own.distance {
            return Nearest {
                distance: plug.distance.abs(),
                ..plug
            };
        }
        own
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.walls.bounds()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{build, Fineness, Room};

    /// A hollow cube of 0.5 with walls of 0.05 between plates, open by a slit of 0.02 all along
    /// one side: the outside runs up to its walls.
    struct Vessel;

    const OUTER: f64 = 0.55;

    impl Walls for Vessel {
        fn nearest(&self, p: DVec3) -> Nearest {
            // Twelve boxes would do as well: the skin of the shell, less the slit.
            let boxes = [
                (
                    DVec3::new(-0.05, -0.05, -0.05),
                    DVec3::new(0.0, OUTER, OUTER),
                ),
                (DVec3::new(0.0, -0.05, -0.05), DVec3::new(0.5, 0.0, OUTER)),
                (DVec3::new(0.0, 0.5, -0.05), DVec3::new(0.5, OUTER, OUTER)),
                (DVec3::new(0.0, 0.0, -0.05), DVec3::new(0.5, 0.5, 0.0)),
                (DVec3::new(0.0, 0.0, 0.5), DVec3::new(0.5, 0.5, OUTER)),
                (
                    DVec3::new(0.5, -0.05, -0.05),
                    DVec3::new(OUTER, 0.24, OUTER),
                ),
                (
                    DVec3::new(0.5, 0.26, -0.05),
                    DVec3::new(OUTER, OUTER, OUTER),
                ),
            ];
            let one = |(k, (low, high)): (usize, &(DVec3, DVec3))| {
                let on = p.clamp(*low, *high);
                let out = on.distance(p);
                if out > 0.0 {
                    return Nearest {
                        distance: out,
                        point: on,
                        face: k as u32,
                    };
                }
                let deep = (p - *low).min(*high - p);
                Nearest {
                    distance: -deep.min_element(),
                    point: p,
                    face: k as u32,
                }
            };
            let all = boxes.iter().enumerate().map(one);
            all.min_by(|a, b| a.distance.total_cmp(&b.distance))
                .unwrap()
        }

        fn bounds(&self) -> (DVec3, DVec3) {
            (DVec3::splat(-0.05), DVec3::splat(OUTER))
        }
    }

    fn plugged(width: f64) -> Result<Plugged, FlowError> {
        let inner = (DVec3::splat(0.25), width);
        Plugged::new(Box::new(Vessel), &[], inner, 99, &|| false)
    }

    #[test]
    fn a_slit_is_closed_by_a_ball_that_does_not_pass_it() {
        // 0.014 rolls through the slit of 0.02.
        assert!(matches!(plugged(0.014), Err(FlowError::Leak { .. })));
        let walls = plugged(0.04).unwrap();
        assert_eq!(walls.closed.len(), 1);
        let own = walls.closed[0];
        assert!((own.at.x - 0.5).abs() < 0.03 && (own.at.y - 0.25).abs() < 0.01);
        // 0.02 by the 0.5 it is long and the walls beside it.
        assert!((0.009..0.02).contains(&own.area), "{own:?}");
        let fine = Fineness::even(0.0125);
        let open = build(&Vessel, &Room::Inside(Vec::new()), &fine, &|| false);
        assert!(open.is_err());
        let region = build(&walls, &Room::Inside(Vec::new()), &fine, &|| false).unwrap();
        let volume: f64 = region.mesh.volume.iter().sum();
        // The room and a stub of the slit.
        assert!((0.1245..0.1257).contains(&volume), "{volume}");
        assert!((region.mesh.bounds.iter()).any(|b| b.place == crate::Place::Wall(99)));
    }

    /// The slit is an opening now: nothing leads out besides it, so nothing is closed, though the
    /// ball rolls up to it.
    #[test]
    fn nothing_is_closed_round_an_opening() {
        let corner = |y, z| DVec3::new(0.5, y, z);
        let slit = Opening {
            id: 0,
            through: corner(0.25, 0.25),
            outward: DVec3::X,
            rim: vec![vec![
                corner(0.24, 0.0),
                corner(0.26, 0.0),
                corner(0.26, 0.5),
                corner(0.24, 0.5),
            ]],
        };
        let inner = (DVec3::splat(0.25), 0.014);
        let own = Plugged::new(Box::new(Vessel), &[slit], inner, 99, &|| false).unwrap();
        assert!(own.closed.is_empty(), "{:?}", own.closed);
    }

    #[test]
    fn a_place_in_a_wall_is_no_room() {
        let own = Plugged::new(
            Box::new(Vessel),
            &[],
            (DVec3::splat(-0.02), 0.04),
            99,
            &|| false,
        );
        assert!(matches!(own, Err(FlowError::BadInput(_))));
    }
}
