// SPDX-License-Identifier: AGPL-3.0-or-later
//! Said with a static result of bodies that break without yielding: how far
//! concrete is from its strength over all states of stress, the chance that
//! glass breaks, and for the others the largest pull beside the strength in
//! tension (docs/design/special-laws.md, "Judged after a linear study").

use crate::analysis::{Analysis, SolvedBody, Study};
use crate::analysis_bodies::material_of_body;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::engines::special::strength;
use crate::i18n::tr;
use crate::material::Material;
use crate::picture::Words;
use crate::units::Quantity as Q;
use kangal_analysis::principal_stresses;
use kangal_laws::GlassStrength;
use kangal_matdata::{LawKind, SpecialLawAt};
use std::borrow::Cow;

/// One body of a result.
struct Body<'a> {
    name: &'a str,
    data: kangal_matdata::Material,
    skin: &'a Skin,
    step: &'a Step,
    nodes: [usize; 2],
    words: &'a Words<'a>,
}

pub(crate) fn said(
    a: &Analysis,
    study: &Study,
    source: &Source,
    fields: &Fields,
    solved: &[SolvedBody],
    words: &Words,
) -> Vec<String> {
    let Some(step) = fields.steps.first() else {
        return Vec::new();
    };
    let own: Vec<(Option<Cow<Material>>, [usize; 2])> = match solved {
        [] => vec![(material(a, study, source), [0, step.stress.len()])],
        some => (some.iter())
            .map(|b| {
                let of = |e| material_of_body(a, study, source, e);
                (a.body(b.body).and_then(of), b.nodes)
            })
            .collect(),
    };
    let kelvin = (a.temperature).map_or(kangal_matdata::ROOM_TEMPERATURE, |c| c + ZERO_CELSIUS);
    let of = |(m, nodes): &(Option<Cow<Material>>, [usize; 2])| {
        let m = m.as_ref()?;
        let body = Body {
            name: &m.name,
            data: m.full_data(),
            skin: &fields.skin,
            step,
            nodes: *nodes,
            words,
        };
        body.said(kelvin)
    };
    own.iter().filter_map(of).collect()
}

impl Body<'_> {
    fn stresses(&self) -> &[[f64; 6]] {
        (self.step.stress)
            .get(self.nodes[0]..self.nodes[1])
            .unwrap_or_default()
    }

    fn text(&self, key: &str, parts: &[String]) -> String {
        let text = tr(self.words.lang, key).to_owned();
        parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
    }

    fn said(&self, kelvin: f64) -> Option<String> {
        let name = self.name.to_owned();
        if self.stresses().is_empty() {
            return None;
        }
        let special = self.data.special_law.as_ref().map(|l| l.law);
        if matches!(special, Some(LawKind::Concrete | LawKind::Glass)) {
            let judged = match self.data.special_law_at(kelvin) {
                Ok(law) if law.law == LawKind::Glass => self.glass(&law),
                Ok(law) => self.concrete(&law),
                Err(why) => return Some(self.text("ana_said_no_law", &[name, why.to_string()])),
            };
            if judged.is_some() {
                return judged;
            }
        }
        if !self.data.is_brittle() {
            return None;
        }
        let pull = |s: &[f64; 6]| principal_stresses(s)[0].max(0.0);
        let pull = kangal_field::largest(self.stresses().iter().map(pull));
        let pulled = self.words.format.result(Q::Pressure, pull);
        Some(match self.data.tensile_strength_at(kelvin) {
            Ok(strong) => {
                let strong = self.words.format.result(Q::Pressure, strong);
                self.text("ana_said_brittle", &[name, pulled, strong])
            }
            Err(_) => self.text("ana_said_brittle_unknown", &[name, pulled]),
        })
    }

    /// `None`: its strength pressed is not given.
    fn concrete(&self, law: &SpecialLawAt) -> Option<String> {
        let own = strength(law).filter(|s| s.is_usable())?;
        let reserves = self.stresses().iter().map(|s| own.reserve(s));
        // The largest share of the strength: a stress that is no number stays
        // one.
        let share = kangal_field::largest(reserves.map(f64::recip));
        let times = match share > 0.0 {
            true => format!("{:.2}", 1.0 / share),
            false => "\u{221e}".to_owned(),
        };
        Some(self.text("ana_said_concrete", &[self.name.to_owned(), times]))
    }

    fn glass(&self, law: &SpecialLawAt) -> Option<String> {
        let [strength, area, seconds, scatter] =
            law.all(["strength", "area", "seconds", "scatter"]);
        let [tires, toughened, stands] = law.all(["tires", "toughened", "stands"]);
        let own = GlassStrength {
            strength,
            area,
            seconds,
            scatter,
            tires,
            toughened,
        };
        let skin = self.pulls();
        if !own.is_usable() || skin.is_empty() {
            return None;
        }
        let stands = if stands > 0.0 { stands } else { seconds };
        let chance = own.chance(skin.iter().copied(), stands);
        let most = kangal_field::largest(skin.iter().map(|p| p[0]));
        let parts = [
            self.name.to_owned(),
            share_text(chance),
            format!("{stands:.0}"),
            self.words.format.result(Q::Pressure, most),
        ];
        Some(self.text("ana_said_glass", &parts))
    }

    /// The pull on each triangle of its skin, with its area.
    fn pulls(&self) -> Vec<[f64; 2]> {
        let [from, to] = self.nodes;
        let of = |t: &[u32; 3]| {
            let nodes = t.map(|n| n as usize);
            if !nodes.iter().all(|n| (from..to).contains(n)) {
                return None;
            }
            let mut pull = 0.0;
            for n in nodes {
                pull += principal_stresses(self.step.stress.get(n)?)[0] / 3.0;
            }
            let [a, b, c] = nodes.map(|n| self.skin.nodes.get(n).copied());
            let (a, b, c) = (a?, b?, c?);
            Some([pull, 0.5 * (b - a).cross(c - a).length()])
        };
        self.skin.triangles.iter().filter_map(of).collect()
    }
}

/// A chance in percent, with as many digits as say something.
fn share_text(chance: f64) -> String {
    let percent = 100.0 * chance;
    if percent > 0.0 && percent < 1e-4 {
        "less than 0.0001 %".to_owned()
    } else if percent < 0.1 {
        format!("{percent:.4} %")
    } else {
        format!("{percent:.1} %")
    }
}

#[cfg(test)]
mod tests {
    use super::share_text;

    #[test]
    fn a_chance_is_told_with_the_digits_it_needs() {
        assert_eq!(share_text(0.123), "12.3 %");
        assert_eq!(share_text(0.000_5), "0.0500 %");
        assert_eq!(share_text(1e-9), "less than 0.0001 %");
        assert_eq!(share_text(0.0), "0.0000 %");
    }
}
