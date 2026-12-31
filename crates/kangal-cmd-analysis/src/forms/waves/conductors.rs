// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conductor Matrix in the window.

use super::outcome::computed;
use super::{asked, given, icons, without_permeability, FILES};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Load as Kept, Weight, CONDUCTORS, CONDUCTOR_END,
    CONDUCTOR_START,
};
use crate::analysis_fields::Step;
use crate::engines::field_finer;
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::room::{cell, meshes, on_bodies, space_cuts, text};
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::electro::{Insulator, MadeOf, SpaceRoom};
use kangal_analysis::waves::{
    conductor_matrix, Conductor, ConductorCase, ConductorResult, WaveSkin,
};
use kangal_analysis::{AnalysisError, MeshSpec, Watch};
use kangal_matdata::Property;

struct ConductorEngine;

/// pF in a F, mH in a H, kV/mm in a V/mm.
const PICO: f64 = 1e12;
const MILLI: f64 = 1e3;
const KILO: f64 = 1e-3;

fn capacitances(r: &ConductorResult) -> Vec<Vec<FormCell>> {
    let e = &r.electric;
    let mut out = Vec::new();
    for (i, a) in e.electrodes.iter().enumerate() {
        for (j, b) in e.electrodes.iter().enumerate().skip(i) {
            let to = match i == j {
                true => "surroundings",
                false => b.name.as_str(),
            };
            out.push(vec![
                text(&a.name),
                text(to),
                (PICO * e.between(i, j)).into(),
                (PICO * e.capacitance[i][j]).into(),
            ]);
        }
    }
    out
}

fn values(r: &ConductorResult) -> FormValues {
    let mut out = FormValues::of(&CONDUCTORS).table("conductor_capacitances", capacitances(r));
    if r.electric.electrodes.len() == 2 {
        out = out.number("between", PICO * r.electric.between(0, 1));
    }
    if let Some(l) = &r.line {
        out = out
            .number("line_impedance", l.impedance)
            .number("line_permittivity", l.permittivity);
        let text = format!(
            "As a line these two have {:.3} ohm, {:.4} pF/mm and {:.4} nH/mm. That holds while the \
             wave length is long against the distances across the line, and current stays in the \
             skin of the metal.",
            l.impedance,
            PICO * l.capacitance / l.length,
            1e9 * l.inductance / l.length
        );
        out = out.say(Weight::Note, text);
    }
    let Some(m) = &r.magnetic else {
        let text = "Conductor Start and Conductor End are missing: without them there are no \
                    resistances and inductances.";
        return out.say(Weight::Note, text);
    };
    let own = m.windings.iter();
    let rows = own.map(|w| vec![text(&w.name), cell(w.resistance)]);
    out = out.table("conductor_resistances", rows.collect());
    let largest = m.windings.iter().filter_map(|w| w.resistance);
    if let Some(most) = largest.reduce(f64::max) {
        out = out.number("largest_resistance", most);
    }
    let l = &m.inductance;
    let mut rows = Vec::new();
    for (i, a) in m.windings.iter().enumerate() {
        for (j, b) in m.windings.iter().enumerate().skip(i) {
            let both = (l[i][i] * l[j][j]).sqrt();
            let coupling = (i != j && both > 0.0).then(|| l[i][j] / both);
            rows.push(vec![
                text(&a.name),
                text(&b.name),
                (MILLI * l[i][j]).into(),
                cell(coupling),
            ]);
        }
    }
    out = out.table("conductor_inductances", rows);
    if l.len() == 2 {
        let there_and_back = l[0][0] + l[1][1] - 2.0 * l[0][1];
        out = out.number("loop_inductance", MILLI * there_and_back);
    }
    if !m.open_ended.is_empty() {
        let text =
            "The currents begin and end inside the room or at its flat ends. The inductance \
                    of one conductor alone then depends on the size of the room; what counts are \
                    sums for currents that come back, such as L11 + L22 - 2 L12.";
        out = out.say(Weight::Note, text);
    }
    out.say(
        Weight::Note,
        "Resistances and inductances are those of a steady current, spread over the whole section.",
    )
}

/// What `b` is in the matrix, by its material at `kelvin`.
fn body<'a>(b: &'a BodyOf, mesh: MeshSpec, kelvin: f64) -> Result<Conductor<'a>, AnalysisError> {
    let none = || AnalysisError::Condition(format!("{} has no material", b.name));
    let data = b.material.as_ref().ok_or_else(none)?.full_data();
    let of = |p, v| given(b.name, &data, p, v);
    let metal = data.conducts_at(kelvin);
    let made_of = match metal {
        true => MadeOf::Conductor,
        false => MadeOf::Insulator(Insulator {
            permittivity: data
                .permittivity_at(kelvin)
                .map_err(|e| AnalysisError::Condition(format!("{}: {e}", b.name)))?,
            ..Insulator::default()
        }),
    };
    let resistivity = of(Property::Resistivity, data.resistivity_at(kelvin))?;
    Ok(Conductor {
        name: b.name.to_owned(),
        solid: &b.solid.solid,
        mesh,
        made_of,
        resistivity: resistivity.filter(|_| metal),
        permeability: of(Property::Permeability, data.permeability_at(kelvin))?.unwrap_or(1.0),
    })
}

impl OnBodies for ConductorEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &CONDUCTORS)?;
        let kelvin = job.kelvin();
        let own = (bodies.iter().zip(meshes(job, bodies))).map(|(b, mesh)| body(b, mesh, kelvin));
        let on = |form: &'static crate::analysis::LoadForm| {
            let own = job.study.loads.iter();
            own.filter(move |l| matches!(&l.what, Kept::Form(f) if f.of.id == form.id))
                .map(|l| {
                    let supports = job.a.with_groups(&l.supports, &l.groups);
                    (l.name.clone(), on_bodies(job, bodies, &supports))
                })
        };
        let case = ConductorCase {
            bodies: own.collect::<Result<_, AnalysisError>>()?,
            starts: on(&CONDUCTOR_START).collect(),
            ends: on(&CONDUCTOR_END).flat_map(|l| l.1).collect(),
            room: SpaceRoom {
                times: s.get("room"),
                cuts: space_cuts(&s),
                ..SpaceRoom::default()
            },
            around: Insulator {
                permittivity: s.get("permittivity"),
                ..Insulator::default()
            },
            second_order: job.parabolic(),
        };
        let mut found = conductor_matrix(&case, field_finer::asked(job), watch)?;
        let finer = [
            ("the voltages", found.electric.finer.take()),
            ("the line without its insulators", found.finer_empty.take()),
            (
                "the currents",
                found.magnetic.as_mut().and_then(|m| m.finer.take()),
            ),
        ];
        let told = field_finer::told_of(job, finer);
        let values = values(&found);
        let e = found.electric;
        let step = Step {
            forms: vec![
                FieldValues::plain(CONDUCTORS.fields[0], e.potential),
                FieldValues::directed(
                    CONDUCTORS.fields[1],
                    e.field.iter().map(|v| KILO * *v).collect(),
                ),
            ],
            ..Step::default()
        };
        let skin = WaveSkin {
            nodes: e.nodes,
            triangles: e.triangles,
            faces: e.faces,
            bodies: e.bodies,
        };
        let mut notes = e.notes;
        notes.extend(told);
        let of_currents = found.magnetic.map(|m| m.notes).unwrap_or_default();
        for n in of_currents {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        for b in bodies {
            let data = b.material.as_ref().map(|m| m.full_data());
            let metal = data.filter(|d| d.conducts_at(kelvin));
            notes.extend(metal.and_then(|d| without_permeability(b.name, &d)));
        }
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(computed(values, skin, vec![step], e.elements, notes, &ids))
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CONDUCTORS,
    engine: Engine::Own(&ConductorEngine),
    entries: None,
    create: |_| study(&CONDUCTORS),
    loads: &[|_| load(&CONDUCTOR_START), |_| load(&CONDUCTOR_END)],
    group: "tb_ana_conductors",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_conductors", icons::CONDUCTORS),
        ("ana_conductor_start", icons::START),
        ("ana_conductor_end", icons::END),
    ],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_conductors", "Conductor Matrix", ""),
    (
        "prompt_ana_case_conductors",
        "Say what is around the conductors and where the room ends, then OK",
        "",
    ),
    (
        "map_ask_conductors",
        "Which resistances, inductances and capacitances do conductors have in a circuit?",
        "",
    ),
    ("tb_ana_conductors", "Conductors", ""),
    ("ana_conductor_start", "Conductor Start", ""),
    ("ana_conductor_end", "Conductor End", ""),
    (
        "err_ana_no_conductor_case",
        "Add a Conductor Matrix first",
        "",
    ),
    (
        "ana_conductor_voltage",
        "Voltage, first conductor at 1 V",
        "",
    ),
    ("ana_conductor_electric", "Electric field at 1 V", ""),
    ("ana_conductor_pair", "Capacitance between them", ""),
    ("ana_conductor_loop", "Inductance there and back", ""),
    ("ana_conductor_resistance", "Largest resistance", ""),
    ("ana_conductor_line", "Wave impedance as a line", ""),
    ("ana_conductor_permittivity", "Effective permittivity", ""),
    ("f_ana_conductor_capacitances", "Capacitances", ""),
    ("f_ana_conductor_inductances", "Inductances", ""),
    ("f_ana_conductor_resistances", "Resistances", ""),
    ("ana_col_conductor", "Conductor", ""),
    ("ana_col_conductor_other", "With", ""),
    ("ana_col_conductor_between", "Between them", ""),
    ("ana_col_conductor_maxwell", "Entry of the matrix", ""),
    ("ana_col_conductor_inductance", "Inductance", ""),
    ("ana_col_conductor_coupling", "Coupling", ""),
    ("ana_col_conductor_resistance", "Resistance", ""),
];

const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const KEPT: &str = "Study::loads (Load::Form)";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_conductors",
        summary: en("Adds a case that works out the capacitances, resistances and inductances of conductors as a circuit needs them, and the wave impedance of a line."),
        when: en("For cables, bus bars, printed lines, connectors and windings: the values that stand for them in a circuit."),
        steps: &[
            en("Give every body a material. Every conductor counts as one of the matrix; those that touch are one."),
            en("Click Conductor Matrix, say where the room ends, and click OK."),
            en("For resistances and inductances click Conductor Start on one end of each conductor and Conductor End on the other ends."),
            en("Click Compute. Results lists the matrices."),
        ],
        inputs: &[
            en("Permittivity around the bodies: 1 for air."),
            en("Radius of the room over the bodies': beyond it the field goes on by a formula."),
            en("Room ends flat along X, Y, Z: at the ends of the bodies. Both ends make a slice of a line without end; two conductors in it get their wave impedance."),
            en("Size and order of the elements come from the mesh of the study."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until the matrices change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes. The fields of the voltages and of the currents get a mesh each."),
        ],
        creates: en("Conductor Matrix.n with its ends, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The picture shows the first conductor at 1 V and the others without a charge. Currents are steady: at high frequency they crowd into the skin, the resistance grows and the inductance falls a little. Metals that are iron need a relative permeability."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CONDUCTORS); forms::waves::conductors -> kangal_analysis::waves::conductor_matrix", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_conductor_start",
        summary: en("Marks the end of a conductor where its current comes in."),
        when: en("In a Conductor Matrix, one for each conductor whose resistance and inductance are wanted."),
        steps: &[en("Click the end face of one conductor, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of one conductor whose material has a resistivity."),
        ],
        creates: en("Conductor Start.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Put the starts of conductors side by side at the same end: the signs of the inductances between them follow from it."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_conductor_end",
        summary: en("Marks where the currents of the conductors leave."),
        when: en("Together with Conductor Start."),
        steps: &[en("Click the other end face of every conductor, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: all the ends together."),
        ],
        creates: en("Conductor End.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("One item can hold the ends of all conductors."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::electro::{
        ElectricResult, ElectrodeResult, MagneticResult, WindingResult,
    };

    #[test]
    fn numbers_come_in_the_units_of_the_form() {
        let electrode = |name: &str| ElectrodeResult {
            name: name.into(),
            voltage: 0.0,
            charge: 0.0,
        };
        let winding = |name: &str, resistance| WindingResult {
            name: name.into(),
            current: 1.0,
            turns: 1.0,
            linkage: 0.0,
            resistance: Some(resistance),
        };
        let mut r = ConductorResult {
            electric: ElectricResult {
                electrodes: vec![electrode("A"), electrode("B")],
                capacitance: vec![vec![5e-12, -4e-12], vec![-4e-12, 6e-12]],
                ..Default::default()
            },
            ..Default::default()
        };
        let v = values(&r);
        assert!(v.fits(&CONDUCTORS) && !v.tables.contains_key("conductor_inductances"));
        assert!((v.numbers["between"][0] - 4.0).abs() < 1e-12);
        r.magnetic = Some(MagneticResult {
            windings: vec![winding("A", 1e-3), winding("B", 2e-3)],
            inductance: vec![vec![4e-9, 3e-9], vec![3e-9, 5e-9]],
            ..Default::default()
        });
        let v = values(&r);
        assert!(v.fits(&CONDUCTORS));
        assert_eq!(v.numbers["largest_resistance"], [2e-3]);
        assert!((v.numbers["loop_inductance"][0] - 3e-6).abs() < 1e-18);
        assert_eq!(v.tables["conductor_inductances"].len(), 3);
    }
}
