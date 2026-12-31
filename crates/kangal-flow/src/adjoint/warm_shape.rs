// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the weighted balances of the temperature change with the shape of the cells while flow
//! and temperature stay (docs/design/adjoint-flow.md, "Heat").

use super::settled::Settled;
use super::shape::{ByShape, Flat, Sides};
use super::tape::Tape;
use super::warm::{WarmBack, WarmSeeds, Warmth};
use crate::scheme::Ways;
use glam::{DMat3, DVec3};

/// A gradient as the first row of a matrix.
fn row(v: DVec3) -> DMat3 {
    super::back::outer(DVec3::X, v)
}

impl Warmth {
    pub fn by_shape(
        &self,
        of: &Settled,
        z: &[f64],
        (back, seeds): (&WarmBack, &WarmSeeds),
        out: &mut ByShape,
    ) {
        let cells = of.cells;
        let tape = Tape::default();
        for (i, a, b, _) in cells.inner() {
            tape.clear();
            let s = Sides::new(&tape, &cells.faces[i]);
            let [aside, along, .., wide, part] = back.faces[i];
            let spread = match &of.eddies {
                None => tape.num(self.conducts),
                Some(e) => {
                    (s.first * e.added(a) + s.second * e.added(b)) * self.by_eddies()
                        + self.conducts
                }
            };
            let up = self.comes_from(of, i);
            let step = if up == a { self.grad[a] } else { -self.grad[b] };
            let sum = s.flat.size.over(s.apart) * spread * wide
                + s.second * part
                + s.shift_to.along(self.grad[b] * aside)
                - s.shift_from.along(self.grad[a] * aside)
                + s.step.along(step * along);
            let by = tape.back(sum);
            let own = [s.area.of(&by), s.start.of(&by), s.end.of(&by)];
            out.faces[i].iter_mut().zip(own).for_each(|(o, v)| *o += v);
        }
        for (i, b) in cells.bounds.iter().enumerate() {
            tape.clear();
            let c = b.cell as usize;
            let (area, offset) = (tape.way(b.area), tape.way(b.offset));
            let volume = tape.num(cells.volume[c]);
            // As `BoundShape::new`.
            let flat = Flat::new(area);
            let square = offset.dot(flat.unit);
            let beside = offset - flat.unit.times(square);
            let apart = square.max(volume.over(flat.size) * 0.1);
            let shift = beside.no_longer(apart);
            let [shifted, lets, size] = back.pieces[i];
            let [spread, _, by_apart] = self.spread_at[i];
            let through = ((apart + -apart.v) * by_apart + spread).over(apart);
            let sum = through * lets
                + flat.size * (size + seeds.size[i])
                + shift.along(self.grad[c] * shifted);
            let by = tape.back(sum);
            out.bounds[i][0] += area.of(&by);
            out.bounds[i][1] += offset.of(&by);
            out.volume[c] += volume.of(&by);
        }
        // A heater makes so much in each m³.
        for (c, own) in out.volume.iter_mut().enumerate() {
            *own -= z[c] * self.made[c] / cells.volume[c];
        }
        let all = |v: &[f64]| -> Vec<DVec3> { v.iter().map(|v| DVec3::X * *v).collect() };
        let rise: Vec<DMat3> = self.grad.iter().map(|g| row(*g)).collect();
        let by: Vec<DMat3> = back.grad.iter().map(|g| row(*g)).collect();
        let mut ways = Ways::none(cells);
        let values = (&all(&self.t)[..], &all(&self.at)[..], &rise[..]);
        (self.gradient).back_ways(cells, values, &by, &mut ways);
        for (own, way) in out.faces.iter_mut().zip(&ways.faces) {
            own[1] += *way;
            own[2] -= *way;
        }
        for (own, way) in out.bounds.iter_mut().zip(&ways.bounds) {
            own[1] += *way;
        }
    }
}
