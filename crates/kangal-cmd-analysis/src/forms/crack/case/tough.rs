// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is said of a crack in tough metal, which yields while the load rises
//! or tears slowly before it goes (docs/design/cracks.md, "Yielding" and
//! "Tearing").

use super::super::ROOT_OF_METRE;
use crate::analysis::{FormCell, FormValues, Line, Weight};
use kangal_crack::growth::{Holds, Tearing};

/// Less than this factor on the load is said with a warning.
const CLOSE: f64 = 1.5;
/// Points of a line that is drawn.
const DRAWN: usize = 40;

/// The front at a part of the loads.
#[derive(Clone, Copy, Debug)]
pub(super) struct Loading {
    /// Times the load of the case.
    pub(super) times: f64,
    /// The largest J, N/mm, and K of the same energy, MPa·√mm.
    pub(super) j: f64,
    pub(super) k: f64,
}

/// The front while the loads rise and the metal yields.
#[derive(Clone, Debug)]
pub(super) struct Rising {
    /// At least one.
    pub(super) steps: Vec<Loading>,
    /// The one that is drawn on the part.
    pub(super) shown: usize,
    /// Why the loads could not rise to the end.
    pub(super) ended: Option<String>,
}

/// How far the loads can rise.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    /// To where the toughness is reached.
    Breaks(f64),
    /// To where the part carries no more.
    Yields(f64),
    /// At least so far.
    Beyond(f64),
}

fn weight(times: f64) -> Weight {
    match times {
        t if t <= 1.0 => Weight::Critical,
        t if t < CLOSE => Weight::Warning,
        _ => Weight::Good,
    }
}

impl Rising {
    fn last(&self) -> Loading {
        self.steps[self.steps.len() - 1]
    }

    /// Between two loads K rises evenly.
    fn goes(&self, toughness: f64) -> Goes {
        let mut before = [0.0; 2];
        for l in &self.steps {
            if l.k >= toughness {
                let part = (toughness - before[1]) / (l.k - before[1]);
                return Goes::Breaks(before[0] + part * (l.times - before[0]));
            }
            before = [l.times, l.k];
        }
        match self.ended {
            Some(_) => Goes::Yields(self.last().times),
            None => Goes::Beyond(self.last().times),
        }
    }

    /// `toughness` in MPa·√mm.
    pub(super) fn tell(&self, out: FormValues, toughness: f64) -> FormValues {
        let goes = self.goes(toughness);
        let shown = self.steps[self.shown];
        let (times, text) = match goes {
            Goes::Breaks(t) => (t, format!("The front breaks at {t:.2} times the load.")),
            Goes::Yields(t) => (
                t,
                format!(
                    "The part carries {t:.2} times the load and then finds no balance any more: \
                     {}.",
                    self.ended.as_deref().unwrap_or_default()
                ),
            ),
            Goes::Beyond(t) => (
                t,
                format!(
                    "Up to {t:.2} times the load the front does not break; let the load rise \
                     further to see when it does."
                ),
            ),
        };
        let weight = match (goes, weight(times)) {
            // How much more it holds is not known.
            (Goes::Beyond(_), Weight::Critical | Weight::Warning) => Weight::Warning,
            (_, own) => own,
        };
        let row = |l: &Loading| {
            [l.times, l.j, l.k / ROOT_OF_METRE, l.k / toughness]
                .map(FormCell::from)
                .to_vec()
        };
        let line = self.steps.iter().map(|l| [l.times, l.j]);
        let line = std::iter::once([0.0; 2]).chain(line).collect();
        let out = out
            .number("safety", times)
            .number("toughness_used", shown.k / toughness)
            .table("loads", self.steps.iter().map(row).collect())
            .chart("loads", vec![("J".to_owned(), line)])
            .say(weight, text)
            .say(
                Weight::Note,
                "The metal yields here, and K is that of an elastic part with the same energy at \
                 its front. That holds as long as the loads only rise, all together: not for one \
                 that comes and goes.",
            );
        match (shown.times - 1.0).abs() < 1e-6 {
            true => out,
            false => out.say(
                Weight::Warning,
                format!(
                    "The picture and the front are those at {:.2} times the load of the case.",
                    shown.times
                ),
            ),
        }
    }
}

/// A crack that tears slowly under a load that rises.
#[derive(Clone, Debug)]
pub(super) struct Slowly {
    pub(super) curve: Tearing,
    /// How far it has torn, mm, and the largest J then, under the load of
    /// the case.
    pub(super) sizes: Vec<[f64; 2]>,
    pub(super) holds: Holds,
}

impl Slowly {
    /// The load at which a crack of this size rests, times that of the case.
    fn rests(&self, [torn, j]: [f64; 2]) -> f64 {
        (self.curve.at(torn) / j).sqrt()
    }

    fn lines(&self) -> Vec<Line> {
        let last = self.sizes[self.sizes.len() - 1][0];
        let at = |i: usize| {
            let torn = last * i as f64 / DRAWN as f64;
            [torn, self.curve.at(torn)]
        };
        let square = self.holds.load.powi(2);
        let drives = self.sizes.iter().map(|[torn, j]| [*torn, square * j]);
        vec![
            (
                "What the metal holds".to_owned(),
                (0..=DRAWN).map(at).collect(),
            ),
            (
                format!("What drives it at {:.2} times the load", self.holds.load),
                drives.collect(),
            ),
        ]
    }

    /// `collapse`: times the load at which what is left of the wall yields
    /// through, where that is known.
    pub(super) fn tell(&self, out: FormValues, collapse: Option<f64>) -> FormValues {
        let Holds {
            load,
            moved,
            at_least,
        } = self.holds;
        let safety = collapse.map_or(load, |c| c.min(load));
        let mut text = match at_least {
            true => format!(
                "The crack tears slowly up to {load:.2} times the load, where it has torn by \
                 {moved:.3} mm and the tests end: it holds at least that."
            ),
            false => format!(
                "The crack tears slowly up to {load:.2} times the load; by then it has torn by \
                 {moved:.3} mm, and the part goes at once."
            ),
        };
        if safety < load {
            text += &format!(
                " Before that, at {safety:.2} times the load, what is left of the wall yields \
                 through."
            );
        }
        let row = |s: &[f64; 2]| {
            [s[0], s[1], self.curve.at(s[0]), self.rests(*s)]
                .map(FormCell::from)
                .to_vec()
        };
        out.number("safety", safety)
            .number("tears_at", load)
            .number("torn", moved)
            .table("tearing", self.sizes.iter().map(row).collect())
            .chart("tearing", self.lines())
            .say(weight(safety), text)
            .say(
                Weight::Note,
                "The part itself is taken as elastic while the crack tears: right as long as the \
                 metal yields only close to the front. The typed curve holds for the thickness it \
                 was tested at; a thicker wall tears more easily.",
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::CRACK_CASE;

    fn rising(ks: &[f64], ended: Option<&str>) -> Rising {
        let of = |(i, k): (usize, &f64)| Loading {
            times: 0.5 * (i + 1) as f64,
            j: k * k * 1e-5,
            k: *k,
        };
        Rising {
            steps: ks.iter().enumerate().map(of).collect(),
            shown: 1,
            ended: ended.map(str::to_owned),
        }
    }

    #[test]
    fn a_load_that_rises_ends_at_the_toughness_or_at_the_last_balance() {
        let ks = [100.0, 200.0, 400.0];
        assert_eq!(rising(&ks, None).goes(300.0), Goes::Breaks(1.25));
        assert_eq!(rising(&ks, None).goes(50.0), Goes::Breaks(0.25));
        assert_eq!(rising(&ks, None).goes(500.0), Goes::Beyond(1.5));
        let ended = rising(&ks, Some("it yields through"));
        assert_eq!(ended.goes(500.0), Goes::Yields(1.5));
        let v = ended.tell(FormValues::of(&CRACK_CASE), 500.0);
        assert!(v.fits(&CRACK_CASE));
        assert_eq!(v.numbers["safety"], [1.5]);
        assert!(v.said[0].text.contains("it yields through"));
        assert_eq!(v.tables["loads"].len(), 3);
    }

    #[test]
    fn a_crack_that_tears_says_when_it_goes() {
        let curve = Tearing {
            factor: 200.0,
            exponent: 0.2,
            last: 10.0,
        };
        let sizes: Vec<[f64; 2]> = (0..6)
            .map(|i| 2.0 * f64::from(i))
            .map(|da| [da, 275.9459 * (20.0 + da) / 25.0])
            .collect();
        let slowly = Slowly {
            curve,
            holds: curve.holds(&sizes).unwrap(),
            sizes,
        };
        let v = slowly.tell(FormValues::of(&CRACK_CASE), None);
        assert!(v.fits(&CRACK_CASE));
        assert!((v.numbers["tears_at"][0] - 1.0).abs() < 2e-3);
        assert!((v.numbers["torn"][0] - 5.0).abs() < 0.25);
        let v = slowly.tell(FormValues::of(&CRACK_CASE), Some(0.7));
        assert_eq!(v.numbers["safety"], [0.7]);
        assert_eq!(v.said[0].weight, Weight::Critical);
    }
}
