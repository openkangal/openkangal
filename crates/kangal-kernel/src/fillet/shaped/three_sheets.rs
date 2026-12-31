// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round between two sheets that takes the place of a third one between
//! them, as on the top of a rib (docs/design/fillet-options.md §11): the ball
//! touches all three, so that its radius follows.

use super::super::general::{arc_section, foot_beyond, GeneralError, Section};
use super::super::profile::Profile;
use super::super::skin::{skin, Skin};
use super::ball_path::Path;
use super::face_face::GRID;
use super::sheets::{ball, beside, trimmed, SheetFillet, SheetFilletError, SheetSide};
use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{Face, Solid};
use crate::check::check_sheet;
use crate::gsd_surface::{grid_sheet, Chain};
use crate::sew::{join, JoinOptions};
use crate::tol;
use glam::{DMat3, DVec2, DVec3};

/// Places looked at on the middle face, each way, for one to begin at.
const LOOKS: usize = 16;
/// A step along the way as a share of the radius.
const STEP: f64 = 0.25;
/// Most steps of the way.
const STEPS: usize = 20_000;
/// The largest turn of the way in one step (cosine).
const TURN: f64 = 0.995;

const NOWHERE: GeneralError = GeneralError::Unsupported(
    "no ball touches all three surfaces at once: the middle one must lie between the other two, and all three must look towards the ball",
);

/// The ball that touches the two sides and the middle.
#[derive(Clone, Copy)]
struct Touch {
    centre: DVec3,
    radius: f64,
    /// The contacts with the first side, the second and the middle.
    at: [DVec3; 3],
    /// The way it goes on.
    way: DVec3,
}

struct Three<'a> {
    faces: [&'a Face; 3],
    charts: [FaceChart; 3],
}

impl Three<'_> {
    /// The ball in the plane through `o` square to `t`, searched from centre
    /// `c`.
    fn touch(&self, [o, t]: [DVec3; 2], mut c: DVec3) -> Option<Touch> {
        for _ in 0..60 {
            let feet = self.faces.map(|f| foot_beyond(f, c));
            let off = feet.map(|(p, n)| (c - p).dot(n));
            let [na, nb, nm] = feet.map(|x| x.1);
            let miss = DVec3::new(off[0] - off[2], off[1] - off[2], (c - o).dot(t));
            if miss.length() <= 1e-13 * (1.0 + off[2].abs()) {
                let turn = (na - nm).cross(nb - nm).try_normalize()?;
                return (off[2] > 10.0 * tol::LINEAR).then_some(Touch {
                    centre: c,
                    radius: off[2],
                    at: feet.map(|x| x.0),
                    way: if turn.dot(t) < 0.0 { -turn } else { turn },
                });
            }
            let j = DMat3::from_cols(na - nm, nb - nm, t).transpose();
            if j.determinant().abs() <= 1e-12 {
                return None;
            }
            c -= j.inverse() * miss;
            if !c.is_finite() {
                return None;
            }
        }
        None
    }

    fn on(&self, k: usize, p: DVec3) -> bool {
        self.charts[k].contains(p) != Where::Out
    }

    /// Both sides are touched on their faces, and the middle between them on
    /// the arc.
    fn holds(&self, x: &Touch) -> bool {
        let [a, b, m] = x.at.map(|p| (p - x.centre).normalize_or_zero());
        let (one, two) = (a.angle_between(m), m.angle_between(b));
        // Taken the other way round, the arc from side to side would not pass
        // the middle.
        let passes = a.cross(m).dot(m.cross(b)) > 0.0;
        self.on(0, x.at[0]) && self.on(1, x.at[1]) && passes && one.max(two) < 2.9
    }

    /// A place to begin at: the one nearest to the middle of the middle face.
    fn start(&self) -> Option<Touch> {
        let chart = &self.charts[2];
        let mut places: Vec<DVec2> = (0..LOOKS * LOOKS)
            .map(|i| DVec2::new((i % LOOKS) as f64 + 0.5, (i / LOOKS) as f64 + 0.5) / LOOKS as f64)
            .collect();
        let half = DVec2::splat(0.5);
        places.sort_by(|a, b| a.distance(half).total_cmp(&b.distance(half)));
        places.into_iter().find_map(|share| {
            let uv = chart.lo + (chart.hi - chart.lo) * share;
            if !chart.inside_uv(uv) {
                return None;
            }
            let (p, n) = (chart.surface.eval(uv), self.faces[2].normal(uv));
            let sides = [0, 1].map(|k| foot_beyond(self.faces[k], p));
            let t = n.cross(sides[0].1 - sides[1].1).try_normalize()?;
            let deep = 0.25 * (sides[0].0.distance(p) + sides[1].0.distance(p));
            self.touch([p, t], p + n * deep)
                .filter(|x| self.holds(x) && self.on(2, x.at[2]))
        })
    }

    /// The way from `start` onward (`sign` 1) or back to where a side is left,
    /// and whether it came round to the start.
    fn one_way(&self, start: Touch, sign: f64) -> Result<(Vec<Touch>, bool), GeneralError> {
        let mut out = vec![start];
        let mut h = STEP * start.radius;
        while out.len() < STEPS {
            let x = out[out.len() - 1];
            let next = |h: f64| {
                let o = x.centre + x.way * (sign * h);
                self.touch([o, x.way], o)
                    .filter(|n| n.way.dot(x.way) >= TURN && self.holds(n))
            };
            if let Some(n) = next(h) {
                let to = start.centre - x.centre;
                let passes = to.dot(x.way) * sign > 0.0 && to.length() <= 1.01 * h;
                if out.len() > 3 && passes && x.way.dot(start.way) > 0.9 {
                    if to.length() < 0.1 * h {
                        out.pop();
                    }
                    out.push(start);
                    return Ok((out, true));
                }
                out.push(n);
                h = STEP * n.radius;
                continue;
            }
            h *= 0.5;
            if h < tol::LINEAR {
                return Ok((out, false));
            }
        }
        Err(NOWHERE)
    }

    fn path(&self) -> Result<Path, GeneralError> {
        let start = self.start().ok_or(NOWHERE)?;
        let (ahead, closed) = self.one_way(start, 1.0)?;
        let mut all = ahead;
        if !closed {
            let (mut back, _) = self.one_way(start, -1.0)?;
            back.remove(0);
            back.reverse();
            back.append(&mut all);
            all = back;
        }
        let mut along = vec![0.0];
        for w in all.windows(2) {
            along.push(along[along.len() - 1] + w[0].centre.distance(w[1].centre));
        }
        // The last steps before an end are as short as they come.
        let mut kept: Vec<usize> = Vec::new();
        for i in 0..all.len() {
            let near = |&k: &usize| along[i] - along[k] <= 1e-3 * all[i].radius;
            if kept.last().is_some_and(near) {
                if kept.len() > 1 && i + 1 == all.len() {
                    kept.pop();
                } else {
                    continue;
                }
            }
            kept.push(i);
        }
        if kept.len() < 2 {
            return Err(NOWHERE);
        }
        Ok(Path {
            points: kept.iter().map(|&i| all[i].centre).collect(),
            ways: kept.iter().map(|&i| all[i].way).collect(),
            along: kept.iter().map(|&i| along[i]).collect(),
            closed,
        })
    }
}

/// The round in the place of `middle` between `sides`: two strips that meet
/// where it touches the middle sheet. With `trim` the sides lose what lies
/// beyond the round's edges and are joined to it; the middle sheet goes.
pub fn fillet_three(
    sides: [SheetSide; 2],
    middle: SheetSide,
    trim: [bool; 2],
) -> Result<SheetFillet, SheetFilletError> {
    let all = [sides[0], sides[1], middle];
    if all.iter().any(|s| s.face >= s.sheet.faces.len()) {
        return Err(SheetFilletError::NoFace);
    }
    let turned: Vec<Solid> = all.iter().map(|s| beside(&[*s])).collect();
    let chart = |k: usize| {
        let s: &Solid = &turned[k];
        FaceChart::new(&s.vertices, &s.edges, &s.faces[all[k].face])
            .map_err(|_| ball(GeneralError::Unsupported("a face cannot be sampled")))
    };
    let three = Three {
        faces: [0, 1, 2].map(|k| &turned[k].faces[all[k].face]),
        charts: [chart(0)?, chart(1)?, chart(2)?],
    };
    let path = three.path().map_err(ball)?;
    let length = path.length();
    let half = |side: usize| -> Result<Skin, GeneralError> {
        let make = |s: f64| -> Option<Profile> {
            let (o, t) = path.at(s);
            let x = three.touch([o, t], o)?;
            let [p, m] = [x.at[side], x.at[2]];
            let mut sec: Section = arc_section(0.5 * (p + m), p, m, x.centre, x.radius)?;
            sec.q = sec.pts[1];
            Some(Profile::plain(sec))
        };
        let mut s: Vec<f64> = (0..=GRID)
            .map(|k| length * k as f64 / GRID as f64)
            .collect();
        if path.closed {
            s.pop();
        }
        skin(&make, s, path.closed.then_some(length), false)
    };
    let skins = [half(0).map_err(ball)?, half(1).map_err(ball)?];
    let folded = SheetFilletError::Folded;
    let mut strips = Vec::new();
    for s in &skins {
        let strip = grid_sheet(&[vec![s.surface.clone()]], path.closed, false);
        strips.push(strip.map_err(|_| folded.clone())?);
    }
    let round = join(&[&strips[0], &strips[1]], &JoinOptions::default())
        .map_err(SheetFilletError::Join)?
        .body;
    check_sheet(&round).map_err(|_| folded)?;
    let contacts = [0, 1].map(|side| Chain {
        curves: vec![skins[side].rows[0].clone()],
        closed: path.closed,
    });
    let (joined, faces) = if trim == [false; 2] {
        (None, Vec::new())
    } else {
        let sheets = sides.map(|s| s.sheet);
        let to = Chain {
            curves: vec![skins[0].rows[1].clone()],
            closed: path.closed,
        };
        let (sheet, faces) = trimmed(sheets, &[&round], &contacts, [&to; 2], trim)?;
        (Some(sheet), faces)
    };
    Ok(SheetFillet {
        round,
        contacts,
        joined,
        faces,
    })
}

#[cfg(test)]
mod tests {
    use super::super::sheets::SheetSide;
    use super::*;
    use crate::bspline::{coons, BsplineCurve};
    use crate::measure::sheet_properties;
    use std::f64::consts::PI;

    /// The rectangle from `a` along `u` and `v`; it looks along `u × v`.
    fn flat(a: DVec3, u: DVec3, v: DVec3) -> Solid {
        let line = |p: DVec3, q: DVec3| BsplineCurve::line_segment(p, q, 0.0, 1.0).unwrap();
        let sides = [
            line(a, a + u),
            line(a + v, a + u + v),
            line(a, a + v),
            line(a + u, a + u + v),
        ];
        let patch = coons(&sides[0], &sides[1], &sides[2], &sides[3]).unwrap();
        grid_sheet(&[vec![patch]], false, false).unwrap()
    }

    /// A rib 40 long with a top 10 wide at z = 0, its sides 30 deep and
    /// leaning outwards by `lean` on the way down.
    fn rib(lean: f64) -> [Solid; 3] {
        let long = DVec3::new(0.0, 40.0, 0.0);
        let down = |x: f64| DVec3::new(x * lean.tan(), 0.0, -1.0) * 30.0;
        [
            flat(DVec3::new(-5.0, 0.0, 0.0), long, down(-1.0)),
            flat(DVec3::new(5.0, 0.0, 0.0), long, down(1.0)),
            flat(DVec3::new(-5.0, 0.0, 0.0), DVec3::X * 10.0, long),
        ]
    }

    /// All three turned to the ball inside the rib.
    fn sides(rib: &[Solid; 3]) -> [SheetSide<'_>; 3] {
        let inside = DVec3::new(0.0, 20.0, -10.0);
        [0, 1, 2].map(|k| {
            let (p, n) = foot_beyond(&rib[k].faces[0], inside);
            SheetSide {
                sheet: &rib[k],
                face: 0,
                behind: n.dot(inside - p) < 0.0,
            }
        })
    }

    #[test]
    fn the_top_of_a_rib_is_replaced_by_a_round() {
        for (lean, r) in [
            (0.0, 5.0),
            (3f64.to_radians(), 5.268901),
            (-3f64.to_radians(), 4.744823),
        ] {
            let rib = rib(lean);
            let [a, b, m] = sides(&rib);
            let made = fillet_three([a, b], m, [true; 2]).unwrap();
            // The arc turns by a right angle and the lean on each side.
            let round = 2.0 * (0.5 * PI - lean) * r * 40.0;
            let area = sheet_properties(&made.round).unwrap().area;
            assert!((area - round).abs() < 1e-5 * round, "{area} for {round}");
            // The sides lose r tan(45° - lean / 2) of their depth.
            let depth = 30.0 / lean.cos() - r * (0.25 * PI - 0.5 * lean).tan();
            let whole = round + 2.0 * 40.0 * depth;
            let area = sheet_properties(&made.joined.unwrap()).unwrap().area;
            assert!((area - whole).abs() < 1e-5 * whole, "{area} for {whole}");
        }
    }
}
