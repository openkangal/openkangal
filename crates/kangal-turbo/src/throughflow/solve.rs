// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds: whirl, energy and losses along the lines, the speeds at each station from the
//! balance of forces, and new lines from the shares of the flow.

use super::lines::{eased, runs, Run};
use super::{at_height, Found, LeavesRow, Medium, Place, Plan, Refused, Row, Station};
use glam::DVec2;
use std::f64::consts::TAU;

/// Rounds for the speeds of a station, whose density and losses hang on them.
const INNER: usize = 60;
/// A speed that still changes by more than this part in the last of them is none.
const RESTS: f64 = 1e-6;
/// Halvings of the speed at the hub.
const HALVES: usize = 50;

/// The state a medium has with this energy and these losses.
impl Medium {
    fn gas_constant(&self) -> f64 {
        match self {
            Medium::Liquid(_) => 0.0,
            Medium::Gas { cp, gamma } => cp * (gamma - 1.0) / gamma,
        }
    }

    /// Fills in what follows from the speeds, the energy and the losses. `from`: total
    /// pressure and temperature with no loss.
    fn fill(&self, p: &mut Place, from: [f64; 2]) {
        let motion = 0.5 * p.speed().powi(2);
        match *self {
            Medium::Liquid(density) => {
                p.density = density;
                p.total_pressure = density * (p.energy - p.lost);
                p.pressure = p.total_pressure - density * motion;
                (p.total_temperature, p.temperature) = (from[1], from[1]);
                p.mach = 0.0;
            }
            Medium::Gas { cp, gamma } => {
                let r = self.gas_constant();
                p.total_temperature = p.energy / cp;
                p.temperature = (p.energy - motion) / cp;
                p.total_pressure =
                    from[0] * (p.total_temperature / from[1]).powf(cp / r) * (-p.lost / r).exp();
                let part = (p.temperature / p.total_temperature).max(0.0);
                p.pressure = p.total_pressure * part.powf(cp / r);
                p.density = p.pressure / (r * p.temperature);
                p.mach = p.speed() / (gamma * r * p.temperature.max(1e-9)).sqrt();
            }
        }
    }

    /// The factor of the losses in the balance of forces.
    fn warmth(&self, p: &Place) -> f64 {
        match self {
            Medium::Liquid(_) => 1.0,
            Medium::Gas { .. } => p.temperature,
        }
    }

    /// The losses behind a row that turns with `speed`, from the place before it.
    fn losses(&self, before: &Place, speed: f64, part: f64) -> Option<f64> {
        let seen = before.through.hypot(before.seen(speed));
        Some(match *self {
            Medium::Liquid(_) => before.lost + 0.5 * part * seen * seen,
            Medium::Gas { cp, .. } => {
                let r = self.gas_constant();
                let still = before.temperature + 0.5 * seen * seen / cp;
                let ratio = (before.temperature / still).powf(cp / r);
                let left = 1.0 - part * (1.0 - ratio);
                (left > 0.0).then(|| before.lost - r * left.ln())?
            }
        })
    }
}

/// A station with its lines, as the rounds change them.
struct Now {
    /// The part of the height of each line.
    parts: Vec<f64>,
    places: Vec<Place>,
}

struct Rounds<'a> {
    plan: &'a Plan,
    now: Vec<Now>,
}

fn point(s: &Station, part: f64) -> DVec2 {
    s.hub.lerp(s.casing, part)
}

fn check(plan: &Plan) -> Result<(), Refused> {
    let bad = |what| Err(Refused::BadInput(what));
    let good = |v: f64| v.is_finite() && v > 0.0;
    match plan.medium {
        Medium::Liquid(d) if !good(d) => return bad("density"),
        Medium::Gas { cp, gamma } if !(good(cp) && gamma > 1.0 && gamma < 2.0) => {
            return bad("gas")
        }
        _ => {}
    }
    if !good(plan.flow) {
        return bad("flow");
    }
    if !(good(plan.comes.pressure) && good(plan.comes.temperature)) {
        return bad("total pressure or temperature");
    }
    if plan.stations.len() < 2 {
        return bad("number of stations");
    }
    if !(3..=401).contains(&plan.lines) || !good(plan.tolerance) {
        return bad("number of lines");
    }
    for s in &plan.stations {
        let along = s.casing - s.hub;
        if !(s.hub.is_finite() && s.casing.is_finite() && along.length() > 1e-9) {
            return bad("height of a station");
        }
        if s.hub.x < 0.0 || s.casing.x <= 0.0 {
            return bad("radius of a station");
        }
        if !(0.0..0.9).contains(&s.blocked) {
            return bad("blocked part");
        }
        if let Some(r) = &s.after {
            let steep = |v: &f64| !v.is_finite() || v.abs() > 1.5;
            if matches!(&r.leaves, LeavesRow::Angle(a) if a.iter().any(steep)) {
                return bad("angle behind a row");
            }
            if !r.speed.is_finite() || r.loss.iter().any(|l| !(0.0..1.0).contains(l)) {
                return bad("speed or loss of a row");
            }
        }
    }
    let apart = plan.stations.windows(2);
    let mut apart = apart.map(|w| point(&w[0], 0.5).distance(point(&w[1], 0.5)));
    if apart.any(|d| d < 1e-9) {
        return bad("way between two stations");
    }
    Ok(())
}

/// Goes round until the lines rest.
pub fn solve(plan: &Plan) -> Result<Found, Refused> {
    check(plan)?;
    let mut r = Rounds::begin(plan);
    let mut moved = f64::INFINITY;
    for round in 1..=plan.rounds {
        // The first one has straight lines and no speeds before it.
        let swings;
        [moved, swings] = r.round(round == 1)?;
        if swings > RESTS {
            moved = moved.max(swings);
        }
        if moved < plan.tolerance && round > 2 {
            return r.found(round, moved);
        }
    }
    // Where it would run back, that is why.
    r.found(plan.rounds, moved)?;
    Err(Refused::Unsettled(moved))
}

impl<'a> Rounds<'a> {
    /// Lines with equal shares of the area.
    fn begin(plan: &'a Plan) -> Rounds<'a> {
        let last = (plan.lines - 1) as f64;
        let now = (plan.stations.iter())
            .map(|s| {
                let (a, b) = (s.hub.x, s.casing.x);
                let parts: Vec<f64> = (0..plan.lines)
                    .map(|j| {
                        let share = j as f64 / last;
                        if (b - a).abs() < 1e-6 * b {
                            return share;
                        }
                        ((a * a + share * (b * b - a * a)).sqrt() - a) / (b - a)
                    })
                    .collect();
                let places = (parts.iter())
                    .map(|x| Place {
                        at: point(s, *x),
                        ..Place::default()
                    })
                    .collect();
                Now { parts, places }
            })
            .collect();
        Rounds { plan, now }
    }

    fn from(&self) -> [f64; 2] {
        [self.plan.comes.pressure, self.plan.comes.temperature]
    }

    /// All lines at all stations.
    fn runs(&self) -> Vec<Vec<Run>> {
        let by_line: Vec<Vec<Run>> = (0..self.plan.lines)
            .map(|j| {
                let points: Vec<DVec2> = self.now.iter().map(|s| s.places[j].at).collect();
                let speeds: Vec<f64> = self.now.iter().map(|s| s.places[j].through).collect();
                runs(&points, &speeds, self.plan.ends)
            })
            .collect();
        (0..self.now.len())
            .map(|i| by_line.iter().map(|l| l[i]).collect())
            .collect()
    }

    /// One round; how far a line would still go, over the height, and by what part a speed
    /// still changed.
    fn round(&mut self, first: bool) -> Result<[f64; 2], Refused> {
        let mut runs = self.runs();
        if first {
            // Straight lines all bend at a corner of the walls: later.
            runs.iter_mut().flatten().for_each(|r| {
                r.bend = 0.0;
                r.grows = 0.0;
            });
        }
        let mut wanted = Vec::with_capacity(self.now.len());
        let mut swings = 0.0f64;
        for i in 0..self.now.len() {
            let (new, off) = self.station(i, &runs[i], first)?;
            swings = swings.max(off);
            wanted.push(self.shares(i, &runs[i], &new));
            // Behind this one the next station reads what is whole now.
            let old = std::mem::replace(&mut self.now[i].places, new);
            let part = if first { 1.0 } else { self.ease(i) };
            for (p, o) in self.now[i].places.iter_mut().zip(&old) {
                p.through = o.through + part * (p.through - o.through);
            }
        }
        let mut moved = 0.0f64;
        for (i, wanted) in wanted.into_iter().enumerate() {
            let part = self.ease(i);
            let s = &self.plan.stations[i];
            let now = &mut self.now[i];
            for ((x, to), p) in now.parts.iter_mut().zip(wanted).zip(&mut now.places) {
                moved = moved.max((to - *x).abs());
                *x += part * (to - *x);
                p.at = point(s, *x);
            }
        }
        Ok([moved, swings])
    }

    fn ease(&self, i: usize) -> f64 {
        let s = &self.plan.stations;
        let height = s[i].hub.distance(s[i].casing);
        let step = |a: usize, b: usize| {
            let walls = [
                s[a].hub.distance(s[b].hub),
                s[a].casing.distance(s[b].casing),
            ];
            // Where one wall turns about a corner the middle tells.
            let middle = point(&s[a], 0.5).distance(point(&s[b], 0.5));
            walls.into_iter().fold(middle, f64::min).max(0.25 * middle)
        };
        let before = if i > 0 { step(i - 1, i) } else { f64::INFINITY };
        let after = if i + 1 < s.len() {
            step(i, i + 1)
        } else {
            f64::INFINITY
        };
        eased(height, before.min(after))
    }

    /// Whirl, energy and losses at station `i` for the speeds `now` there.
    fn brought(&self, i: usize, now: &[Place]) -> Result<Vec<Place>, Refused> {
        let plan = self.plan;
        let s = &plan.stations[i];
        let mut out = Vec::with_capacity(now.len());
        for (j, p) in now.iter().enumerate() {
            let x = self.now[i].parts[j];
            let mut p = *p;
            let r = p.at.x.max(1e-9);
            if i == 0 {
                p.around = at_height(plan.comes.whirl, x) / r;
                p.lost = 0.0;
                p.energy = match plan.medium {
                    Medium::Liquid(d) => plan.comes.pressure / d,
                    Medium::Gas { cp, .. } => cp * plan.comes.temperature,
                };
            } else {
                let before = &self.now[i - 1].places[j];
                let had = before.at.x * before.around;
                let (whirl, energy, lost) = match &s.after {
                    None => (had, before.energy, before.lost),
                    Some(row) => {
                        let whirl = match row.leaves {
                            LeavesRow::Whirl(k) => at_height(k, x),
                            LeavesRow::Angle(a) => {
                                r * (row.speed * r + p.through * at_height(a, x).tan())
                            }
                        };
                        let part = at_height(row.loss, x).max(0.0);
                        let lost = (plan.medium.losses(before, row.speed, part))
                            .ok_or(Refused::BadInput("loss of a row"))?;
                        (whirl, before.energy + row.speed * (whirl - had), lost)
                    }
                };
                p.around = whirl / r;
                (p.energy, p.lost) = (energy, lost);
            }
            out.push(p);
        }
        Ok(out)
    }

    /// The speeds at a station that balance and let the whole flow through, and by what part
    /// they changed at last.
    fn station(&self, i: usize, runs: &[Run], first: bool) -> Result<(Vec<Place>, f64), Refused> {
        let plan = self.plan;
        let mut now = self.now[i].places.clone();
        if first {
            // As fast as an even stream of the density in front.
            let s = &plan.stations[i];
            let area =
                TAU * 0.5 * (s.hub.x + s.casing.x) * s.hub.distance(s.casing) * (1.0 - s.blocked);
            let density = match (plan.medium, i) {
                (Medium::Liquid(d), _) => d,
                (Medium::Gas { .. }, 0) => {
                    plan.comes.pressure / (plan.medium.gas_constant() * plan.comes.temperature)
                }
                _ => {
                    let before = &self.now[i - 1].places;
                    before.iter().map(|p| p.density).sum::<f64>() / before.len() as f64
                }
            };
            let speed = plan.flow / (density * area);
            now.iter_mut().for_each(|p| p.through = speed);
        }
        let mut off = f64::INFINITY;
        for _ in 0..INNER {
            now = self.brought(i, &now)?;
            now.iter_mut()
                .for_each(|p| plan.medium.fill(p, self.from()));
            let new = self.balanced(i, &now, runs)?;
            off = 0.0;
            for (p, v) in now.iter_mut().zip(&new) {
                off = off.max((v - p.through).abs() / v.abs().max(1e-9));
                p.through = *v;
            }
            if off < 1e-10 {
                break;
            }
        }
        now = self.brought(i, &now)?;
        now.iter_mut()
            .for_each(|p| plan.medium.fill(p, self.from()));
        Ok((now, off))
    }

    /// The places of a station whose line at the hub carries `hub`, `Vm²/2`. Each next line
    /// follows from the balance with the one before it. Behind a row that turns the fluid to an
    /// angle the whirl goes with the speed, so both are found at once: put in one after the
    /// other they swing ever wider where the angle is steep.
    fn march(&self, i: usize, now: &[Place], runs: &[Run], hub: f64) -> Vec<Place> {
        let s = &self.plan.stations[i];
        let e = (s.casing - s.hub).normalize();
        // Radius times whirl is `fixed + by * Vm`, the energy `rest + turns` times that.
        let (turns, angle) = match &s.after {
            Some(Row {
                speed,
                leaves: LeavesRow::Angle(a),
                ..
            }) if i > 0 => (*speed, Some(*a)),
            _ => (0.0, None),
        };
        let whirl = |j: usize| {
            let r = now[j].at.x;
            match angle {
                Some(a) => (turns * r * r, r * at_height(a, self.now[i].parts[j]).tan()),
                None => (r * now[j].around, 0.0),
            }
        };
        let rest = |j: usize| now[j].energy - turns * now[j].at.x * now[j].around;
        let place = |j: usize, through: f64, moment: f64| Place {
            through,
            around: moment / now[j].at.x.max(1e-9),
            energy: rest(j) + turns * moment,
            ..now[j]
        };
        let mut out = Vec::with_capacity(now.len());
        let mut half = hub;
        let mut had = 0.0;
        for j in 0..now.len() {
            let (fixed, by) = whirl(j);
            if j == 0 {
                let v = (2.0 * hub).max(0.0).sqrt();
                had = fixed + by * v;
                out.push(place(j, v, had));
                continue;
            }
            let (p, q) = (&now[j - 1], &now[j]);
            let step = p.at.distance(q.at);
            let mean = |of: &dyn Fn(usize) -> f64| 0.5 * (of(j - 1) + of(j));
            // Along the line of the station: how much the bend and the growing speed push.
            let bend = mean(&|k| {
                let m = runs[k].along;
                let left = DVec2::new(m.y, -m.x);
                runs[k].bend * left.dot(e)
            });
            let grows = mean(&|k| now[k].through * runs[k].grows * runs[k].along.dot(e));
            let warmth = 0.5 * (self.plan.medium.warmth(p) + self.plan.medium.warmth(q));
            let squares = (p.at.x * p.at.x + q.at.x * q.at.x).max(1e-18);
            let push = rest(j) - rest(j - 1) - warmth * (q.lost - p.lost) + grows * step;
            let bent = (bend * step).clamp(-0.9, 0.9);
            // `a v² + 2 b v + c = 0`.
            let a = 0.5 * (1.0 - bent) + by * by / squares;
            let b = 0.5 * by * (2.0 * fixed / squares - turns);
            let c = (fixed * fixed - had * had) / squares
                - turns * (fixed - had)
                - half * (1.0 + bent)
                - push;
            let under = b * b - a * c;
            let v = if under >= 0.0 {
                ((under.sqrt() - b) / a).max(0.0)
            } else {
                0.0
            };
            // Below 0: what is lacking for this line to move at all.
            half = if v > 0.0 {
                0.5 * v * v
            } else {
                -c / (1.0 - bent)
            };
            had = fixed + by * v;
            out.push(place(j, v, had));
        }
        out
    }

    /// What passes, kg/s, in each strip between two lines.
    fn passes(&self, i: usize, now: &[Place], runs: &[Run]) -> Vec<f64> {
        let s = &self.plan.stations[i];
        let e = (s.casing - s.hub).normalize();
        let each: Vec<f64> = (now.iter().zip(runs))
            .map(|(p, run)| {
                let mut p = *p;
                self.plan.medium.fill(&mut p, self.from());
                let square = run.along.y * e.x - run.along.x * e.y;
                let density = if p.temperature > 0.0 { p.density } else { 0.0 };
                density * p.through * square.abs() * p.at.x
            })
            .collect();
        (1..now.len())
            .map(|j| {
                let step = now[j - 1].at.distance(now[j].at);
                TAU * (1.0 - s.blocked) * 0.5 * (each[j - 1] + each[j]) * step
            })
            .collect()
    }

    /// The speeds along the lines.
    fn balanced(&self, i: usize, now: &[Place], runs: &[Run]) -> Result<Vec<f64>, Refused> {
        let flow = |hub: f64| -> f64 {
            let all = self.passes(i, &self.march(i, now, runs, hub), runs);
            all.iter().sum()
        };
        let wanted = self.plan.flow;
        let mean = now.iter().map(|p| p.through).sum::<f64>() / now.len() as f64;
        let mut step = (0.5 * mean * mean).max(1e-9) * 0.05;
        let (mut low, mut high) = (0.0, 0.0);
        let mut most = flow(low);
        while most < wanted {
            low = high;
            high += step;
            step *= 1.3;
            let next = flow(high);
            if next < most {
                // Past the speed of sound: the largest flow lies near here.
                let start = (low - step).max(0.0);
                let (mut a, mut b) = (start, high);
                for _ in 0..HALVES {
                    let (c, d) = (a + 0.382 * (b - a), a + 0.618 * (b - a));
                    if flow(c) < flow(d) {
                        a = c;
                    } else {
                        b = d;
                    }
                }
                let top = 0.5 * (a + b);
                most = flow(top);
                if most < wanted {
                    return Err(Refused::Choked(i, most));
                }
                (low, high) = (start, top);
                break;
            }
            most = next;
            if !most.is_finite() || high > 1e12 {
                return Err(Refused::BadInput("state of the fluid"));
            }
        }
        for _ in 0..HALVES {
            let middle = 0.5 * (low + high);
            if flow(middle) < wanted {
                low = middle;
            } else {
                high = middle;
            }
        }
        let hub = 0.5 * (low + high);
        let own = self.march(i, now, runs, hub);
        Ok(own.iter().map(|p| p.through).collect())
    }

    /// Where the lines of equal shares of the flow pass a station.
    fn shares(&self, i: usize, runs: &[Run], now: &[Place]) -> Vec<f64> {
        let strips = self.passes(i, now, runs);
        let whole: f64 = strips.iter().sum();
        let parts = &self.now[i].parts;
        let mut sums = vec![0.0];
        for s in &strips {
            sums.push(sums[sums.len() - 1] + s / whole);
        }
        let last = parts.len() - 1;
        (0..parts.len())
            .map(|j| {
                if j == 0 || j == last {
                    return parts[j];
                }
                let share = j as f64 / last as f64;
                let k = sums.partition_point(|s| *s <= share).clamp(1, last);
                let within = (share - sums[k - 1]) / (sums[k] - sums[k - 1]).max(1e-300);
                parts[k - 1] + within * (parts[k] - parts[k - 1])
            })
            .collect()
    }

    fn found(self, rounds: usize, moved: f64) -> Result<Found, Refused> {
        for (i, s) in self.now.iter().enumerate() {
            if let Some(j) = s.places.iter().position(|p| p.through <= 0.0) {
                return Err(Refused::RunsBack(i, s.parts[j]));
            }
        }
        Ok(Found {
            places: self.now.into_iter().map(|s| s.places).collect(),
            rounds,
            moved,
        })
    }
}
