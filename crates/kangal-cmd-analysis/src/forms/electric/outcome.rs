// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the field gave, as the numbers, tables and pictures of the study.

use super::super::room::{cell, force_row, text};
use super::{gap, leaks, KILO};
use crate::analysis::{FieldValues, FormCell, FormValues, ItemId, Values, Weight, ELECTRIC};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_analysis::electro::ElectricResult;
use std::sync::Arc;

/// nC in a C and pF in a F.
const TO_NANO: f64 = 1e9;
const TO_PICO: f64 = 1e12;
/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-6;
/// From this part of a strength on there is little left for what the
/// computation does not see: a rule of ours, not of a standard.
const CLOSE: f64 = 0.5;

fn electrodes(r: &ElectricResult) -> Vec<Vec<FormCell>> {
    let row = |e: &kangal_analysis::electro::ElectrodeResult| {
        vec![text(&e.name), e.voltage.into(), (TO_NANO * e.charge).into()]
    };
    r.electrodes.iter().map(row).collect()
}

/// Every pair once, and each electrode with what is far away or grounded.
fn capacitances(r: &ElectricResult) -> Vec<Vec<FormCell>> {
    let mut out = Vec::new();
    for (i, a) in r.electrodes.iter().enumerate() {
        for (j, b) in r.electrodes.iter().enumerate().skip(i) {
            let to = if i == j {
                "surroundings"
            } else {
                b.name.as_str()
            };
            out.push(vec![
                text(&a.name),
                text(to),
                (TO_PICO * r.between(i, j)).into(),
                (TO_PICO * r.capacitance[i][j]).into(),
            ]);
        }
    }
    out
}

fn fields(r: &ElectricResult) -> Vec<Vec<FormCell>> {
    let mut out = vec![vec![
        text("Room"),
        (r.around / KILO).into(),
        cell(r.around_share),
    ]];
    out.extend(r.of_bodies.iter().map(|b| {
        vec![
            text(&b.name),
            cell(b.strongest.map(|e| e / KILO)),
            cell(b.share),
        ]
    }));
    out
}

fn forces(r: &ElectricResult) -> Vec<Vec<FormCell>> {
    let row =
        |b: &kangal_analysis::electro::ElectricBodyResult| force_row(&b.name, b.force, b.torque);
    r.of_bodies.iter().map(row).collect()
}

/// The place where most of a strength is used, with that part; in the `room`
/// too, or only in the bodies.
fn weakest(r: &ElectricResult, room: bool) -> Option<(&str, f64)> {
    let around = r.around_share.filter(|_| room);
    let room = around.map(|s| ("the room around", s));
    let bodies = (r.of_bodies.iter()).filter_map(|b| Some((b.name.as_str(), b.share?)));
    (room.into_iter().chain(bodies)).reduce(|a, b| if b.1 > a.1 { b } else { a })
}

fn values(r: &ElectricResult, settling: Option<&str>) -> FormValues {
    let mut out = FormValues::of(&ELECTRIC)
        .number("strongest", r.strongest() / KILO)
        .number("energy", r.energy)
        .table("electrodes", electrodes(r))
        .table("fields", fields(r))
        .table("forces", forces(r));
    // A direct voltage that has settled says nothing of them.
    if !r.capacitance.is_empty() {
        out = out.table("capacitances", capacitances(r));
    }
    if r.electrodes.len() == 2 && !r.capacitance.is_empty() {
        out = out.number("capacitance", TO_PICO * r.between(0, 1));
    }
    if let Some((_, share)) = weakest(r, true) {
        out = out.number("strength_used", share);
    }
    // Where the gas starts is known, its strongest place says nothing more.
    let starts = matches!(r.start, Some(Ok(_)));
    out = gap::told(r, out);
    if let Some((place, share)) = weakest(r, !starts) {
        let part = 100.0 * share;
        out = if share >= 1.0 {
            let text = format!(
                "The field reaches {part:.0} % of the strength of {place}: it breaks through \
                 there. At sharp edges the number grows with finer elements; a rounded edge \
                 gives one to rely on."
            );
            out.say(Weight::Critical, text)
        } else if share >= CLOSE {
            let text = format!(
                "The field reaches {part:.0} % of the strength of {place}: little is left for \
                 dirt, moisture and voltage peaks."
            );
            out.say(Weight::Warning, text)
        } else {
            let text = format!("The field stays at {part:.0} % of the strength of {place}.");
            out.say_good("the field", r.strongest(), text)
        };
    }
    let unknown = r.of_bodies.iter();
    let unknown = unknown.filter(|b| b.share.is_none() && b.strongest.is_some_and(|e| e > 0.0));
    let mut unknown: Vec<&str> = unknown.map(|b| b.name.as_str()).collect();
    if r.around_share.is_none() && r.start.is_none() && r.around > 0.0 {
        unknown.push("the room around");
    }
    if !unknown.is_empty() {
        let text = format!(
            "Whether the field breaks through is not judged for {}: no strength against it is \
             given.",
            unknown.join(", ")
        );
        out = out.say(Weight::Warning, text);
    }
    if r.strongest() == 0.0 {
        let text = "Nothing drives a field: every voltage and charge is 0. Give an electrode its \
                    voltage; only the capacitances are a result.";
        out = out.say(Weight::Warning, text);
    }
    if let Some(text) = settling {
        out = out.say(Weight::Note, text);
    }
    out = leaks::told(r, out);
    for name in &r.floating {
        let text = format!("{name} has no voltage and no charge: it hangs free.");
        out = out.say(Weight::Note, text);
    }
    if !(r.remainder <= GOOD) {
        let text = format!(
            "The equations are met only to {:.1e}: do not trust the numbers.",
            r.remainder
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// `bodies`: those of an analysis that lists its bodies; `settling`: what to
/// say of a field that will change.
pub(super) fn computed(r: ElectricResult, bodies: &[ItemId], settling: Option<&str>) -> Computed {
    let [field, potential, used] = [1, 0, 2].map(|i| ELECTRIC.fields[i]);
    let values = Values::Form(values(&r, settling));
    let losses = r.leak.as_ref().map(|l| Arc::new(l.kept.clone()));
    let along: Vec<DVec3> = r.field.iter().map(|e| *e / KILO).collect();
    let mut forms = vec![
        FieldValues::directed(field, along),
        FieldValues::plain(potential, r.potential),
    ];
    if !r.share.is_empty() {
        forms.push(FieldValues::plain(used, r.share));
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
                losses,
                ..Step::default()
            }],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::electro::{ElectricBodyResult, ElectrodeResult, LeakResult};

    fn result(share: f64) -> ElectricResult {
        let electrode = |name: &str, voltage| ElectrodeResult {
            name: name.into(),
            voltage,
            charge: 2e-9,
        };
        ElectricResult {
            electrodes: vec![electrode("Voltage.1", 0.0), electrode("Voltage.2", 100.0)],
            capacitance: vec![vec![5e-12, -4e-12], vec![-4e-12, 6e-12]],
            of_bodies: vec![ElectricBodyResult {
                name: "Body.1".into(),
                strongest: Some(500.0),
                share: Some(share),
                force: DVec3::X,
                torque: DVec3::Z,
            }],
            around: 200.0,
            around_share: Some(0.05),
            ..ElectricResult::default()
        }
    }

    #[test]
    fn numbers_come_in_the_units_of_the_form() {
        let v = values(&result(0.1), None);
        assert!(v.fits(&ELECTRIC));
        assert_eq!(v.numbers["strongest"], [0.5]);
        assert!((v.numbers["capacitance"][0] - 4.0).abs() < 1e-12);
        // 1-ground, 1-2, 2-ground.
        assert_eq!(v.tables["capacitances"].len(), 3);
        assert_eq!(v.said[0].weight, Weight::Good);
        assert_eq!(values(&result(0.6), None).said[0].weight, Weight::Warning);
        let broken = values(&result(1.2), None);
        assert_eq!(broken.said[0].weight, Weight::Critical);
        assert!(broken.said[0].text.contains("Body.1"));
    }

    #[test]
    fn a_leak_tells_its_resistance_and_its_heat() {
        let mut r = result(0.1);
        assert!(values(&r, Some("Later."))
            .said
            .iter()
            .any(|s| s.text == "Later."));
        r.leak = Some(LeakResult {
            currents: vec![(2e-10, 0.5), (2e-10, 0.5)],
            admittance: vec![
                vec![[1e-12, 5e-11], [-1e-12, -5e-11]],
                vec![[-1e-12, -5e-11], [1e-12, 5e-11]],
            ],
            losses: vec![1e-8],
            loss: 1e-8,
            slowest: Some(100.0),
            level: vec!["Body.2".into()],
            ..LeakResult::default()
        });
        let v = values(&r, None);
        assert!(v.fits(&ELECTRIC));
        assert!((v.numbers["leak_resistance"][0] / 1e12 - 1.0).abs() < 1e-12);
        assert!((v.numbers["loss_tangent"][0] - 0.02).abs() < 1e-12);
        assert_eq!(v.tables["leaks"][0][2], text("1.00 Tohm"));
        assert!(v.said.iter().any(|s| s.text.contains("Body.2 leaks")));
        r.capacitance.clear();
        let v = values(&r, None);
        assert!(!v.numbers.contains_key("capacitance"));
        assert!(!v.numbers.contains_key("loss_tangent"));
        assert!(v.said.iter().any(|s| s.text.contains("8 min")));
    }
}
