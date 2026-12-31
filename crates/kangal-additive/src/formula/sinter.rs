// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of powder that gets dense in an oven
//! (docs/design/melting-and-sintering.md, "Sintering"): a body that creeps in
//! proportion to its stress and is pulled together by its surface (Skorohod,
//! Olevsky 1998). Free of others, along a bar under a pull, and as a bar on
//! two ends.

/// Part and oven.
pub struct Green<'a> {
    /// How much of it is solid at the start, 0 to 1.
    pub solid: f64,
    /// Seconds and K, rising in time.
    pub course: &'a [[f64; 2]],
    /// The viscosity of the solid at K, MPa·s.
    pub viscosity: &'a dyn Fn(f64) -> f64,
    /// The energy of its surface, N/mm.
    pub surface: f64,
    /// The size of its grains at the start, mm.
    pub grain: f64,
    /// How fast the third power of that size grows at K, mm³/s.
    pub grows: &'a dyn Fn(f64) -> f64,
    /// MPa along a bar, a pull above zero.
    pub pull: f64,
    pub span: Option<Span>,
}

/// A bar that lies on its two ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// mm, before the oven.
    pub length: f64,
    pub height: f64,
    /// Of the solid, N/mm³.
    pub weight: f64,
}

/// How it is at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Densified {
    /// s and K
    pub time: f64,
    pub warmth: f64,
    pub solid: f64,
    /// Logarithmic strains along the pull and across it.
    pub along: f64,
    pub across: f64,
    /// mm
    pub grain: f64,
    /// How far the middle of the span has sunk, mm.
    pub sag: f64,
}

/// Dense: the law goes no further.
const DENSE: f64 = 0.999;
/// The pores change by this part of themselves in a step at most.
const GENTLE: f64 = 0.02;
/// Steps for each stretch of the course at least, and in all at most.
const PIECES: usize = 200;
const MOST: usize = 2_000_000;

/// How the solid part of a porous body resists a change of shape and of size.
fn resists(r: f64) -> [f64; 2] {
    [r * r, 2.0 / 3.0 * r.powi(3) / (1.0 - r)]
}

/// What a bar resists a pull with, MPa·s.
fn bar(eta: f64, r: f64) -> f64 {
    let [phi, psi] = resists(r);
    1.0 / (1.0 / (3.0 * eta * phi) + 1.0 / (18.0 * eta * psi))
}

/// Solid part, strains along and across, sag.
type Rates = [f64; 4];

impl Green<'_> {
    pub fn is_sound(&self) -> bool {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let course = self.course;
        let rises = course.windows(2).all(|w| w[1][0] > w[0][0]);
        let speaks = |p: &[f64; 2]| {
            let grows = (self.grows)(p[1]);
            p[0].is_finite() && above(p[1]) && above((self.viscosity)(p[1])) && grows >= 0.0
        };
        let span = |s: &Span| above(s.length) && above(s.height) && s.weight >= 0.0;
        self.solid > 0.0
            && self.solid < DENSE
            && above(self.surface)
            && above(self.grain)
            && self.pull.is_finite()
            && course.len() > 1
            && rises
            && course.iter().all(speaks)
            && self.span.as_ref().is_none_or(span)
    }

    /// The pull of the surface of grains of `grain` mm, MPa.
    fn draws(&self, grain: f64) -> f64 {
        3.0 * self.surface / grain
    }

    fn rates(&self, y: &Rates, eta: f64, draws: f64) -> Rates {
        let r = y[0].min(DENSE);
        let [phi, psi] = resists(r);
        let size = (self.pull / 3.0 - draws * r * r) / (6.0 * eta * psi);
        let shape = self.pull / (6.0 * eta * phi);
        let (along, across) = (size + 2.0 * shape, size - shape);
        let solid = match y[0] < DENSE {
            true => -r * (along + 2.0 * across),
            false => 0.0,
        };
        // It gets shorter and lower as it shrinks, and as heavy as before.
        let sag = self.span.map_or(0.0, |s| {
            let q = (self.solid / r).cbrt();
            60.0 * s.weight * self.solid * s.length.powi(4)
                / (384.0 * bar(eta, r) * s.height * s.height * q)
        });
        [solid, along, across, sag]
    }

    /// The stress in a bar that is held at its length at the start, MPa.
    pub fn held(&self) -> f64 {
        let r = self.solid;
        let [_, psi] = resists(r);
        bar(1.0, r) * self.draws(self.grain) * r * r / (6.0 * psi)
    }

    /// The course of it, about `kept` moments and the last; `None`: a value
    /// makes no sense, or it takes too many steps.
    pub fn densified(&self, kept: usize) -> Option<Vec<Densified>> {
        if !self.is_sound() {
            return None;
        }
        let (start, end) = (self.course[0][0], self.course[self.course.len() - 1][0]);
        let every = (end - start) / kept.max(1) as f64;
        let mut now = Densified {
            time: start,
            warmth: self.course[0][1],
            solid: self.solid,
            along: 0.0,
            across: 0.0,
            grain: self.grain,
            sag: 0.0,
        };
        let mut out = vec![now];
        let mut steps = 0;
        for w in self.course.windows(2) {
            let [[from, cold], [to, hot]] = [w[0], w[1]];
            let warmth = |t: f64| cold + (hot - cold) * (t - from) / (to - from);
            let longest = (to - from) / PIECES as f64;
            let mut t = from;
            while t < to {
                steps += 1;
                if steps > MOST {
                    return None;
                }
                // The pores go by this part of themselves in a second.
                let quick = |t: f64| 0.75 * self.draws(now.grain) / (self.viscosity)(warmth(t));
                let next = (t + longest).min(to);
                let quickest = quick(t).max(quick(next));
                let mut dt = longest.min(GENTLE / quickest);
                // The last one ends where the stretch ends.
                if t + 1.000_001 * dt >= to {
                    dt = to - t;
                }
                now = self.step(&now, dt, &warmth);
                t = if t + dt >= to { to } else { t + dt };
                now.time = t;
                now.warmth = warmth(t);
                let due = out.last().is_none_or(|o| t >= o.time + every);
                if due && t < end {
                    out.push(now);
                }
            }
        }
        out.push(now);
        Some(out)
    }

    /// A step of Runge and Kutta.
    fn step(&self, now: &Densified, dt: f64, warmth: &dyn Fn(f64) -> f64) -> Densified {
        let start = [now.solid, now.along, now.across, now.sag];
        let cube = now.grain.powi(3);
        let grown = |part: f64| {
            let middle = (self.grows)(warmth(now.time + 0.5 * part * dt));
            (cube + middle * part * dt).cbrt()
        };
        let at = |y: &Rates, part: f64| {
            let eta = (self.viscosity)(warmth(now.time + part * dt));
            self.rates(y, eta, self.draws(grown(part)))
        };
        let gone = |k: &Rates, part: f64| {
            let mut y = start;
            y.iter_mut().zip(k).for_each(|(y, k)| *y += part * dt * k);
            y
        };
        let a = at(&start, 0.0);
        let b = at(&gone(&a, 0.5), 0.5);
        let c = at(&gone(&b, 0.5), 0.5);
        let d = at(&gone(&c, 1.0), 1.0);
        let mut y = start;
        for (i, y) in y.iter_mut().enumerate() {
            *y += dt / 6.0 * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]);
        }
        Densified {
            solid: y[0].min(DENSE),
            along: y[1],
            across: y[2],
            sag: y[3],
            grain: grown(1.0),
            ..*now
        }
    }
}

impl Densified {
    /// A length after the oven for one before it, across the pull.
    pub fn length(&self) -> f64 {
        self.across.exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ETA: f64 = 15_000.0;

    fn run(end: f64, pull: f64, grows: f64, span: Option<Span>) -> Vec<Densified> {
        let own = Green {
            solid: 0.6,
            course: &[[0.0, 1500.0], [end, 1500.0]],
            viscosity: &|_| ETA,
            surface: 1.27e-3,
            grain: 1e-3,
            grows: &|_| grows,
            pull,
            span,
        };
        own.densified(50).unwrap()
    }

    fn last(all: &[Densified]) -> Densified {
        *all.last().unwrap()
    }

    #[test]
    fn free_powder_gets_dense_as_the_closed_form_says() {
        for (time, want) in [
            (600.0, 0.643_203_873),
            (1800.0, 0.716_116_328),
            (3600.0, 0.798_525_153),
            (7200.0, 0.898_519_715),
        ] {
            let own = last(&run(time, 0.0, 0.0, None));
            assert!((own.solid - want).abs() < 1e-7, "{} for {want}", own.solid);
            assert!((own.length() - (0.6 / own.solid).cbrt()).abs() < 1e-7);
        }
        let all = run(3600.0, 0.0, 0.0, None);
        assert!((last(&all).length() - 0.909_119_312).abs() < 1e-7);
        assert!((40..=60).contains(&all.len()), "{}", all.len());
    }

    #[test]
    fn a_pull_makes_it_longer_and_keeps_it_open() {
        let pulled = last(&run(1800.0, 1.0, 0.0, None));
        let pressed = last(&run(1800.0, -1.0, 0.0, None));
        for (got, want) in [
            (pulled.solid, 0.695_045_049),
            (pulled.along, 0.046_450_354),
            (pulled.across, -0.096_748_680),
            (pressed.solid, 0.734_511_402),
            (pressed.along, -0.156_748_826),
            (pressed.across, -0.022_763_519),
        ] {
            assert!((got - want).abs() < 1e-6, "{got} for {want}");
        }
    }

    #[test]
    fn grains_that_grow_slow_it_down() {
        // 2e-3 µm³/s.
        let own = last(&run(3600.0, 0.0, 2e-12, None));
        assert!((own.solid - 0.741_898_272).abs() < 1e-5, "{}", own.solid);
        assert!((own.grain - 2.016_530e-3).abs() < 1e-8);
    }

    #[test]
    fn a_bar_on_two_ends_sinks_by_its_weight() {
        let span = Span {
            length: 40.0,
            height: 2.0,
            weight: 7.9e-9 * 9810.0,
        };
        let all = run(3600.0, 0.0, 0.0, Some(span));
        assert!((last(&all).sag - 0.876_880).abs() < 1e-4);
        let first = run(1.0, 0.0, 0.0, Some(span));
        assert!((last(&first).sag / 3.348_722e-4 - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_bar_that_may_not_shrink_is_pulled() {
        let own = Green {
            solid: 0.6,
            course: &[[0.0, 1500.0], [1.0, 1500.0]],
            viscosity: &|_| ETA,
            surface: 1.27e-3,
            grain: 1e-3,
            grows: &|_| 0.0,
            pull: 0.0,
            span: None,
        };
        assert!((own.held() - 0.587_829).abs() < 1e-6);
        assert!((bar(ETA, 0.6) - 13_885.714).abs() < 1e-3);
    }

    #[test]
    fn dense_is_the_end() {
        let own = last(&run(1e6, 0.0, 0.0, None));
        assert!((own.solid - DENSE).abs() < 1e-9);
        let bad = Green {
            solid: 1.0,
            course: &[[0.0, 1500.0], [1.0, 1500.0]],
            viscosity: &|_| ETA,
            surface: 1.27e-3,
            grain: 1e-3,
            grows: &|_| 0.0,
            pull: 0.0,
            span: None,
        };
        assert!(bad.densified(10).is_none());
    }
}
