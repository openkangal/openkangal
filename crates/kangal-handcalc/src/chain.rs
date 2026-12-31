// SPDX-License-Identifier: AGPL-3.0-or-later
//! A chain of tolerances (docs/design/hand-calculation.md, "Chain of
//! tolerances"): sizes that add up to a gap, and what the gap can become.
//! Not a [`crate::Formula`]: it has as many inputs as the chain has sizes.
//!
//! Three answers, from the safest to the most likely:
//! - the worst case: every size at its bad limit at once;
//! - the likely spread: the root of the sum of squares, which takes the sizes
//!   for independent and centred between their limits;
//! - a draw of many parts, which needs no rule for how spreads add up.
//!
//! A size in a chain that turns a corner counts with a factor. Where the gap follows
//! its sizes on a bent line, [`Truth`] gives it for any sizes, and the ends and the
//! draw are taken from there (docs/design/tolerance-chain.md, "In space").
//!
//! Sources: Chase and Greenwood, "Design issues in mechanical tolerance
//! analysis", Manufacturing Review 1 (1988); Montgomery, Introduction to
//! Statistical Quality Control, natural tolerance limits.

/// How the parts lie between the limits of a size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Made {
    /// Bell-shaped about the middle, the limits three standard deviations
    /// off: 27 in 10 000 lie outside of them.
    #[default]
    Usual,
    /// Anywhere between the limits, each place as likely: parts that were
    /// sorted, or nothing is known of them.
    Even,
}

/// One size of the chain, mm or rad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub nominal: f64,
    /// The deviations from it.
    pub upper: f64,
    pub lower: f64,
    /// How much the gap grows with it: 1 for a size that lies along the gap and
    /// widens it, -1 for one that narrows it.
    pub effect: f64,
    /// The gap as measured has its nominal in it already ([`Truth::nominal`]).
    pub measured: bool,
    pub made: Made,
}

impl Size {
    fn effect_mm(&self) -> f64 {
        self.effect * self.nominal * f64::from(u8::from(!self.measured))
    }

    /// The most it moves the gap to either side.
    pub fn reach(&self) -> f64 {
        self.effect.abs() * self.half()
    }

    /// The middle between its limits, from its nominal.
    pub fn middle_off(&self) -> f64 {
        (self.upper + self.lower) / 2.0
    }

    /// The middle between its limits.
    pub fn middle(&self) -> f64 {
        self.nominal + (self.upper + self.lower) / 2.0
    }

    /// Half the way between its limits.
    pub fn half(&self) -> f64 {
        (self.upper - self.lower) / 2.0
    }

    /// The standard deviation of the parts.
    fn deviation(&self) -> f64 {
        match self.made {
            Made::Usual => self.half() / 3.0,
            Made::Even => self.half() / 3f64.sqrt(),
        }
    }

    fn sound(&self) -> bool {
        let all = [self.nominal, self.upper, self.lower, self.effect];
        all.iter().all(|v| v.is_finite()) && self.upper >= self.lower
    }
}

/// What the gap must keep to, mm; `None`: no limit on that side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wanted {
    pub least: Option<f64>,
    pub greatest: Option<f64>,
}

impl Wanted {
    pub fn is_none(&self) -> bool {
        self.least.is_none() && self.greatest.is_none()
    }

    fn keeps(&self, gap: f64) -> bool {
        self.least.is_none_or(|l| gap >= l) && self.greatest.is_none_or(|g| gap <= g)
    }
}

/// A gap that is known for any sizes.
#[derive(Clone, Copy)]
pub struct Truth<'a> {
    /// The gap with every measured size at its nominal.
    pub nominal: f64,
    /// The same with each size of the chain, in order, off its nominal by so much;
    /// `None`: the parts cannot be put together then. Sizes that are not measured
    /// are counted beside it.
    pub solved: &'a dyn Fn(&[f64]) -> Option<f64>,
    /// How far play in the joints lets the gap go to either side: with the sizes in
    /// the middle, and with the loosest ones.
    pub play: [f64; 2],
    /// How many products are drawn.
    pub drawn: usize,
}

/// The ends as they are, not as the straight line says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    /// By how much of the width of the band an end is off the straight line.
    pub off: f64,
    /// Every pair of limits was tried, not only the two bad corners.
    pub all_corners: bool,
    /// So many products could not be put together.
    pub failed: usize,
}

/// What a draw of products gave, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw {
    pub drawn: usize,
    pub least: f64,
    pub greatest: f64,
    /// The part of them, 0 to 1, whose gap is not as wanted.
    pub outside: f64,
}

/// What the gap can become, mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub nominal: f64,
    pub least: f64,
    pub greatest: f64,
    /// The middle it is likely to have, and how far 9973 of 10 000 products
    /// are off it at most; never more than the worst case.
    pub middle: f64,
    pub spread: f64,
    /// The part each size has in the likely spread, 0 to 1.
    pub shares: Vec<f64>,
    pub draw: Draw,
    /// For a gap known by [`Truth`].
    pub bent: Option<Bent>,
}

/// More sizes than these have only their two bad corners tried.
const ALL_CORNERS: usize = 10;

/// How many products are drawn where the sizes simply add up.
pub const DRAWN: usize = 100_000;

/// What `sizes` make of the gap; `None` without sizes, or when one is no
/// number or has its limits the wrong way round.
pub fn gap(sizes: &[Size], wanted: &Wanted) -> Option<Gap> {
    gap_of(sizes, wanted, None)
}

/// [`gap`] of a gap that is known for any sizes.
pub fn gap_of(sizes: &[Size], wanted: &Wanted, truth: Option<&Truth>) -> Option<Gap> {
    if sizes.is_empty() || !sizes.iter().all(Size::sound) {
        return None;
    }
    let sum = |f: &dyn Fn(&Size) -> f64| sizes.iter().map(f).sum::<f64>();
    let base = truth.map_or(0.0, |t| t.nominal);
    let nominal = base + sum(&Size::effect_mm);
    let middle = nominal + sum(&|s| s.effect * s.middle_off());
    let half = sum(&Size::reach);
    let squares: Vec<f64> = sizes
        .iter()
        .map(|s| (s.effect * s.deviation()).powi(2))
        .collect();
    let all: f64 = squares.iter().sum();
    let share = |v: &f64| if all > 0.0 { v / all } else { 0.0 };
    let mut out = Gap {
        nominal,
        least: middle - half,
        greatest: middle + half,
        middle,
        spread: (3.0 * all.sqrt()).min(half),
        shares: squares.iter().map(share).collect(),
        draw: draw(sizes, wanted, nominal, truth),
        bent: None,
    };
    if let Some(t) = truth {
        solve_ends(&mut out, sizes, t);
        let [usual, most] = t.play;
        out.spread += usual;
        out.least -= most;
        out.greatest += most;
    }
    Some(out)
}

/// The gap with the sizes off their nominals by `off`.
fn gap_at(sizes: &[Size], off: &[f64], nominal: f64, truth: Option<&Truth>) -> Option<f64> {
    let added = |measured: bool| -> f64 {
        let own = sizes
            .iter()
            .zip(off)
            .filter(|(s, _)| s.measured == measured);
        own.map(|(s, o)| s.effect * o).sum()
    };
    Some(match truth {
        None => nominal + added(false) + added(true),
        // What is beside the measured: its own sizes, all of them.
        Some(t) => nominal - t.nominal + added(false) + (t.solved)(off)?,
    })
}

/// Puts the ends where the parts really are at the limits of the sizes. The straight
/// line stays where they cannot be put together.
fn solve_ends(gap: &mut Gap, sizes: &[Size], truth: &Truth) {
    let at = |side: &dyn Fn(usize) -> bool| {
        let one = |(i, s): (usize, &Size)| if side(i) { s.upper } else { s.lower };
        let off: Vec<f64> = sizes.iter().enumerate().map(one).collect();
        gap_at(sizes, &off, gap.nominal, Some(truth))
    };
    let large = |i: usize| sizes[i].effect > 0.0;
    let mut found = vec![at(&|i| !large(i)), at(&large)];
    let all_corners = sizes.len() <= ALL_CORNERS;
    if all_corners {
        let corners = 0..1usize << sizes.len();
        found.extend(corners.map(|bits| at(&|i| bits >> i & 1 == 1)));
    }
    let failed = found.iter().filter(|v| v.is_none()).count();
    let known = || found.iter().flatten().copied();
    let width = gap.greatest - gap.least;
    let mut bent = Bent {
        off: 0.0,
        all_corners,
        failed,
    };
    let (Some(least), Some(greatest)) = (known().reduce(f64::min), known().reduce(f64::max)) else {
        gap.bent = Some(bent);
        return;
    };
    // With corners that fail the straight line still stands for them.
    let (least, greatest) = match failed {
        0 => (least, greatest),
        _ => (least.min(gap.least), greatest.max(gap.greatest)),
    };
    let off = (least - gap.least)
        .abs()
        .max((greatest - gap.greatest).abs());
    if width > 0.0 {
        bent.off = off / width;
    }
    (gap.least, gap.greatest, gap.bent) = (least, greatest, Some(bent));
}

/// The same numbers every time: a result does not change by looking again.
struct Dice(u64);

impl Dice {
    /// The next number from 0 to 1, neither of them (splitmix64).
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64 + f64::EPSILON / 4.0
    }

    /// Bell-shaped about 0 with standard deviation 1 (Box and Muller).
    fn bell(&mut self) -> f64 {
        let (a, b) = (self.next(), self.next());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

fn draw(sizes: &[Size], wanted: &Wanted, nominal: f64, truth: Option<&Truth>) -> Draw {
    let mut dice = Dice(286);
    let mut one = |s: &Size| {
        let off = match s.made {
            Made::Usual => dice.bell() * s.deviation(),
            Made::Even => (2.0 * dice.next() - 1.0) * s.half(),
        };
        s.middle_off() + off
    };
    let (mut least, mut greatest) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut outside = 0usize;
    let drawn = truth.map_or(DRAWN, |t| t.drawn.max(1));
    let play = truth.map_or(0.0, |t| t.play[0]);
    let mut off = vec![0.0; sizes.len()];
    for _ in 0..drawn {
        for (o, s) in off.iter_mut().zip(sizes) {
            *o = one(s);
        }
        // A product that cannot be put together is not as wanted.
        let Some(gap) = gap_at(sizes, &off, nominal, truth) else {
            outside += 1;
            continue;
        };
        least = least.min(gap - play);
        greatest = greatest.max(gap + play);
        outside += usize::from(!wanted.keeps(gap - play) || !wanted.keeps(gap + play));
    }
    if least > greatest {
        (least, greatest) = (nominal, nominal);
    }
    Draw {
        drawn,
        least,
        greatest,
        outside: outside as f64 / drawn as f64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(nominal: f64, half: f64, adds: bool) -> Size {
        Size {
            nominal,
            upper: half,
            lower: -half,
            effect: if adds { 1.0 } else { -1.0 },
            measured: false,
            made: Made::Usual,
        }
    }

    fn housing() -> [Size; 3] {
        [
            size(50.0, 0.1, true),
            size(20.0, 0.1, false),
            size(29.0, 0.1, false),
        ]
    }

    #[track_caller]
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn a_chain_of_three_sizes() {
        let g = gap(&housing(), &Wanted::default()).unwrap();
        near(g.nominal, 1.0, 1e-12);
        near(g.least, 0.7, 1e-12);
        near(g.greatest, 1.3, 1e-12);
        near(g.middle, 1.0, 1e-12);
        // 0.1 times the root of 3.
        near(g.spread, 0.173_205, 1e-6);
        for s in &g.shares {
            near(*s, 1.0 / 3.0, 1e-12);
        }
        assert_eq!(g.draw.outside, 0.0);
        assert!(g.draw.least < 1.0 - g.spread && g.draw.greatest > 1.0 + g.spread);
    }

    #[test]
    fn deviations_to_one_side_move_the_middle() {
        // A shaft g6 in a bore H7 of 25: play 0.007 to 0.041.
        let of = |upper, lower, adds| Size {
            upper,
            lower,
            ..size(25.0, 0.0, adds)
        };
        let g = gap(
            &[of(0.021, 0.0, true), of(-0.007, -0.020, false)],
            &Wanted::default(),
        )
        .unwrap();
        near(g.nominal, 0.0, 1e-12);
        near(g.least, 0.007, 1e-12);
        near(g.greatest, 0.041, 1e-12);
        near(g.middle, 0.024, 1e-12);
        near(
            g.shares[0],
            21.0f64.powi(2) / (21.0f64.powi(2) + 13.0f64.powi(2)),
            1e-9,
        );
    }

    /// The draw against the areas under the bell curve: 27 in 10 000 are
    /// more than three standard deviations off, 4.55 % more than two.
    #[test]
    fn the_draw_counts_what_is_outside() {
        let spread = gap(&housing(), &Wanted::default()).unwrap().spread;
        for (deviations, share, by) in [(3.0, 0.0027, 6e-4), (2.0, 0.0455, 2.5e-3)] {
            let off = spread / 3.0 * deviations;
            let wanted = Wanted {
                least: Some(1.0 - off),
                greatest: Some(1.0 + off),
            };
            near(gap(&housing(), &wanted).unwrap().draw.outside, share, by);
        }
        let half = Wanted {
            least: Some(1.0),
            greatest: None,
        };
        near(gap(&housing(), &half).unwrap().draw.outside, 0.5, 6e-3);
    }

    #[test]
    fn sizes_that_lie_anywhere_spread_wider_but_never_past_the_worst() {
        let mut sizes = housing();
        sizes.iter_mut().for_each(|s| s.made = Made::Even);
        let g = gap(&sizes, &Wanted::default()).unwrap();
        // 3 standard deviations of 0.1 / root 3 each: 0.3, the worst case.
        near(g.spread, 0.3, 1e-9);
        let one = gap(&sizes[..1], &Wanted::default()).unwrap();
        near(one.spread, 0.1, 1e-12);
        assert!(one.draw.least >= 49.9 && one.draw.greatest <= 50.1);
    }

    /// A gap that follows one size on a parabola: 5 + 2 x + x², x within 0.5.
    #[test]
    fn a_bent_gap_has_its_ends_from_the_truth() {
        let mut s = size(3.0, 0.5, true);
        (s.effect, s.measured) = (2.0, true);
        let solved = |off: &[f64]| Some(5.0 + 2.0 * off[0] + off[0] * off[0]);
        let mut truth = Truth {
            nominal: 5.0,
            solved: &solved,
            play: [0.0; 2],
            drawn: 2000,
        };
        let g = gap_of(&[s], &Wanted::default(), Some(&truth)).unwrap();
        near(g.nominal, 5.0, 1e-12);
        near(g.least, 4.25, 1e-12);
        near(g.greatest, 6.25, 1e-12);
        near(g.bent.unwrap().off, 0.125, 1e-12);
        assert_eq!(g.draw.drawn, 2000);
        // A size typed beside it adds as it always did; play widens both ends.
        truth.play = [0.1, 0.2];
        let both = [s, size(1.0, 0.1, false)];
        let g = gap_of(&both, &Wanted::default(), Some(&truth)).unwrap();
        near(g.nominal, 4.0, 1e-12);
        near(g.least, 4.25 - 1.1 - 0.2, 1e-12);
        near(g.greatest, 6.25 - 0.9 + 0.2, 1e-12);
        near(g.spread, 1.01f64.sqrt() + 0.1, 1e-12);
    }

    #[test]
    fn what_is_no_chain_gives_nothing() {
        assert_eq!(gap(&[], &Wanted::default()), None);
        let mut s = size(1.0, 0.1, true);
        (s.upper, s.lower) = (-0.1, 0.1);
        assert_eq!(gap(&[s], &Wanted::default()), None);
        assert_eq!(gap(&[size(f64::NAN, 0.1, true)], &Wanted::default()), None);
        // Sizes without tolerances: no spread, no shares.
        let exact = gap(&[size(3.0, 0.0, true)], &Wanted::default()).unwrap();
        assert_eq!((exact.spread, exact.shares[0]), (0.0, 0.0));
    }

    /// Two chains worked out apart (methods, Q16): the chances by folding the
    /// densities of the sizes. The draw has its own scatter, three deviations.
    #[test]
    fn two_chains_with_known_chances() {
        let of = |nominal, upper, lower, made| Size {
            nominal: f64::abs(nominal),
            upper,
            lower,
            effect: f64::signum(nominal),
            measured: false,
            made,
        };
        let mut sizes = [
            of(82.5, 0.15, -0.05, Made::Usual),
            of(-17.0, 0.0, -0.12, Made::Usual),
            of(-17.0, 0.0, -0.12, Made::Usual),
            of(-46.2, 0.1, -0.1, Made::Even),
            of(-1.75, 0.03, -0.03, Made::Usual),
        ];
        let wanted = Wanted {
            least: Some(0.6),
            greatest: None,
        };
        let g = gap(&sizes, &wanted).unwrap();
        near(g.nominal, 0.55, 1e-9);
        // The likely spread lies about the middle, not about the nominal gap.
        near(g.middle, 0.72, 1e-9);
        near(g.least, 0.37, 1e-9);
        near(g.greatest, 1.07, 1e-9);
        near(g.spread, 0.219317, 6e-7);
        let shares = [0.207900, 0.074844, 0.074844, 0.623701, 0.018711];
        for (is, want) in g.shares.iter().zip(shares) {
            near(*is, want, 6e-7);
        }
        near(g.draw.outside, 0.0482, 0.0020);
        sizes[3].made = Made::Usual;
        let bell = gap(&sizes, &wanted).unwrap();
        near(bell.spread, 0.167631, 6e-7);
        near(bell.draw.outside, 0.0159, 0.0012);

        let even = |nominal| of(nominal, 0.1, -0.1, Made::Even);
        let four = [even(40.0), even(-12.0), even(-12.0), even(-12.0)];
        let spread = 0.12_f64.sqrt();
        let wanted = Wanted {
            least: Some(4.0 - spread),
            greatest: Some(4.0 + spread),
        };
        let g = gap(&four, &wanted).unwrap();
        near(g.nominal, 4.0, 1e-9);
        near(g.least, 3.6, 1e-9);
        near(g.greatest, 4.4, 1e-9);
        near(g.spread, spread, 1e-9);
        assert!(g.shares.iter().all(|s| (s - 0.25).abs() < 1e-9));
        // Fewer than the 0.27 % of a bell curve.
        near(g.draw.outside, 0.000430, 0.0002);
        // Of two the rule gives 0.245, more than the worst case has.
        let two = gap(&four[..2], &Wanted::default()).unwrap();
        near(two.spread, 0.2, 1e-9);
    }
}
