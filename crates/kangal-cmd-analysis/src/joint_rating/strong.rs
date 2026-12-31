// SPDX-License-Identifier: AGPL-3.0-or-later
//! The strengths of the parts of a joint, what kind of metal they are, and
//! the rule a seam between them is judged by (docs/design/fastening.md,
//! "Welds").

use crate::analysis_sensors::ZERO_CELSIUS;
use crate::material::Material;
use kangal_analysis::fastening::weld::SeamRule;
use kangal_matdata::{Dimension, Value, ROOM_TEMPERATURE};

/// The modulus a steel has, MPa: it tells a steel nobody named from other
/// metals, but not which steel it is.
const STEEL: std::ops::RangeInclusive<f64> = 190_000.0..=220_000.0;
/// A stress a seam of another metal is held against, as a part of the yield
/// strength.
const SAFE: f64 = 1.0 / 1.5;
/// Warmer than room by this much, K, a strength that is known only there is
/// named.
pub(super) const WARM: f64 = 50.0;

/// Where a strength is known.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Known {
    /// At the temperature asked for.
    There,
    /// Only up to so many K.
    UpTo(f64),
    /// One number, for no other temperature.
    Once,
}

/// `own` at `kelvin`, beyond the ends of its table as there; `once` where it
/// has no table.
fn read(own: Option<&Value>, once: Option<f64>, kelvin: f64) -> (Option<f64>, Known) {
    let table = own.map(|v| (v, v.kelvins()));
    let Some((own, (first, last))) = table.and_then(|(v, k)| match k[..] {
        [first, .., last] => Some((v, (first, last))),
        _ => None,
    }) else {
        return (once, Known::Once);
    };
    let at = kelvin.max(first).min(last);
    let value = own.positive_at(at, Dimension::Stress).ok();
    match kelvin > last + 1e-3 {
        true => (value, Known::UpTo(last)),
        false => (value, Known::There),
    }
}

/// What is to be said of `name` at `kelvin`, whose strengths are known so.
fn said(name: &str, kelvin: f64, known: &[(&str, Known)]) -> Option<String> {
    if kelvin <= ROOM_TEMPERATURE + WARM {
        return None;
    }
    let mut words: Vec<String> = Vec::new();
    let once = known.iter().filter(|k| k.1 == Known::Once);
    let once: Vec<&str> = once.map(|k| k.0).collect();
    if !once.is_empty() {
        words.push(format!(
            "How its {} strength changes with heat is not known: judged at room strength, which can be more than it has",
            once.join(" and ")
        ));
    }
    for (what, known) in known {
        if let Known::UpTo(last) = known {
            words.push(format!(
                "Its {what} strength is known up to {:.0} \u{b0}C: judged with that, which can be more than it has",
                last - ZERO_CELSIUS
            ));
        }
    }
    (!words.is_empty()).then(|| {
        format!(
            "{name} is at {:.0} \u{b0}C at this joint. {}",
            kelvin - ZERO_CELSIUS,
            words.join(". ")
        )
    })
}

/// By which rule a metal is judged; the later one allows less or needs more
/// words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Metal {
    Structural,
    Stainless,
    /// Another steel of the library, or one that only its modulus tells.
    LikeSteel,
    Other,
}

impl Metal {
    fn of(m: &Material) -> Metal {
        let known = m.data.as_deref();
        match known {
            Some(d) if d.is_structural_steel() => Metal::Structural,
            Some(d) if d.is_stainless_steel() => Metal::Stainless,
            Some(d) if d.is_steel() => Metal::LikeSteel,
            Some(d) if !d.group.is_empty() => Metal::Other,
            _ if STEEL.contains(&m.young_modulus) => Metal::LikeSteel,
            _ => Metal::Other,
        }
    }
}

/// The strengths of a body, MPa.
#[derive(Clone, Copy, Debug)]
pub(super) struct Strong {
    pub yielding: f64,
    pub tensile: Option<f64>,
    /// The yield strength at room temperature, which tells the grade.
    pub grade: f64,
    pub metal: Metal,
}

impl Strong {
    /// Of `m` at `kelvin`, and what is to be said of `name`, which is of it.
    pub(super) fn at(m: &Material, kelvin: f64, name: &str) -> (Strong, Option<String>) {
        let data = m.full_data();
        let once = Some(m.yield_strength).filter(|y| *y > 0.0);
        let (yielding, first) = read(data.yield_strength.as_ref(), once, kelvin);
        let room = m.tensile_strength();
        let (tensile, second) = read(data.tensile_strength.as_ref(), room, kelvin);
        let known: Vec<(&str, Known)> = [
            yielding.map(|_| ("yield", first)),
            tensile.map(|_| ("tensile", second)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let yielding = yielding.unwrap_or(0.0);
        let strong = Strong {
            yielding,
            tensile,
            grade: data.yield_strength_at(ROOM_TEMPERATURE).unwrap_or(yielding),
            metal: Metal::of(m),
        };
        (strong, said(name, kelvin, &known))
    }

    /// The least of both.
    pub(super) fn weaker(self, other: Strong) -> Strong {
        let tensile = self.tensile.zip(other.tensile);
        Strong {
            yielding: self.yielding.min(other.yielding),
            tensile: tensile.map(|(a, b)| a.min(b)),
            grade: self.grade.min(other.grade),
            metal: self.metal.max(other.metal),
        }
    }
}

/// How a seam of parts with these strengths is judged, and what to say.
pub(super) fn rule_for(strong: Strong) -> Result<(SeamRule, String), String> {
    const HOW: &str = "Judged by the stresses in the throat, after EN 1993-1-8, with";
    if let Some(tensile) = strong.tensile.filter(|_| strong.metal != Metal::Other) {
        let other = SeamRule::of_other_steel(tensile);
        let (rule, mut how) = match strong.metal {
            Metal::Structural => (
                SeamRule::of_steel(tensile, strong.grade),
                format!(
                    "{HOW} a correlation factor of {} and a safety of 1.25",
                    SeamRule::correlation(strong.grade)
                ),
            ),
            Metal::Stainless => (
                other,
                format!(
                    "{HOW} the correlation factor of stainless steel, 1 (EN 1993-1-4), and a safety of 1.25"
                ),
            ),
            _ => (
                other,
                format!(
                    "Its steel is not known to be a structural one. {HOW} the safest correlation factor, 1, and a safety of 1.25; whether this steel can be welded is not judged"
                ),
            ),
        };
        let outside = SeamRule::outside(strong.grade);
        if let Some(outside) = outside.filter(|_| strong.metal != Metal::Stainless) {
            how += ". ";
            how += outside;
        }
        return Ok((rule, how));
    }
    if strong.yielding <= 0.0 {
        return Err("Not judged: its parts have no strength".to_owned());
    }
    let stress = SAFE * strong.yielding;
    Ok((
        SeamRule::Allowed { stress },
        format!(
            "Its parts are not known to be steel, or have no tensile strength: judged against {stress:.0} MPa, the yield strength of the weaker one over 1.5. The heat of welding can leave less"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;
    use kangal_matdata::{Table, TemperatureUnit, Unit};

    fn cold(m: &Material) -> Strong {
        Strong::at(m, ROOM_TEMPERATURE, "").0
    }

    /// The rule, what it says, and the factor it counts with.
    fn of(m: &Material) -> (String, Option<f64>) {
        let (rule, how) = rule_for(cold(m)).unwrap();
        let factor = match rule {
            SeamRule::Directional { correlation, .. } => Some(correlation),
            _ => None,
        };
        (how, factor)
    }

    /// 304 yields at 210 MPa and has the modulus of a steel: it passed for
    /// S235, with a factor of 0.8 and 520 MPa where 416 are right.
    #[test]
    fn a_steel_is_judged_as_what_it_is() {
        for (name, factor, word) in [
            ("Steel S235", 0.8, "a correlation factor of 0.8"),
            ("Steel S355", 0.9, "a correlation factor of 0.9"),
            ("Stainless steel 304", 1.0, "of stainless steel, 1 "),
            ("Steel C45", 1.0, "not known to be a structural one"),
        ] {
            let (how, got) = of(&builtin(name).unwrap());
            assert_eq!(got, Some(factor), "{name}: {how}");
            assert!(how.contains(word), "{name}: {how}");
        }
        let (how, got) = of(&builtin("Aluminium 6082-T6").unwrap());
        assert!(got.is_none() && how.contains("over 1.5"), "{how}");
    }

    #[test]
    fn a_steel_nobody_named_takes_the_safest_factor() {
        let mut own = builtin("Steel S235").unwrap();
        own.data.as_mut().unwrap().group.clear();
        let (how, got) = of(&own);
        assert_eq!(got, Some(1.0));
        assert!(how.contains("not known to be a structural one"), "{how}");
    }

    /// Between structural and stainless steel the seam is judged as one of
    /// stainless steel, with the least strengths of both.
    #[test]
    fn of_two_metals_the_safer_rule_counts() {
        let [a, b] = ["Steel S355", "Stainless steel 304"].map(|n| cold(&builtin(n).unwrap()));
        for both in [a.weaker(b), b.weaker(a)] {
            assert_eq!(both.metal, Metal::Stainless);
            assert!((both.yielding - 210.0).abs() < 1.0, "{}", both.yielding);
            assert_eq!(
                both.tensile,
                a.tensile.zip(b.tensile).map(|(a, b)| a.min(b))
            );
        }
    }

    /// At 500 °C S355 yields at 0.78 of 355 MPa: a seam in it is held against
    /// 277 / 1.5 = 185 MPa, not 237.
    #[test]
    fn a_warm_part_has_the_strength_of_its_temperature() {
        let hot = builtin("Steel S355, 20 to 600 \u{b0}C").unwrap();
        let (strong, said) = Strong::at(&hot, 773.15, "Plate");
        assert!((strong.yielding - 276.9).abs() < 0.01, "{strong:?}");
        assert!((strong.grade - 355.0).abs() < 1e-9 && strong.tensile.is_none());
        assert_eq!(said, None);
        let Ok((SeamRule::Allowed { stress }, _)) = rule_for(strong) else {
            panic!("a seam by the yield strength");
        };
        assert!((stress - 184.6).abs() < 0.01, "{stress}");
        // Beyond its table: the last strength, and a word.
        let (strong, said) = Strong::at(&hot, 973.15, "Plate");
        assert!((strong.yielding - 166.85).abs() < 0.01, "{strong:?}");
        let said = said.unwrap();
        assert!(said.contains("Plate is at 700 \u{b0}C"), "{said}");
        assert!(said.contains("known up to 600 \u{b0}C"), "{said}");
    }

    #[test]
    fn a_strength_known_only_cold_is_named() {
        let own = builtin("Steel S235").unwrap();
        let (warm, said) = Strong::at(&own, 473.15, "Plate");
        let room = cold(&own);
        assert_eq!((warm.yielding, warm.tensile), (room.yielding, room.tensile));
        let said = said.unwrap();
        assert!(said.contains("Plate is at 200 \u{b0}C"), "{said}");
        assert!(said.contains("yield and tensile strength"), "{said}");
        assert!(said.contains("judged at room strength"), "{said}");
        // 40 K above room is no matter.
        assert_eq!(Strong::at(&own, 333.15, "Plate").1, None);
    }

    /// The factor of a seam is that of the grade, whatever it yields at when
    /// warm; its tensile strength is the warm one.
    #[test]
    fn a_warm_seam_keeps_the_factor_of_its_grade() {
        let mut own = builtin("Steel S355").unwrap();
        let curve = |cold: f64| {
            let points = [(20.0, cold), (400.0, 0.5 * cold)];
            Value::table(Table::new(TemperatureUnit::Celsius, &points), Unit::MPa)
        };
        let data = own.data.as_mut().unwrap();
        data.yield_strength = Some(curve(355.0));
        data.tensile_strength = Some(curve(490.0));
        let (strong, said) = Strong::at(&own, 673.15, "Plate");
        assert_eq!(said, None);
        let (rule, _) = rule_for(strong).unwrap();
        let SeamRule::Directional {
            tensile,
            correlation,
            ..
        } = rule
        else {
            panic!("a seam in structural steel");
        };
        assert!((tensile - 245.0).abs() < 1e-9, "{tensile}");
        assert_eq!(correlation, 0.9);
    }
}
