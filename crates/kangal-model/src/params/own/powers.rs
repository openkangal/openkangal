// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions with half powers: the root of a stress has one, and becomes a
//! whole one again when it is squared.

use super::Dim;
use crate::i18n::Lang;

const NAMES: [&str; 6] = ["length", "angle", "mass", "time", "temperature", "current"];

/// Twice the powers of length, angle, mass, time, temperature and current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Powers([i16; 6]);

impl From<Dim> for Powers {
    fn from(d: Dim) -> Powers {
        let all = [d.length, d.angle, d.mass, d.time, d.temperature, d.current];
        Powers(all.map(|n| 2 * i16::from(n)))
    }
}

impl Powers {
    /// Of a number without a unit.
    pub const NONE: Powers = Powers([0; 6]);

    pub fn is_none(self) -> bool {
        self == Powers::NONE
    }

    pub(super) fn is_angle(self) -> bool {
        self == Dim::ANGLE.into()
    }

    fn with(self, o: Powers, f: impl Fn(i16, i16) -> Option<i16>) -> Option<Powers> {
        let mut out = [0; 6];
        for (k, v) in out.iter_mut().enumerate() {
            *v = f(self.0[k], o.0[k])?;
        }
        Some(Powers(out))
    }

    pub(super) fn times(self, o: Powers) -> Option<Powers> {
        self.with(o, i16::checked_add)
    }

    pub(super) fn over(self, o: Powers) -> Option<Powers> {
        self.with(o, i16::checked_sub)
    }

    /// `None` when that leaves neither whole nor half powers.
    pub(super) fn to(self, n: f64) -> Option<Powers> {
        self.with(self, |a, _| {
            let v = f64::from(a) * n;
            let whole = v.round();
            let held = (v - whole).abs() < 1e-9 && whole.abs() <= 1000.0;
            held.then_some(whole as i16)
        })
    }

    /// In words, as [`Dim::text`] says it.
    pub fn text(self, lang: Lang) -> String {
        let whole = |n: i16| (n % 2 == 0).then(|| i8::try_from(n / 2).ok()).flatten();
        let dim = || {
            Some(Dim {
                length: whole(self.0[0])?,
                angle: whole(self.0[1])?,
                mass: whole(self.0[2])?,
                time: whole(self.0[3])?,
                temperature: whole(self.0[4])?,
                current: whole(self.0[5])?,
            })
        };
        if let Some(dim) = dim() {
            return dim.text(lang);
        }
        let own = NAMES.iter().zip(self.0).filter(|(_, n)| *n != 0);
        let own = own.map(|(name, n)| match n {
            2 => (*name).to_owned(),
            n => format!("{name}^{}", f64::from(n) / 2.0),
        });
        own.collect::<Vec<_>>().join("*")
    }
}
