// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the field gave, as the numbers, tables and pictures of the study.

use super::super::room::{cell, force_row, text};
use super::TESLA;
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Line, Values, Weight, ALTERNATING,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_analysis::electro::{
    worst_skin, AlternatingBodyResult, AlternatingResult, AlternatingWinding, CircuitResult,
    WaveHeat,
};
use std::sync::Arc;

/// mH in a H.
const MILLI: f64 = 1e3;
/// W/cm³ in a W/mm³.
const PER_CM: f64 = 1e3;
/// More than this part between the heat and what is put in is reported.
const GOOD: f64 = 1e-3;
/// The largest elements over the skin at which the heat is good, and from
/// twice that on it is not to be trusted: rules of ours. Estimated for a
/// flat skin, the heat is then off by about 1 % and 10 % with elements of
/// second order, by about 4 % and 15 % with those of first order.
const SKIN: [f64; 2] = [0.5, 1.0];

fn windings(r: &AlternatingResult) -> Vec<Vec<FormCell>> {
    let row = |w: &AlternatingWinding| {
        vec![
            text(&w.name),
            w.current.into(),
            w.ahead.into(),
            cell(w.resistance),
            cell(w.steady),
            (MILLI * w.inductance).into(),
        ]
    };
    r.windings.iter().map(row).collect()
}

/// Every pair once; `matrix`: that of the result, or that at a frequency.
fn impedances(r: &AlternatingResult, matrix: &[Vec<[f64; 2]>]) -> Vec<Vec<FormCell>> {
    let mut out = Vec::new();
    for (i, a) in r.windings.iter().enumerate() {
        for (j, b) in r.windings.iter().enumerate().skip(i) {
            let [re, im] = matrix[i][j];
            let known = i != j || a.resistance.is_some();
            out.push(vec![
                text(&a.name),
                text(&b.name),
                cell(known.then_some(re)),
                im.into(),
            ]);
        }
    }
    out
}

fn circuits(r: &AlternatingResult) -> Vec<Vec<FormCell>> {
    let row = |c: &CircuitResult| {
        let apparent = c.voltage * c.current;
        vec![
            text(&c.name),
            c.voltage.into(),
            c.current.into(),
            c.ahead.into(),
            c.power.into(),
            cell((apparent > 0.0).then(|| c.power / apparent)),
            cell(c.resonance),
        ]
    };
    r.circuits.iter().map(row).collect()
}

fn waves(r: &AlternatingResult) -> Vec<Vec<FormCell>> {
    let row = |w: &WaveHeat| {
        vec![
            w.from.into(),
            w.to.into(),
            w.heat.into(),
            cell(w.skin_ratio),
        ]
    };
    r.waves.iter().map(row).collect()
}

/// Nearer than this part to its resonance a circuit hangs on its resistance.
const RESONANT: f64 = 0.05;

fn said_of_circuits(r: &AlternatingResult, mut out: FormValues) -> FormValues {
    for c in &r.circuits {
        let Some(own) = c
            .resonance
            .filter(|f| (f / r.frequency - 1.0).abs() < RESONANT)
        else {
            continue;
        };
        let text = format!(
            "{} swings by itself at {own:.4} Hz, close to the frequency of its source: its \
             current is held by the resistance alone, and small errors of it count much.",
            c.name
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// Waves that make this part of the heat need elements that follow them.
const COUNTS: f64 = 0.05;

fn said_of_waves(r: &AlternatingResult, second: bool, out: FormValues) -> FormValues {
    if r.waves.is_empty() {
        return out;
    }
    let text = "The heat is that of all waves of the square current. Fields, currents, forces, \
                resistances and inductances are those of the first wave, at the frequency typed.";
    let out = out.say(Weight::Note, text);
    let whole: f64 = r.waves.iter().map(|w| w.heat).sum();
    let far = |w: &&WaveHeat| {
        let ratio = w.skin_ratio.unwrap_or(0.0);
        w.heat > COUNTS * whole && ratio > 2.0 * SKIN[usize::from(second)]
    };
    let Some(first) = r.waves.iter().find(far) else {
        return out;
    };
    let text = format!(
        "At {:.0} Hz, one of the waves of the square current, the elements are too large for the \
         skin of the metal: the heat cannot be trusted. Make them smaller at the heated faces, or \
         let thick metal go by its skin.",
        first.to
    );
    out.say(Weight::Critical, text)
}

/// Metal thinner than so many skins does not go by its skin.
const THROUGH: f64 = 3.0;

fn said_of_skins(r: &AlternatingResult, mut out: FormValues) -> FormValues {
    for b in &r.of_bodies {
        let Some(s) = b.by_skin else { continue };
        let skins = s.thickness / s.depth;
        let (name, depth) = (&b.name, s.depth);
        let (weight, text) = if skins < THROUGH {
            let text = format!(
                "{name} is only {skins:.1} skins of {depth:.3} mm thick: its field reaches through \
                 it, which its skin alone cannot show. Take it out of Metal by Its Skin."
            );
            (Weight::Critical, text)
        } else {
            let text = format!(
                "{name} goes by its skin of {depth:.3} mm. Its heat is in the elements at its \
                 faces, and no field is shown inside. Within a skin of a sharp edge it is wrong, \
                 which moves the sum by a few percent."
            );
            (Weight::Note, text)
        };
        out = out.say(weight, text);
    }
    out
}

fn bodies_table(r: &AlternatingResult) -> Vec<Vec<FormCell>> {
    let row = |b: &AlternatingBodyResult| {
        vec![
            text(&b.name),
            (b.strongest_flux / TESLA).into(),
            cell(b.loss),
            cell(b.skin.map(|s| s.depth).or(b.by_skin.map(|s| s.depth))),
            cell(b.skin.map(|s| s.size)),
            cell(b.skin.map(|s| s.ratio)),
        ]
    };
    r.of_bodies.iter().map(row).collect()
}

/// The lines and the table over the frequency.
fn over_frequency(r: &AlternatingResult, out: FormValues) -> FormValues {
    if r.over.is_empty() {
        return out;
    }
    let of = |i: usize, value: &dyn Fn(Option<f64>, f64) -> Option<f64>| {
        let own = r.over.iter().filter_map(|at| {
            let (resistance, inductance) = at.windings[i];
            Some([at.frequency, value(resistance, inductance)?])
        });
        (r.windings[i].name.clone(), own.collect::<Vec<_>>())
    };
    let lines = |value: &dyn Fn(Option<f64>, f64) -> Option<f64>| -> Vec<Line> {
        let all = (0..r.windings.len()).map(|i| of(i, value));
        all.filter(|(_, points)| !points.is_empty()).collect()
    };
    let mut rows = Vec::new();
    for at in &r.over {
        for (w, (resistance, inductance)) in r.windings.iter().zip(&at.windings) {
            rows.push(vec![
                at.frequency.into(),
                text(&w.name),
                cell(*resistance),
                (MILLI * inductance).into(),
                at.loss.into(),
                cell(at.skin_ratio),
            ]);
        }
    }
    let heat = r.over.iter().map(|at| [at.frequency, at.loss]).collect();
    let matrices = r.over.iter().filter(|at| !at.impedance.is_empty());
    let all: Vec<Vec<FormCell>> = matrices
        .flat_map(|at| {
            let own = impedances(r, &at.impedance).into_iter();
            own.map(move |row| {
                let first = FormCell::from(at.frequency);
                std::iter::once(first).chain(row).collect()
            })
        })
        .collect();
    let out = match all.is_empty() {
        true => out,
        false => out.table("impedances_over", all),
    };
    out.table("over_frequency", rows)
        .chart("resistance_over", lines(&|r, _| r))
        .chart("inductance_over", lines(&|_, l| Some(MILLI * l)))
        .chart("heat_over", vec![("All bodies".to_owned(), heat)])
}

/// From where on the elements are too large for the skin.
fn said_of_curve(r: &AlternatingResult, second: bool, out: FormValues) -> FormValues {
    let far = |ratio: f64| ratio > 2.0 * SKIN[usize::from(second)];
    let first = r.over.iter().find(|at| at.skin_ratio.is_some_and(far));
    let Some(first) = first else { return out };
    let text = format!(
        "From {:.0} Hz on the elements are too large for the skin of the metal: the curves over \
         the frequency cannot be trusted there. Make the elements at the heated faces smaller, or \
         end the curve before.",
        first.frequency
    );
    out.say(Weight::Warning, text)
}

/// Thicker than so many skins, the wires of a coil shield each other, which
/// is not computed: a rule of ours.
const THICK: f64 = 3.0;

/// How far the heat of the wire of each coil can be relied on.
fn said_of_wires(r: &AlternatingResult, mut out: FormValues) -> FormValues {
    for w in &r.windings {
        if let Some(thin) = w.still_thin {
            let text = format!(
                "The heat of {} is that of a steady current. It holds for round wire up to about \
                 {thin:.2} mm; from there on the wire makes a tenth more and soon many times as \
                 much. Choose round wire in the coil and type its diameter to have it computed.",
                w.name
            );
            out = out.say(Weight::Note, text);
        }
        if let Some(over) = w.over_skin.filter(|v| *v > THICK) {
            let text = format!(
                "The wire of {} is {over:.1} skins thick: its turns shield each other, and its \
                 heat is only a rough estimate, mostly too high. Thinner strands make less heat.",
                w.name
            );
            out = out.say(Weight::Warning, text);
        }
    }
    out
}

fn judged(b: &AlternatingBodyResult, ratio: f64, second: bool) -> Option<(Weight, String)> {
    let skin = b.skin?;
    let good = SKIN[usize::from(second)];
    let name = &b.name;
    let depth = skin.depth;
    Some(if ratio <= good {
        let text = format!("The elements follow the skin of {name}, which is {depth:.3} mm deep.");
        (Weight::Good, text)
    } else {
        let far = ratio > 2.0 * good;
        let text = format!(
            "The skin of {name} is {depth:.3} mm deep, the elements where its heat is are {:.3} mm: \
             the heat {}. Make them {:.3} mm or smaller at its faces.",
            skin.size,
            if far {
                "cannot be trusted"
            } else {
                "is only roughly right"
            },
            good * depth
        );
        (
            if far {
                Weight::Critical
            } else {
                Weight::Warning
            },
            text,
        )
    })
}

fn values(r: &AlternatingResult, second: bool) -> FormValues {
    let mut out = FormValues::of(&ALTERNATING)
        .number("loss", r.loss())
        .number("strongest", r.strongest() / TESLA)
        .table("windings", windings(r))
        .table("impedances", impedances(r, &r.impedance))
        .table("circuits", circuits(r))
        .table("waves", waves(r))
        .table("heat_in_bodies", bodies_table(r))
        .table(
            "forces",
            (r.of_bodies.iter())
                .map(|b| force_row(&b.name, b.force, b.torque))
                .collect(),
        );
    if let [one] = r.windings.as_slice() {
        out = out.number("inductance", MILLI * one.inductance);
        if let Some(resistance) = one.resistance {
            out = out.number("resistance", resistance);
            if let Some(steady) = one.steady {
                out = out.number("resistance_ratio", resistance / steady);
            }
        }
    }
    let pull = r.of_bodies.iter().map(|b| b.force.length());
    if let Some(most) = pull.reduce(f64::max) {
        out = out.number("pull", most);
    }
    out = over_frequency(r, out);
    if let Some((body, ratio)) = worst_skin(&r.of_bodies) {
        out = out.number("skin_ratio", ratio);
        if let Some((weight, text)) = judged(body, ratio, second) {
            out = out.say(weight, text);
        }
    }
    out = said_of_wires(r, said_of_curve(r, second, out));
    out = said_of_skins(r, said_of_circuits(r, said_of_waves(r, second, out)));
    for b in r.of_bodies.iter().filter(|b| b.loss.is_none()) {
        let text = format!(
            "{} has no resistivity: the heat of its wire is not known and is missing in all sums.",
            b.name
        );
        out = out.say(Weight::Warning, text);
    }
    if r.rounds > 1 {
        let text = "Iron with a B-H curve is taken as straight, with the energy of the curve at \
                    the peak: the waves of the flux density and of the voltage are sines here, in \
                    full iron they are not.";
        out = out.say(Weight::Note, text);
    }
    for name in &r.open_ended {
        let text = format!(
            "The current of {name} begins and ends inside the room. Its field is that of the \
             piece alone; the wires that lead to it are not seen."
        );
        out = out.say(Weight::Note, text);
    }
    if r.balance > GOOD {
        let text = format!(
            "The heat and what the currents put in differ by {:.1} %: do not trust the numbers.",
            100.0 * r.balance
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// `bodies`: those of an analysis that lists its bodies; `second`: the order
/// of the elements.
pub(super) fn computed(r: AlternatingResult, bodies: &[ItemId], second: bool) -> Computed {
    let [flux, current, heat] = [0, 1, 2].map(|i| ALTERNATING.fields[i]);
    let kept = Arc::new(r.losses.clone());
    let warm: Vec<f64> = r.heat.iter().map(|h| PER_CM * h).collect();
    let steps = r.angles.iter().zip(r.flux.iter().zip(&r.current));
    let steps = steps.enumerate().map(|(i, (angle, (b, j)))| Step {
        at: *angle,
        forms: vec![
            FieldValues::directed(flux, b.iter().map(|b: &DVec3| *b / TESLA).collect()),
            FieldValues::directed(current, j.clone()),
            FieldValues::plain(heat, warm.clone()),
        ],
        // Once is enough: it is the mean over time.
        losses: (i == 0).then(|| kept.clone()),
        ..Step::default()
    });
    let steps = steps.collect();
    Computed {
        values: Values::Form(values(&r, second)),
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
            steps,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::electro::{AtFrequency, SkinResult, SkinRuleResult};

    fn result(size: f64) -> AlternatingResult {
        AlternatingResult {
            windings: vec![AlternatingWinding {
                name: "Coil.1".into(),
                current: 2.0,
                ahead: 0.0,
                turns: 10.0,
                resistance: Some(0.6),
                steady: Some(0.5),
                inductance: 4e-3,
                still_thin: Some(0.2),
                over_skin: None,
            }],
            impedance: vec![vec![[0.6, 1.3]]],
            of_bodies: vec![AlternatingBodyResult {
                name: "Body.1".into(),
                strongest_flux: 1.1e-6,
                loss: Some(2.4),
                skin: Some(SkinResult {
                    depth: 0.5,
                    size,
                    ratio: size / 0.5,
                }),
                by_skin: None,
                force: DVec3::new(3.0, 4.0, 0.0),
                torque: DVec3::Z,
            }],
            ..AlternatingResult::default()
        }
    }

    #[test]
    fn numbers_come_in_the_units_of_the_form() {
        let v = values(&result(0.4), true);
        assert!(v.fits(&ALTERNATING));
        let number = |id: &str| v.numbers[id][0];
        assert!((number("strongest") - 1.1).abs() < 1e-12);
        assert!((number("resistance_ratio") - 1.2).abs() < 1e-12);
        assert_eq!((number("loss"), number("pull")), (2.4, 5.0));
        assert_eq!(number("inductance"), 4.0);
    }

    #[test]
    fn the_skin_judges_the_elements() {
        let weight = |size, second| values(&result(size), second).said[0].weight;
        assert_eq!(weight(0.4, true), Weight::Good);
        assert_eq!(weight(0.4, false), Weight::Warning);
        assert_eq!(weight(0.9, true), Weight::Warning);
        assert_eq!(weight(1.1, true), Weight::Critical);
    }

    #[test]
    fn circuits_skins_and_waves_are_told() {
        let mut r = result(0.4);
        r.frequency = 50.0;
        r.circuits = vec![CircuitResult {
            name: "Circuit.1".into(),
            voltage: 10.0,
            current: 2.0,
            ahead: -60.0,
            power: 10.0,
            resonance: Some(51.0),
        }];
        r.of_bodies[0].by_skin = Some(SkinRuleResult {
            depth: 0.5,
            thickness: 1.0,
        });
        let wave = |to, heat, ratio| WaveHeat {
            from: 50.0,
            to,
            heat,
            skin_ratio: Some(ratio),
        };
        r.waves = vec![wave(50.0, 2.0, 0.4), wave(150.0, 0.4, 2.5)];
        let v = values(&r, true);
        assert!(v.fits(&ALTERNATING));
        assert_eq!(
            (v.tables["circuits"].len(), v.tables["waves"].len()),
            (1, 2)
        );
        let told = |word: &str| v.said.iter().any(|s| s.text.contains(word));
        assert!(told("swings by itself at 51") && told("2.0 skins of 0.500 mm"));
        assert!(told("At 150 Hz") && told("first wave"));
        r.circuits[0].resonance = Some(80.0);
        r.of_bodies[0].by_skin = None;
        r.waves.clear();
        let v = values(&r, true);
        assert!(!v.said.iter().any(|s| s.text.contains("itself")));
    }

    #[test]
    fn a_curve_over_the_frequency_has_a_line_for_each_winding() {
        let mut r = result(0.4);
        let at = |frequency, ratio| AtFrequency {
            frequency,
            windings: vec![(Some(0.6), 4e-3)],
            impedance: vec![vec![[0.6, 0.004 * frequency]]],
            loss: 2.4,
            skin_ratio: Some(ratio),
        };
        r.over = vec![at(50.0, 0.1), at(5000.0, 2.5)];
        let v = values(&r, true);
        assert!(v.fits(&ALTERNATING));
        assert_eq!(v.tables["over_frequency"].len(), 2);
        assert_eq!(v.tables["impedances_over"][1][4], FormCell::Number(20.0));
        assert_eq!(
            v.charts["inductance_over"][0].1,
            [[50.0, 4.0], [5000.0, 4.0]]
        );
        let told = |word: &str| v.said.iter().any(|s| s.text.contains(word));
        assert!(told("From 5000") && told("up to about 0.20 mm"));
        r.windings[0].over_skin = Some(4.0);
        let v = values(&r, true);
        assert!(v.said.iter().any(|s| s.text.contains("4.0 skins thick")));
        assert!(!values(&result(0.4), true).charts.contains_key("heat_over"));
    }
}
