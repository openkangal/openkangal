// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the weighted sum of the balances changes with the shape of the cells while
//! velocity and pressure stay as they are: by volume, area of a face, and the way from
//! the centre of a cell to it. Since the settled flow balances and the weights are those
//! under which nothing else counts, this is how the result changes with the shape.

use super::back::{Between, Each, Seeds};
use super::eddies::{row, Eddies, Stir};
use super::settled::Settled;
use super::tape::{Num, Tape, Way};
use crate::mesh::{Bound, Face};
use crate::scheme::Ways;
use crate::solve::{Lead, Meets};
use glam::{DMat3, DVec3};

/// How the result changes with the numbers of a [`crate::Mesh`].
pub(super) struct ByShape {
    pub volume: Vec<f64>,
    /// With area, start and end of each face between cells.
    pub faces: Vec<[DVec3; 3]>,
    /// With area and offset of each piece of the boundary.
    pub bounds: Vec<[DVec3; 2]>,
    /// With the place of the middle of each cell, and of each piece of the boundary, where
    /// more than the ways between them counts; empty: nowhere.
    pub centre: Vec<DVec3>,
    pub places: Vec<DVec3>,
}

/// A direction and size of a face on the tape.
pub(super) struct Flat<'t> {
    pub size: Num<'t>,
    pub unit: Way<'t>,
}

impl<'t> Flat<'t> {
    pub fn new(area: Way<'t>) -> Flat<'t> {
        let size = area.length();
        Flat {
            size,
            unit: area.over(size),
        }
    }
}

/// A face between two cells on the tape, as `FaceShape::new` makes it.
pub(super) struct Sides<'t> {
    pub area: Way<'t>,
    pub start: Way<'t>,
    pub end: Way<'t>,
    pub flat: Flat<'t>,
    pub step: Way<'t>,
    pub apart: Num<'t>,
    pub first: Num<'t>,
    pub second: Num<'t>,
    pub shift_from: Way<'t>,
    pub shift_to: Way<'t>,
}

impl<'t> Sides<'t> {
    pub fn new(tape: &'t Tape, f: &Face) -> Sides<'t> {
        let (area, start, end) = (tape.way(f.area), tape.way(f.start), tape.way(f.end));
        let flat = Flat::new(area);
        let (near, far) = (start.dot(flat.unit), -end.dot(flat.unit));
        let step = start - end;
        let apart = (near + far).max(step.length() * 0.2);
        let second = near.over(near + far).at_least(0.1).at_most(0.9);
        Sides {
            first: -second + 1.0,
            shift_from: (start - flat.unit.times(near)).no_longer(apart),
            shift_to: (end + flat.unit.times(far)).no_longer(apart),
            area,
            start,
            end,
            flat,
            step,
            apart,
            second,
        }
    }
}

/// `v + turn * way`, times a vector `l` that does not change.
fn carried_on<'t>(tape: &'t Tape, l: DVec3, v: DVec3, turn: DMat3, way: Way<'t>) -> Num<'t> {
    tape.num(l.dot(v)) + way.along(turn.transpose() * l)
}

impl Settled<'_> {
    /// `given`: the result itself takes the pull at a wall and the pressure on it times
    /// their areas along this direction, piece by piece.
    pub fn by_shape(
        &self,
        by: &Each,
        seeds: &Seeds,
        given: &[DVec3],
        mid: &Between,
        steady_flow: &[bool],
    ) -> ByShape {
        let cells = self.cells;
        let tape = Tape::default();
        // Before a part of it is taken, as `mid` tells it.
        let slope = (self.slopes).pressure(cells, &self.state.p, &self.state.p_at);
        let ways = self.slopes.back_ways(
            cells,
            &self.state,
            (&self.turn, &slope),
            (&mid.turn, &mid.slope),
        );
        let mut out = ByShape {
            volume: (0..cells.count())
                .map(|i| -mid.push[i].dot(self.push[i]) / cells.volume[i])
                .collect(),
            faces: Vec::with_capacity(cells.faces.len()),
            bounds: Vec::with_capacity(cells.bounds.len()),
            centre: Vec::new(),
            places: Vec::new(),
        };
        for (i, f) in cells.faces.iter().enumerate() {
            tape.clear();
            let more = seeds.flux.get(i).copied().unwrap_or(0.0);
            let mut d = self.face(&tape, i, f, (by, more), mid);
            d[1] += ways.faces[i];
            d[2] -= ways.faces[i];
            out.faces.push(d);
        }
        // Of the openings with a volume per second that is known, by place: how the result
        // changes with their speed, and their area.
        let mut speeds: std::collections::BTreeMap<crate::Place, (f64, f64)> = Default::default();
        for (i, b) in cells.bounds.iter().enumerate() {
            tape.clear();
            let (mut d, volume, speed) = self.bound(&tape, i, b, by, seeds, given[i], mid);
            d[1] += ways.bounds[i];
            out.volume[b.cell as usize] += volume;
            out.bounds.push(d);
            if steady_flow[i] {
                let s = speeds.entry(b.place).or_default();
                *s = (s.0 + speed, s.1 + b.area.length());
            }
        }
        for (i, b) in cells.bounds.iter().enumerate() {
            if let (true, Some((speed, area))) = (steady_flow[i], speeds.get(&b.place)) {
                out.bounds[i][0] -= b.area.normalize() * (speed / area);
            }
        }
        out.centre = vec![DVec3::ZERO; cells.count()];
        out.places = vec![DVec3::ZERO; cells.bounds.len()];
        self.lead_ways(mid, &mut out);
        self.wall_ways(by, seeds, given, mid, &mut out);
        if let (Some(e), Some(stir)) = (&self.eddies, &mid.stir) {
            self.stir_ways(e, stir, by, &mut out);
        }
        out
    }

    /// `more`: what else hangs on the flow through it.
    fn face(
        &self,
        tape: &Tape,
        i: usize,
        f: &Face,
        (by, more): (&Each, f64),
        mid: &Between,
    ) -> [DVec3; 3] {
        let (a, b) = (f.from as usize, f.to as usize);
        let (u, p) = (&self.state.u, &self.state.p);
        let density = self.fluid.density;
        let Sides {
            area,
            start,
            end,
            flat,
            step,
            apart,
            first,
            second,
            shift_from,
            shift_to,
        } = Sides::new(tape, f);
        let (ta, tb) = (self.turn[a], self.turn[b]);
        let (la, lb) = (by.u[a], by.u[b]);

        // Friction.
        let wide = flat.size.over(apart);
        let viscosity = match &self.eddies {
            None => tape.num(self.viscosity[i]),
            Some(e) => first * e.added(a) + second * e.added(b) + self.fluid.viscosity,
        };
        let rub = wide * viscosity;
        let l = la - lb;
        let slides = tape.num(l.dot(u[a] - u[b])) - shift_to.along(tb.transpose() * l)
            + shift_from.along(ta.transpose() * l);
        let mut sum = rub * slides;
        let mut through = more;
        if let (Some(e), Some(stir)) = (&self.eddies, &mid.stir) {
            let mean = first * area.along(ta * l) + second * area.along(tb * l);
            sum = sum - mean * viscosity;
            // What `k` and `omega` pass each other; what the flow carries hangs on it alone.
            for which in 0..2 {
                let more = e.weight(&by.stirs, which, b) - e.weight(&by.stirs, which, a);
                let aside = shift_to.along(row(&e.rise[b], which))
                    - shift_from.along(row(&e.rise[a], which));
                let own = e.across(which, (a, b), &self.cells.face[i]);
                let passes = match own.limited {
                    Some(_) => tape.num(own.straight + own.aside),
                    None => aside + own.straight,
                };
                let spreads = first * e.spread(which, a) + second * e.spread(which, b);
                sum = sum + wide * spreads * passes * more;
            }
            through += stir.flux[i];
        }

        // What is carried: the value at the face times weights.
        let straight = |l: DVec3| {
            first * carried_on(tape, l, u[a], ta, shift_from)
                + second * carried_on(tape, l, u[b], tb, shift_to)
        };
        let (_, carries) = self.carried(i);
        if let Some(w) = self.straight {
            for (c, l) in carries.iter().zip([la, -lb]) {
                let l = l * c.seen;
                let (up, turn, way) = if c.first {
                    (a, ta, start)
                } else {
                    (b, tb, end)
                };
                let part = (1.0 - w) * self.counts[up];
                sum = sum + straight(l) * w + way.along(turn.transpose() * l) * part;
            }
        }
        // The flow through the face.
        let flux = la.dot(carries[0].value - u[a]) - lb.dot(carries[1].value - u[b]) + by.p[a]
            - by.p[b]
            + through;
        let mean = Way([DVec3::X, DVec3::Y, DVec3::Z].map(straight));
        let push = [(a, first), (b, second)].map(|(c, part)| part * step.along(self.push[c]));
        let mut along = push[0] + push[1];
        if !self.force.is_empty() {
            along = along + start.along(self.force[a]) - end.along(self.force[b]);
        }
        let ease = first * self.ease[a] + second * self.ease[b];
        let pulls = tape.num(p[b] - p[a]) - along;
        let volume = area.dot(mean) - ease * flat.size.over(apart) * pulls;
        sum = sum + volume * (density * flux);

        // The pressure on the skins of both cells, less the forces as the faces feel them.
        let slope = [self.slope[a], self.slope[b]];
        let here = first * (shift_from.along(slope[0]) + p[a])
            + second * (shift_to.along(slope[1]) + p[b]);
        sum = sum + area.along(mid.skin[a] - mid.skin[b]) * here;
        if !self.force.is_empty() {
            let (fa, fb) = (self.force[a], self.force[b]);
            let whole = start.along(fa) - end.along(fb);
            let from = first * shift_from.along(fa) + second * (whole + shift_to.along(fb));
            sum = sum - area.along(mid.skin[a]) * from + area.along(mid.skin[b]) * (from - whole);
        }
        let back = tape.back(sum);
        [area.of(&back), start.of(&back), end.of(&back)]
    }

    /// Also how the result changes with the volume of the cell, and when the known speed at
    /// an opening grows by all of it.
    #[allow(clippy::too_many_arguments)]
    fn bound(
        &self,
        tape: &Tape,
        i: usize,
        b: &Bound,
        by: &Each,
        seeds: &Seeds,
        given: DVec3,
        mid: &Between,
    ) -> ([DVec3; 2], f64, f64) {
        let c = b.cell as usize;
        let (u, l) = (self.state.u[c], by.u[c]);
        let density = self.fluid.density;
        let turn = self.turn[c];
        let (area, offset) = (tape.way(b.area), tape.way(b.offset));
        // As `BoundShape::new`.
        let flat = Flat::new(area);
        let square = offset.dot(flat.unit);
        let aside = offset - flat.unit.times(square);
        let volume = tape.num(self.cells.volume[c]);
        let thin = volume.over(flat.size) * 0.1;
        let apart = square.max(thin);
        let shift = aside.no_longer(apart);
        let viscosity = self.rubbed(tape, i, (&flat, apart));
        let rub = flat.size.over(apart) * viscosity;
        let enters = self.enters(i);
        let speed = tape.num(1.0);
        // The pressure on the skin.
        let mut sum = area.along(mid.skin[c]) * self.state.p_at[i];
        if !self.edges.meets[i].is_free() {
            sum = sum + offset.along(self.slope[c]) * mid.p_at[i];
        }
        if !self.force.is_empty() {
            sum = sum - area.along(mid.skin[c]) * offset.along(self.force[c]);
        }
        match self.edges.meets[i] {
            Meets::Wall(v) => {
                // The pull on the wall counts in the balance, and in a force that is asked for.
                let past = u - v;
                let law = self.eddies.is_some();
                let (often, bent) = if self.cells.bound[i].square && !law {
                    (2.0, apart)
                } else {
                    (1.0, tape.num(0.0))
                };
                let pull = Way([DVec3::X, DVec3::Y, DVec3::Z].map(|e| {
                    let row = turn.transpose() * e;
                    (shift.along(row) + past.dot(e)) * often + flat.unit.along(row) * bent
                }));
                let l = l + given;
                let square = flat.unit.dot(pull) * flat.unit.along(l);
                sum = sum + rub * (pull.along(l) - square);
                sum = sum + area.along(given) * self.state.p_at[i];
                if let (Some(e), Some(stir)) = (&self.eddies, &mid.stir) {
                    sum = sum + e.wall_gives(tape, stir, i, c, (&flat, apart));
                    if let (Some(rub), Some(by)) = (&e.rubs[i], seeds.past.get(i)) {
                        sum = sum + changed(&flat, rub.past, rub.along) * *by;
                    }
                }
            }
            Meets::Slip => {
                let into = flat.unit.along(u);
                sum = sum + rub * 2.0 * into * flat.unit.along(l);
                // The velocity the gradient takes there.
                sum = sum - into * flat.unit.along(mid.u_at[i] + mid.ends[i]);
            }
            Meets::Velocity(v) => {
                let past = carried_on(tape, l, u, turn, shift) - speed * l.dot(v);
                sum = sum + rub * past;
                sum = sum + speed * (mid.u_at[i] + mid.ends[i]).dot(v);
                let through = area.along(v) * speed * density;
                sum = sum + through * (by.p[c] + seeds.q[i]);
                if enters > 0.0 {
                    // What enters grows with the area too.
                    sum = sum - through * (-speed * l.dot(v) + l.dot(u));
                    if let Some(e) = &self.eddies {
                        for which in 0..2 {
                            let z = e.weight(&by.stirs, which, c);
                            sum = sum - through * (z * (e.values[which][c] - e.brings[i][which]));
                        }
                    }
                }
            }
            Meets::Pressure(_) | Meets::Open(_) => {
                let q = self.state.flux_out[i];
                let jump = -offset.along(self.push[c]) + (self.state.p_at[i] - self.state.p[c]);
                let jump = if self.force.is_empty() {
                    jump
                } else {
                    jump - offset.along(self.force[c])
                };
                let volume = area.along(u) - flat.size.over(apart) * self.ease[c] * jump;
                sum = sum - volume * (density * by.q[i]);
                if q < 0.0 {
                    // It enters square to the opening.
                    let own = flat.unit.along(mid.ends[i]);
                    sum = sum + own.over(flat.size) * (q / density);
                }
                if self.draws[i] {
                    let into = tape.num(-q / density).over(flat.size);
                    sum = sum - into * into * (0.5 * density * mid.p_at[i]);
                }
            }
        }
        let back = tape.back(sum);
        let d = [area.of(&back), offset.of(&back)];
        (d, volume.of(&back), speed.of(&back))
    }
}

impl Settled<'_> {
    /// The viscosity at a piece of the boundary. At a wall it follows the law of the layer.
    fn rubbed<'t>(&self, tape: &'t Tape, i: usize, (flat, apart): (&Flat<'t>, Num<'t>)) -> Num<'t> {
        let own = tape.num(self.viscosity_at[i]);
        let (Some(e), Meets::Wall(_)) = (&self.eddies, self.edges.meets[i]) else {
            return own;
        };
        let Some(rub) = &e.rubs[i] else { return own };
        let [_, by_speed, by_apart] = rub.law.viscosity;
        own + changed(flat, rub.past, rub.along) * by_speed + (apart + -apart.v) * by_apart
    }

    /// Which part of the gradients counts hangs on the way to the face that decides.
    fn lead_ways(&self, mid: &Between, out: &mut ByShape) {
        let mut put = |lead: &Lead, by: DVec3| {
            let at = if lead.second { 2 } else { 1 };
            out.faces[lead.face as usize][at] += by;
        };
        for (i, lead) in self.leads.iter().enumerate() {
            if let Some(lead) = lead {
                put(lead, self.turn[i].transpose() * lead.on * mid.counts[i]);
            }
        }
        for (i, lead) in self.pressed.iter().enumerate() {
            if let Some(lead) = lead {
                put(lead, self.steep[i] * (lead.on.x * mid.rises[i]));
            }
        }
    }

    /// What the turbulence hangs on beside single faces: the size of the cells, the places
    /// its gradients are taken between, and the distance to the wall.
    fn stir_ways(&self, e: &Eddies, stir: &Stir, by: &Each, out: &mut ByShape) {
        let cells = self.cells;
        for (i, own) in out.volume.iter_mut().enumerate() {
            let [k, omega] = [0, 1].map(|w| e.weight(&by.stirs, w, i) * e.local[i].value[w]);
            *own += k + omega;
        }
        let both = e.values[0].iter().zip(&e.values[1]);
        let both: Vec<DVec3> = both.map(|(k, o)| DVec3::new(*k, *o, 0.0)).collect();
        let mut ways = Ways::none(cells);
        let none = vec![DVec3::ZERO; cells.bounds.len()];
        (e.gradient).back_ways(cells, (&both, &none, &e.rise), &stir.rise, &mut ways);
        for (own, way) in out.faces.iter_mut().zip(&ways.faces) {
            own[1] += *way;
            own[2] -= *way;
        }
        let tape = Tape::default();
        for (i, by) in stir.away.iter().enumerate() {
            let (away, piece) = e.away[i];
            if *by == 0.0 || piece == u32::MAX {
                continue;
            }
            tape.clear();
            let k = piece as usize;
            let b = &cells.bounds[k];
            let area = tape.way(b.area);
            let flat = Flat::new(area);
            if b.cell as usize == i {
                // As `BoundShape::new`.
                let (offset, volume) = (tape.way(b.offset), tape.num(cells.volume[i]));
                let far = offset.dot(flat.unit).max(volume.over(flat.size) * 0.1);
                let back = tape.back(far * *by);
                out.bounds[k][0] += area.of(&back);
                out.bounds[k][1] += offset.of(&back);
                out.volume[i] += volume.of(&back);
                continue;
            }
            // As `turbulence::away`: the piece as a disc of its size.
            let from = tape.way(cells.centre[i] - cells.centre[b.cell as usize] - b.offset);
            let square = from.dot(flat.unit);
            let aside = (from - flat.unit.times(square)).length();
            let beside = (aside - flat.size.sqrt() * 0.56).at_least(0.0);
            let far = (square * square + beside * beside).sqrt();
            // Held up by the least a cell can be away: nothing changes.
            if (far.v - away).abs() > 1e-6 * away {
                continue;
            }
            let back = tape.back(far * *by);
            out.bounds[k][0] += area.of(&back);
            out.centre[i] += from.of(&back);
            out.places[k] -= from.of(&back);
        }
    }
}

/// How much faster the fluid passes a piece that turns a little: 0 as it stands.
/// `past`: its velocity against the wall, `along`: the way it goes along the piece.
fn changed<'t>(flat: &Flat<'t>, past: DVec3, along: DVec3) -> Num<'t> {
    let into = flat.unit.along(past);
    // The part along the piece is all of it less the part into it.
    let slides = -(into * flat.unit.along(along));
    slides + -slides.v
}

impl Eddies {
    /// The rate and the energy a piece of a wall gives its cell, as far as they change with
    /// the shape of the piece.
    fn wall_gives<'t>(
        &self,
        tape: &'t Tape,
        stir: &Stir,
        i: usize,
        c: usize,
        (flat, apart): (&Flat<'t>, Num<'t>),
    ) -> Num<'t> {
        let (Some(rub), Some(cell)) = (&self.rubs[i], self.at_wall[c]) else {
            return tape.num(0.0);
        };
        let speed = changed(flat, rub.past, rub.along);
        let farther = apart + -apart.v;
        let mut out = tape.num(0.0);
        for (which, law) in [rub.law.omega, rub.law.makes].into_iter().enumerate() {
            let by = stir.from_wall[c][which] / rub.whole;
            // A mean over the pieces: a larger one counts more.
            out = out + flat.size * (by * (law[0] - cell[which]));
            let more = speed * law[1] + farther * law[2];
            out = out + more * (by * flat.size.v);
        }
        out
    }
}
