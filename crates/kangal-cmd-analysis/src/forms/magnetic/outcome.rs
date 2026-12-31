// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the field gave, as the numbers, tables and pictures of the study.

use super::super::room::{cell, force_row, text};
use super::TESLA;
use crate::analysis::{FieldValues, FormCell, FormValues, ItemId, Values, Weight, MAGNETIC};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_analysis::electro::{MagnetResult, MagneticBodyResult, MagneticResult, WindingResult};
use std::sync::Arc;

/// mWb in a V·s, and mH in a H.
const MILLI: f64 = 1e3;
/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-5;
/// From this part of the coercivity on the shape of the knee decides: a rule
/// of ours, not of a standard.
const CLOSE: f64 = 0.7;
/// A magnet that lost this part of its remanence somewhere is told about.
const LOST: f64 = 0.01;

fn windings(r: &MagneticResult) -> Vec<Vec<FormCell>> {
    let row = |w: &WindingResult| {
        vec![
            text(&w.name),
            w.current.into(),
            w.turns.into(),
            (MILLI * w.linkage).into(),
            cell(w.resistance),
            cell(w.loss()),
        ]
    };
    r.windings.iter().map(row).collect()
}

/// Every pair once, with how much of the flux of one goes through the other.
fn inductances(r: &MagneticResult) -> Vec<Vec<FormCell>> {
    let mut out = Vec::new();
    let l = &r.inductance;
    for (i, a) in r.windings.iter().enumerate() {
        for (j, b) in r.windings.iter().enumerate().skip(i) {
            let both = (l[i][i] * l[j][j]).sqrt();
            let coupling = (i != j && both > 0.0).then(|| l[i][j] / both);
            out.push(vec![
                text(&a.name),
                text(&b.name),
                (MILLI * l[i][j]).into(),
                cell(coupling),
            ]);
        }
    }
    out
}

fn fields(r: &MagneticResult) -> Vec<Vec<FormCell>> {
    let none = || text("-");
    let mut out = vec![vec![
        text("Room"),
        (r.around / TESLA).into(),
        none(),
        none(),
        none(),
    ]];
    out.extend(r.of_bodies.iter().map(|b| {
        vec![
            text(&b.name),
            (b.strongest_flux / TESLA).into(),
            b.strongest_field.into(),
            cell(b.magnet.map(|m| m.against)),
            cell(b.magnet.and_then(|m| m.share)),
        ]
    }));
    out
}

fn forces(r: &MagneticResult) -> Vec<Vec<FormCell>> {
    let row = |b: &MagneticBodyResult| force_row(&b.name, b.force, b.torque);
    r.of_bodies.iter().map(row).collect()
}

fn magnets(r: &MagneticResult) -> Vec<Vec<FormCell>> {
    let row = |b: &MagneticBodyResult| {
        let left = b.magnet?.left?;
        Some(vec![
            text(&b.name),
            left.mean.into(),
            left.lowest.into(),
            left.beyond.into(),
        ])
    };
    r.of_bodies.iter().filter_map(row).collect()
}

/// What is said of a magnet.
fn judged(name: &str, m: &MagnetResult) -> Option<(Weight, String)> {
    let share = m.share?;
    let part = 100.0 * share;
    if let Some(left) = m.left.filter(|l| l.lowest < 1.0 - LOST) {
        let text = format!(
            "{name} has lost strength for good: {:.1} % of its remanence are left in the mean, \
             {:.1} % at the worst place, and {:.1} % of its volume are beyond the knee of its \
             curve. The field against it reaches {part:.0} % of its coercivity.",
            100.0 * left.mean,
            100.0 * left.lowest,
            100.0 * left.beyond
        );
        let weight = if left.beyond > 0.0 {
            Weight::Critical
        } else {
            Weight::Warning
        };
        return Some((weight, text));
    }
    Some(if share >= 1.0 {
        let text = format!(
            "The field against {name} reaches {part:.0} % of its coercivity, in {:.1} % of its \
             volume: it loses strength there for good, and the result is too favourable.",
            100.0 * m.lost
        );
        (Weight::Critical, text)
    } else if share >= CLOSE {
        let text = format!(
            "The field against {name} reaches {part:.0} % of its coercivity: compare the working \
             point with the curves of its data sheet, at its highest temperature."
        );
        (Weight::Warning, text)
    } else {
        let text = format!("The field against {name} stays at {part:.0} % of its coercivity.");
        (Weight::Good, text)
    })
}

fn values(r: &MagneticResult) -> FormValues {
    let mut out = FormValues::of(&MAGNETIC)
        .number("strongest", r.strongest() / TESLA)
        .number("energy", r.energy)
        .table("windings", windings(r))
        .table("inductances", inductances(r))
        .table("magnetic_fields", fields(r))
        .table("magnets", magnets(r))
        .table("forces", forces(r));
    if let [one] = r.windings.as_slice() {
        out = out.number("inductance", MILLI * r.inductance[0][0]);
        if one.resistance.is_none() {
            let text = format!("{} has no resistivity: its heat is not known.", one.name);
            out = out.say(Weight::Note, text);
        }
    }
    let pull = r.of_bodies.iter().map(|b| b.force.length());
    if let Some(most) = pull.reduce(f64::max) {
        out = out.number("pull", most);
    }
    let heat: Option<f64> = r.windings.iter().map(WindingResult::loss).sum();
    if let Some(heat) = heat.filter(|_| !r.windings.is_empty()) {
        out = out.number("loss", heat);
    }
    let magnets = r.of_bodies.iter();
    let magnets: Vec<_> = magnets.filter_map(|b| Some((&b.name, b.magnet?))).collect();
    let used = magnets.iter().filter_map(|(_, m)| m.share);
    if let Some(most) = used.reduce(f64::max) {
        out = out.number("coercivity_used", most);
    }
    for (name, m) in &magnets {
        out = match judged(name, m) {
            Some((weight, text)) => out.say(weight, text),
            None => {
                let text = format!(
                    "The coercivity of {name} is not known: whether it keeps its strength is not \
                     judged."
                );
                out.say(Weight::Note, text)
            }
        };
    }
    if r.windings.len() > 1 {
        let own = r.windings.iter().filter(|w| w.resistance.is_none());
        let unknown: Vec<&str> = own.map(|w| w.name.as_str()).collect();
        if !unknown.is_empty() {
            let text = format!(
                "The heat of the windings is not added up: no resistivity is known for {}.",
                unknown.join(", ")
            );
            out = out.say(Weight::Warning, text);
        }
    }
    let left = r.of_bodies.iter().filter_map(|b| b.magnet?.left);
    if let Some(least) = left.map(|l| l.lowest).reduce(f64::min) {
        out = out.number("remanence_left", least);
    }
    if let Some([mean, worst]) = r.shielded {
        out = out.number("shielding", mean);
        let text = format!(
            "In what the bodies close in the field from outside is {mean:.4} times weaker in the \
             mean, and {worst:.4} times at the worst place."
        );
        out = out.say(Weight::Note, text);
    }
    for b in &r.of_bodies {
        let Some(steel) = b.in_steel else { continue };
        let text = format!(
            "The sheets of {} have up to {:.3} T; the tables show the mean with the gaps, {:.3} T.",
            b.name,
            steel / TESLA,
            b.strongest_flux / TESLA
        );
        out = out.say(Weight::Note, text);
    }
    for name in &r.beyond {
        let text = format!(
            "{name} is fuller than the last point of its B-H curve; beyond it the iron adds \
             nothing more."
        );
        out = out.say(Weight::Note, text);
    }
    for name in &r.open_ended {
        let text = format!(
            "The current of {name} begins and ends inside the room. Its field is that of the \
             piece alone; the wires that lead to it are not seen."
        );
        out = out.say(Weight::Note, text);
    }
    if let Some(s) = &r.stretched {
        let names = &r.of_bodies;
        let rows = s.of_bodies.iter().map(|(b, longer, stress)| {
            let numbers = longer.to_array().into_iter().chain([*stress]);
            let name = text(&names[*b].name);
            std::iter::once(name)
                .chain(numbers.map(FormCell::from))
                .collect()
        });
        let ways = s.moved.iter().map(|u| u.length());
        out = out
            .number("stretch", ways.fold(0.0, kangal_field::larger))
            .table("stretched", rows.collect())
            .say(
                Weight::Note,
                "Iron Stretch: the field stretches the iron, but the pull between its parts and \
                 what stress does to its curve are not in the ways. In a field that alternates \
                 it hums at twice the frequency.",
            );
    }
    if r.remainder > GOOD {
        let text = format!(
            "The equations are met only to {:.1e}: do not trust the numbers.",
            r.remainder
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// `bodies`: those of an analysis that lists its bodies.
pub(super) fn computed(r: MagneticResult, bodies: &[ItemId]) -> Computed {
    let [flux, field, current, left] = [0, 1, 2, 3].map(|i| MAGNETIC.fields[i]);
    let values = Values::Form(values(&r));
    let in_tesla: Vec<DVec3> = r.flux.iter().map(|b| *b / TESLA).collect();
    let mut forms = vec![
        FieldValues::directed(flux, in_tesla),
        FieldValues::directed(field, r.field),
    ];
    if !r.current.is_empty() {
        forms.push(FieldValues::directed(current, r.current));
    }
    if !r.left.is_empty() {
        forms.push(FieldValues::plain(left, r.left));
    }
    Computed {
        values,
        elements: r.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &r.bodies),
            joints: Vec::new(),
            notes: r.notes,
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.triangles,
                parabolic: false,
                faces: r.faces,
            }),
            steps: vec![Step {
                forms,
                displacement: r.stretched.map(|s| s.moved).unwrap_or_default(),
                ..Step::default()
            }],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::electro::{MagnetLeft, StretchResult};

    fn result(share: f64) -> MagneticResult {
        let winding = |name: &str, current| WindingResult {
            name: name.into(),
            current,
            turns: 10.0,
            linkage: 2e-3,
            resistance: Some(0.5),
        };
        MagneticResult {
            windings: vec![winding("Coil.1", 2.0), winding("Coil.2", 0.0)],
            inductance: vec![vec![4e-3, 3e-3], vec![3e-3, 9e-3]],
            of_bodies: vec![MagneticBodyResult {
                name: "Body.1".into(),
                strongest_flux: 1.1e-6,
                in_steel: None,
                strongest_field: 300.0,
                magnet: Some(MagnetResult {
                    against: 300.0,
                    share: Some(share),
                    lost: 0.02,
                    left: None,
                }),
                force: DVec3::new(3.0, 4.0, 0.0),
                torque: DVec3::Z,
            }],
            around: 0.2e-6,
            ..MagneticResult::default()
        }
    }

    #[test]
    fn stretched_iron_tells_how_much_longer_it_is() {
        let mut r = result(0.3);
        r.stretched = Some(StretchResult {
            moved: vec![DVec3::X * 7e-5],
            von_mises: vec![1.5],
            of_bodies: vec![(0, DVec3::new(7e-5, -1e-5, -1e-5), 1.5)],
        });
        let v = values(&r);
        assert!(v.fits(&MAGNETIC));
        assert_eq!(v.numbers["stretch"], [7e-5]);
        assert_eq!(v.tables["stretched"][0][4], FormCell::Number(1.5));
    }

    #[test]
    fn numbers_come_in_the_units_of_the_form() {
        let v = values(&result(0.3));
        assert!(v.fits(&MAGNETIC));
        assert!((v.numbers["strongest"][0] - 1.1).abs() < 1e-12);
        assert_eq!((v.numbers["pull"][0], v.numbers["loss"][0]), (5.0, 2.0));
        assert!(!v.numbers.contains_key("inductance"), "one coil only");
        let pairs = &v.tables["inductances"];
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[1][3], FormCell::Number(0.5));
        assert_eq!(v.said[0].weight, Weight::Good);
        assert_eq!(values(&result(0.8)).said[0].weight, Weight::Warning);
        let lost = values(&result(1.2));
        assert_eq!(lost.said[0].weight, Weight::Critical);
        assert!(lost.said[0].text.contains("2.0 %"));
        assert!(lost.tables["magnets"].is_empty());
        let mut weak = result(0.95);
        if let Some(m) = &mut weak.of_bodies[0].magnet {
            m.left = Some(MagnetLeft {
                mean: 0.93,
                lowest: 0.71,
                beyond: 0.2,
            });
        }
        weak.shielded = Some([38.1, 30.0]);
        let v = values(&weak);
        assert!(v.fits(&MAGNETIC));
        assert_eq!(v.said[0].weight, Weight::Critical);
        assert!(v.said[0].text.contains("71.0 %"));
        assert_eq!(v.numbers["remanence_left"], [0.71]);
        assert_eq!(v.numbers["shielding"], [38.1]);
        assert_eq!(v.tables["magnets"].len(), 1);
    }
}
