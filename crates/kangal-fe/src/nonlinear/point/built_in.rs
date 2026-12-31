// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws of the program behind the call every law has: elastic bodies,
//! metals and creep. The engines ask them directly, through the same
//! function. Rubber works on the large strain itself and relaxation is put
//! over another law, so both have no answer to a small strain alone. Design:
//! `docs/design/nonlinear.md`, "A law of its own".

use super::super::element::{respond, Time};
use super::super::plastic::Memory;
use super::super::Law;
use super::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// A law of the program as a law of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltIn(Law);

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const fn stress(name: &'static str) -> Number {
    Number { name, unit: "MPa" }
}

const NUMBERS: [Number; 16] = [
    strain("inelastic strain xx"),
    strain("inelastic strain yy"),
    strain("inelastic strain zz"),
    strain("inelastic strain yz"),
    strain("inelastic strain xz"),
    strain("inelastic strain xy"),
    stress("middle of the yield surface xx"),
    stress("middle of the yield surface yy"),
    stress("middle of the yield surface zz"),
    stress("middle of the yield surface yz"),
    stress("middle of the yield surface xz"),
    stress("middle of the yield surface xy"),
    strain("equivalent plastic strain"),
    strain("equivalent creep strain"),
    stress("equivalent stress"),
    stress("work of flow and creep"),
];

impl BuiltIn {
    /// `None` for rubber, for what relaxes, and for a law of its own.
    pub fn new(law: Law) -> Option<BuiltIn> {
        match law {
            Law::Elastic { .. } | Law::Plastic { .. } | Law::Creeping { .. } => Some(BuiltIn(law)),
            Law::Rubber { .. } | Law::Relaxing { .. } | Law::Own(_) => None,
        }
    }
}

fn remembered(kept: &[f64]) -> Memory {
    let six = |from: usize| std::array::from_fn(|k| kept[from + k]);
    Memory {
        strain: six(0),
        back: six(6),
        gathered: kept[12],
        crept: kept[13],
        stress: kept[14],
        work: kept[15],
        ..Memory::NEW
    }
}

fn write(memory: &Memory, keeps: &mut [f64]) {
    keeps[..6].copy_from_slice(&memory.strain);
    keeps[6..12].copy_from_slice(&memory.back);
    let rest = [memory.gathered, memory.crept, memory.stress, memory.work];
    keeps[12..].copy_from_slice(&rest);
}

impl PointLaw for BuiltIn {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.0.shear(),
            bulk: self.0.bulk(),
            shares_volume: !matches!(self.0, Law::Elastic { .. }),
            needs_time: self.0.takes_time(),
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        self.0.unusable(false)
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        if kept.len() != NUMBERS.len() || keeps.len() != NUMBERS.len() {
            return Err(PointFault::Failed("it was given another count of numbers"));
        }
        let before = remembered(kept);
        let time = Time {
            hours: step.seconds / 3600.0,
            seconds: Some(step.seconds),
        };
        let (own, energy, after) = respond(&self.0, &step.strain, &before, time);
        let last = self.0.hardening().and_then(|h| h.last_strain());
        if last.is_some_and(|last| after.gathered > last) {
            return Err(PointFault::EndOfData("the hardening curve"));
        }
        let bulk = self.0.bulk();
        let swell = step.strain[0] + step.strain[1] + step.strain[2];
        let mut stress = own.stress;
        stress[..3].iter_mut().for_each(|s| *s += bulk * swell);
        let slope = step.slope.then(|| {
            let mut slope = own.stiffness();
            for row in &mut slope[..3] {
                row[..3].iter_mut().for_each(|v| *v += bulk);
            }
            slope
        });
        write(&after, keeps);
        Ok(PointAnswer {
            stress,
            slope,
            stored: energy + 0.5 * bulk * swell * swell,
            lost: after.work - before.work,
            flowed: after.gathered - before.gathered,
            crept: after.crept - before.crept,
        })
    }
}
