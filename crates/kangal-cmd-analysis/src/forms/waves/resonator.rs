// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonator study in the window.

use super::outcome::{computed, lost, step};
use super::{asked, case, icons, Around, FILES, GIGA};
use crate::analysis::{FormCell, FormValues, Weight, RESONATOR, WAVE_MATERIAL, WAVE_WALL};
use crate::engines::field_finer;
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::room::cell;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{compute_resonator, Resonances, Resonating, ResonatorResult};
use kangal_analysis::Watch;

struct ResonatorEngine;

/// More than this part of the energy lost in a period: the losses are not
/// small any more, and the resonance is worked out without them.
const POOR: f64 = 10.0;

fn values(r: &ResonatorResult) -> FormValues {
    let hertz = |m: &Resonating| m.frequency / GIGA;
    let row = |m: &Resonating| -> Vec<FormCell> {
        let strongest = m
            .picture
            .electric
            .iter()
            .copied()
            .fold(0.0, kangal_field::larger);
        vec![
            hertz(m).into(),
            cell(m.quality),
            cell(m.quality_of_metal),
            cell(m.quality_of_filling),
            (1e-3 * strongest).into(),
        ]
    };
    let mut out = FormValues::of(&RESONATOR)
        .numbers("resonances", r.modes.iter().map(hertz).collect())
        .table("resonances", r.modes.iter().map(row).collect());
    let Some(first) = r.modes.first() else {
        let text = "No resonance was found: the space is too small for the mesh.";
        return out.say(Weight::Warning, text);
    };
    out = out.number("lowest", hertz(first));
    out = match first.quality {
        Some(q) => out.number("quality", q),
        None => out.say(
            Weight::Note,
            "Nothing loses anything here, so there is no quality: give the metal a resistivity \
             and the filling a loss tangent.",
        ),
    };
    let poor = r
        .modes
        .iter()
        .filter(|m| m.quality.is_some_and(|q| q < POOR));
    let poor = poor.count();
    if poor > 0 {
        let text = format!(
            "{poor} resonances have a quality below {POOR:.0}. Losses that large also move the \
             frequency, which is worked out without them."
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

impl OnBodies for ResonatorEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &RESONATOR)?;
        let around = Around {
            permittivity: s.get("permittivity"),
            outside: s.get("outside"),
            // They are what is looked for.
            range: [0.0; 2],
        };
        let (case, mut notes) = case(job, bodies, &around)?;
        let wanted = Resonances {
            count: s.count("modes"),
            joule: s.get("energy"),
            phase: s.get("phase"),
        };
        let mut found = compute_resonator(&case, wanted, field_finer::asked(job), watch)?;
        notes.extend(field_finer::told(job, found.finer.take()));
        let mut values = values(&found);
        if let Some(first) = found.modes.first() {
            values = values.table("wave_lost", lost(&case, &first.picture));
        }
        notes.extend(found.notes);
        let steps = found.modes.into_iter();
        let steps = steps.map(|m| step(m.picture, m.frequency / GIGA)).collect();
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(computed(
            values,
            found.skin,
            steps,
            found.elements,
            notes,
            &ids,
        ))
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &RESONATOR,
    engine: Engine::Own(&ResonatorEngine),
    entries: None,
    create: |_| study(&RESONATOR),
    loads: &[|_| load(&WAVE_WALL), |_| load(&WAVE_MATERIAL)],
    group: "tb_ana_waves",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_resonator", icons::RESONATOR),
        ("ana_wave_wall", icons::WALL),
        ("ana_wave_material", icons::MATERIAL),
    ],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_resonator", "Resonator", ""),
    (
        "prompt_ana_case_resonator",
        "Say how many resonances are wanted and what closes the space, then OK",
        "",
    ),
    (
        "map_ask_resonator",
        "At which frequencies does an electromagnetic wave stay in a closed space, and how long?",
        "",
    ),
    ("f_ana_resonator_modes", "Resonances", ""),
    ("f_ana_resonator_energy", "Energy of each picture", ""),
    ("ana_resonator_lowest", "Lowest resonance", ""),
    ("ana_resonator_quality", "Its quality", ""),
    ("ana_resonator_all", "Resonances", ""),
    ("f_ana_resonances", "Resonances", ""),
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_resonator",
        summary: en("Adds a case that finds the resonances of electromagnetic waves in a closed space, with their fields and how much they lose."),
        when: en("For cavities, filters, shielding boxes and dielectric resonators: which frequencies ring in them, and how sharply."),
        steps: &[
            en("Draw the space as a body of air or of its filling, or draw the metal around a hollow."),
            en("Give every body a material: a conductor, or an insulator with a relative permittivity (material window, Electricity)."),
            en("Click Resonator, set the number of resonances, and click OK. Add a Wave Wall where a face is something else, and a Wave Material where a body is."),
            en("Click Compute. Results lists the resonances; a click on a row shows its field."),
        ],
        inputs: &[
            en("Resonances: the lowest ones."),
            en("Permittivity of hollows: of the space no body stands for, inside of the metal."),
            en("Resistivity of the metal around the bodies: what closes them where nothing else is said; 0 is a perfect metal."),
            en("Energy of each picture: the fields and losses are those with this energy in the resonance."),
            en("Moment of the pictures: 0 deg when the electric field is largest, 90 deg when the magnetic one is."),
            en("Size and order of the elements come from the mesh of the study."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until the frequencies change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes."),
        ],
        creates: en("Resonator.n with its walls, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Losses are worked out from the field without them, which is good while the quality is above some tens. Space that is open to the outside is not computed: the metal has to be closed. A Steady Heat study can take the losses of the first resonance."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, RESONATOR); forms::waves::resonator -> kangal_analysis::waves::compute_resonator", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_wave_wall",
        summary: en("Says what a face is for an electromagnetic wave."),
        when: en("In a study of waves: for a plating, a thin sheet of metal such as a printed track, a plane of symmetry, or an open end."),
        steps: &[
            en("Click the faces."),
            en("Choose what they are and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of bodies waves pass through, or between two of them; there metal is a sheet without thickness."),
            en("It is: a perfect metal; a metal that loses power, far thicker than its skin; a wall the electric field runs along, such as a plane of symmetry; an open end that lets a wave out that comes straight at it; a thin sheet with a given resistance; a thin foil of metal that lets a little through; a resistor, coil or capacitor. The last three need space for waves on both sides."),
            en("Resistivity: 0.0172 ohm mm2/m for copper. Permeability: 1 for metals that are not magnetic."),
            en("Its surface: smooth or with a loss some times that of a smooth one; with the height of its roughness (the root of the mean square), at most twice the loss; or with balls of a radius on it, the usual picture of treated copper foil, whose loss goes on rising."),
            en("Coat on it: the thickness of a plating with values of its own; 0: none."),
            en("Resistance of a square: of a film, whatever its size."),
            en("Resistance, inductance, capacitance: what is 0 is not there. The way from one conductor to the other gives, with the area of the faces, the width. Keep them below a tenth of a wave length."),
        ],
        creates: en("Wave Wall.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("It counts before what the bodies on both sides say. An open end reflects a wave that comes at an angle; an Antenna study has a better outside."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_wave_material",
        summary: en("Gives a body values for waves of its own: by the frequency, and along X, Y and Z."),
        when: en("For boards over a wide range of frequencies, for water and what holds it, and for boards of woven glass that are not the same in every direction."),
        steps: &[
            en("Click a face of each body it is for."),
            en("Choose how the values follow the frequency and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: any face of a body stands for the whole body."),
            en("Its values: stay the same; follow the frequency as those of a material with an even loss, such as a board, from the pair measured at one frequency; fall at one frequency, at which its parts no longer turn with the field; or are those of pure water at the temperature of the study, up to 100 GHz and from -4 to 40 deg C."),
            en("Permittivity and loss tangent: 0 takes those of the material."),
            en("In a steady field, far above, and the frequency in the middle of the fall: for a material that falls at one frequency."),
            en("Permittivity along Y and Z: 0 is as along X. The loss tangent is the same along all."),
        ],
        creates: en("Wave Material.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("What loses power has a permittivity that falls with the frequency: a fixed pair over a range wider than 2 to 1 is told in the notes. A Resonator takes only values that stay the same. A body with directions must end before a Wave Port."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::room::text;

    #[test]
    fn numbers_come_in_the_units_of_the_form() {
        let mode = |frequency, quality| Resonating {
            frequency,
            quality,
            quality_of_metal: quality,
            quality_of_filling: None,
            picture: Default::default(),
        };
        let mut r = ResonatorResult {
            modes: vec![mode(6.2e9, Some(8000.0)), mode(7.5e9, Some(5.0))],
            ..Default::default()
        };
        let v = values(&r);
        assert!(v.fits(&RESONATOR));
        assert!((v.numbers["lowest"][0] - 6.2).abs() < 1e-12);
        assert_eq!(v.numbers["resonances"].len(), 2);
        assert_eq!(v.tables["resonances"][0][3], text("-"));
        assert_eq!(v.said[0].weight, Weight::Warning);
        r.modes = vec![mode(6.2e9, None)];
        assert_eq!(values(&r).said[0].weight, Weight::Note);
        r.modes.clear();
        assert!(values(&r).fits(&RESONATOR));
    }
}
