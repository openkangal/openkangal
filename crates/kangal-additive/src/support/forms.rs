// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forms of supports as numbers: how far a place is outside them.

use super::tree::{grow, Branch};
use super::zone::{Room, Zone};
use super::{Form, Rules, Shape};
use crate::PrintError;
use glam::DVec3;
use kangal_voxel::{Dense, Frame};

pub(super) struct Field<'a> {
    shape: &'a Shape,
    rules: &'a Rules,
    zone: &'a Zone<'a>,
    /// The trees, already read for each cube.
    trees: Option<Dense<f32>>,
    pub slender: usize,
}

/// How far `x` is from the nearest middle of a row of pieces `pitch` long.
fn from_middle(x: f64, pitch: f64) -> f64 {
    ((x / pitch).rem_euclid(1.0) - 0.5).abs() * pitch
}

impl<'a> Field<'a> {
    pub fn new(
        shape: &'a Shape,
        rules: &'a Rules,
        zone: &'a Zone<'a>,
        frame: Frame,
    ) -> Result<Field<'a>, PrintError> {
        let (trees, slender) = match shape.form {
            Form::Trees => {
                let (all, slender) = grow(zone, shape, rules)?;
                (Some(drawn(&all, zone, frame)?), slender)
            }
            _ => (None, 0),
        };
        Ok(Field {
            shape,
            rules,
            zone,
            trees,
            slender,
        })
    }

    /// How far `p`, in the part, is outside the supports, mm; below 0
    /// inside.
    pub fn at(&self, p: DVec3) -> f64 {
        let q = self.zone.grid.there(p);
        if let Some(trees) = &self.trees {
            // They keep their distance themselves, but for the necks.
            let own = trees.frame().cube_at(p).map(|at| trees.get(at));
            let own = own.map_or(f64::MAX, f64::from);
            return own.max(-q.z);
        }
        let outside = self.zone.outside(q);
        // Far out nothing else matters.
        if outside > self.shape.pitch {
            return outside;
        }
        let Some(room) = self.zone.room_at(q) else {
            return outside.max(0.5 * self.zone.grid.frame.cell);
        };
        let form = match self.shape.form {
            Form::Lattice => self.lattice(q, &room),
            _ => self.walls(q, &room),
        };
        form.max(outside)
            .max(self.beside(q, &room))
            .max(self.in_gap(&room))
    }

    /// The way to where a support ends at the part, which lies the gap before
    /// it; below 0 in the gap.
    fn to_end(&self, room: &Room) -> f64 {
        let above = room.above - self.rules.above;
        match room.on_plate {
            true => above,
            false => above.min(room.below - self.rules.below),
        }
    }

    /// Above 0 in the gaps asked for above and below; without one a neck goes
    /// a little into the part.
    fn in_gap(&self, room: &Room) -> f64 {
        let r = self.rules;
        let above = (r.above > 0.0).then_some(r.above - room.above);
        let below = (r.below > 0.0 && !room.on_plate).then_some(r.below - room.below);
        above.into_iter().chain(below).fold(f64::MIN, f64::max)
    }

    /// Above 0 where it comes too near to the part beside it. At the ends of
    /// its column it is meant to touch.
    fn beside(&self, q: DVec3, room: &Room) -> f64 {
        let reach = self.shape.neck_height.max(1.5 * self.shape.gap);
        let near = self.rules.above.max(self.rules.below);
        match self.to_end(room) < reach + near {
            true => f64::MIN,
            false => self.shape.gap - self.zone.from_part(q),
        }
    }

    /// 0 at the part, 1 from the end of the neck on.
    fn along_neck(&self, room: &Room) -> f64 {
        (self.to_end(room) / self.shape.neck_height).clamp(0.0, 1.0)
    }

    /// Two rows of walls that cross; where they meet the part only teeth
    /// are left of them.
    fn walls(&self, q: DVec3, room: &Room) -> f64 {
        let s = self.shape;
        let along = self.along_neck(room);
        // A whole number of teeth between two walls.
        let teeth = s.pitch / (s.pitch / (3.0 * s.neck)).floor().max(1.0);
        let wide = 0.5 * (s.neck + along * (teeth - s.neck));
        let wall = |across: f64, on: f64| {
            let own = from_middle(across, s.pitch) - 0.5 * s.thick;
            match along < 1.0 {
                true => own.max(from_middle(on, teeth) - wide),
                false => own,
            }
        };
        wall(q.x, q.y).min(wall(q.y, q.x))
    }

    /// The four diagonals of cells `√2` as high as wide, so that every strut
    /// stands at 45°; thinner towards the part.
    fn lattice(&self, q: DVec3, room: &Room) -> f64 {
        let s = self.shape;
        let cell = DVec3::new(s.pitch, s.pitch, s.pitch * 2f64.sqrt());
        let c = (q / cell - (q / cell).floor() - DVec3::splat(0.5)) * cell;
        let strut = [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]].map(|[x, y]| {
            let d = (cell * DVec3::new(x, y, 1.0)).normalize();
            (c - d * c.dot(d)).length()
        });
        let radius = 0.5 * (s.neck + self.along_neck(room) * (s.thick - s.neck));
        strut.into_iter().fold(f64::MAX, f64::min) - radius
    }
}

/// The branches read for each cube of `frame`.
fn drawn(all: &[Branch], zone: &Zone, frame: Frame) -> Result<Dense<f32>, PrintError> {
    let more = 2.0 * frame.cell;
    let mut out = Dense::filled(frame, more as f32)?;
    for b in all {
        let [lo, hi] = b.bounds(more);
        // The box of its turned box in the part.
        let corners = (0..8).map(|n| {
            let pick = |a: usize| if n >> a & 1 == 1 { hi[a] } else { lo[a] };
            zone.back(DVec3::new(pick(0), pick(1), pick(2)))
        });
        let (lo, hi) = corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        let place = |p: DVec3, a: usize| frame.local(p)[a].clamp(0.0, frame.dims[a] as f64 - 1.0);
        let range = |a: usize| place(lo, a) as usize..=place(hi, a).ceil() as usize;
        for k in range(2) {
            for j in range(1) {
                for i in range(0) {
                    let at = [i, j, k];
                    let q = zone.grid.there(frame.centre(at));
                    let own = b.outside(q) as f32;
                    if own < out.get(at) {
                        out.set(at, own);
                    }
                }
            }
        }
    }
    Ok(out)
}
