// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves Through Ports in the window.

use super::outcome::{computed, lost, ports, step};
use super::{asked, case, icons, ports_asked, Around, FILES};
use crate::analysis::{FormValues, WAVE_GAP, WAVE_PORT, WAVE_PORTS};
use crate::engines::field_finer;
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{compute_ports, decibel};
use kangal_analysis::Watch;

struct PortsEngine;

impl OnBodies for PortsEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &WAVE_PORTS)?;
        let ports_asked = ports_asked(job, &s)?;
        let around = Around::of_ports(&s, s.get("outside"), &ports_asked);
        let (case, mut notes) = case(job, bodies, &around)?;
        let refine = field_finer::asked(job);
        let mut found = compute_ports(&case, &ports_asked, None, refine, watch)?;
        notes.extend(field_finer::told(job, found.finer.take()));
        let mut values = ports(FormValues::of(&WAVE_PORTS), &found, s.get("refer"));
        let there = &found.scattering.there;
        if there.len() > 1 && there[0] && there[1] {
            values = values.number("through", decibel(found.scattering.s.at(1, 0)));
        }
        if let Some(first) = found.driven.first() {
            values = values.table("wave_lost", lost(&case, &first.picture));
        }
        notes.extend(found.notes);
        let steps = found.driven.into_iter().map(|d| step(d.picture, 0.0));
        let steps = steps.collect();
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
    form: &WAVE_PORTS,
    engine: Engine::Own(&PortsEngine),
    entries: None,
    create: |_| study(&WAVE_PORTS),
    // The wall is made by the resonator.
    loads: &[|_| load(&WAVE_PORT), |_| load(&WAVE_GAP)],
    group: "tb_ana_wave_ports",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_wave_ports", icons::PORTS),
        ("ana_wave_port", icons::PORT),
        ("ana_wave_gap", icons::GAP),
    ],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wave_ports", "Waves Through Ports", ""),
    (
        "prompt_ana_case_wave_ports",
        "Say over which frequencies, then OK; ports are added after it",
        "",
    ),
    (
        "map_ask_wave_ports",
        "How much of an electromagnetic wave comes back at a port, and how much goes through?",
        "",
    ),
    ("tb_ana_wave_ports", "Wave ports", ""),
    ("f_ana_wave_driven", "The ports are driven", ""),
    ("ana_wave_driven_alone", "one after the other", ""),
    (
        "ana_wave_driven_together",
        "all together, as each port says",
        "",
    ),
    (
        "f_ana_wave_port_share",
        "Driven together: its part of the power",
        "",
    ),
    (
        "f_ana_wave_port_ahead",
        "Driven together: runs ahead by",
        "",
    ),
    ("f_ana_wave_together", "Ports driven together", ""),
    ("ana_col_wave_comes", "Power that comes", ""),
    ("ana_col_wave_ahead", "Runs ahead by", ""),
    (
        "ana_col_wave_goes_back",
        "Goes back, with what the others send",
        "",
    ),
    (
        "f_ana_wave_port_moved",
        "Plane of the parameters, into the part",
        "",
    ),
    ("f_ana_wave_port_pair", "Pair (0: none)", ""),
    ("f_ana_wave_pairs", "Scattering parameters of pairs", ""),
    ("ana_wave_port", "Wave Port", ""),
    ("ana_wave_gap", "Gap Port", ""),
];

const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const KEPT: &str = "Study::loads (Load::Form)";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_wave_ports",
        summary: en("Adds a case that computes what goes through the ports of a part over a range of frequencies: its scattering parameters."),
        when: en("For wave guides, connectors, filters, couplers and lines, closed by metal all around."),
        steps: &[
            en("Draw the space waves are in as bodies of air or of their insulators, and the metal where it matters. Give all of them materials."),
            en("Click Waves Through Ports, type the range of frequencies, and click OK."),
            en("Click Wave Port and pick the end faces of the guides or lines, or Gap Port for a source between two conductors."),
            en("Click Compute. Results shows reflection and transmission over the frequency, the field, and where the power goes."),
            en("Save as a file for other programs writes the scattering parameters as a Touchstone file."),
        ],
        inputs: &[
            en("Lowest and highest frequency, and the frequencies in between: most of them follow from a few that are solved in full."),
            en("Accuracy: how far a scattering parameter may be off where it is not solved in full."),
            en("Permittivity of hollows: of closed space no body stands for."),
            en("Resistivity of the metal around the bodies: 0 is a perfect metal."),
            en("Frequency, power and moment of the pictures: one picture for each mode of each port, with this power coming to it."),
            en("The ports are driven: one after the other, with a picture for each; or all together, each with its part of the power and its phase, for couplers, dividers and pairs of conductors driven against each other (half a turn apart). Of a port with several modes the first is driven."),
            en("Reference of the file: the resistance the parameters in the file refer to, for lines and gaps."),
            en("The elements are made no larger than a quarter of the shortest wave length, a twelfth when linear."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until the scattering parameters change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes. It is done at the highest frequency and that of the pictures; the range is then computed on the last mesh. The change is measured against a whole wave: 2 % is 0.02 of a parameter."),
        ],
        creates: en("Waves Through Ports.n with its ports, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Everything that is not a port or a Wave Wall ends in metal. S21 is what comes out of the second port of the wave into the first; the ports count in the order of the tree. A Steady Heat study can take the losses with power into the first port."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WAVE_PORTS); forms::waves::ports -> kangal_analysis::waves::compute_ports", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_wave_port",
        summary: en("Makes faces the end of a wave guide or a line that goes on as it is."),
        when: en("Where a wave comes in or goes out: the open end of a wave guide, a coaxial line, a printed line in its box."),
        steps: &[
            en("Click all faces of one end: air and insulators, not the metal."),
            en("Say how many modes count and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: flat, on the outside of the bodies, in one plane."),
            en("Modes: the shapes of a wave in it, from the one that goes through first. Take those that go through in the range."),
            en("Refers to: its own wave, or a given resistance; that is for a line of two conductors."),
            en("Plane of the parameters, into the part: what they would be at a place so far along the guide or line, as if the piece before it were not there. The file has them too. The guide must go on evenly up to there."),
            en("Pair: two ports with the same number are driven as one as well, against each other and together; 0: none. The first in the tree is the one that counts positive. Both need one mode and the same resistance."),
            en("Part of the power, runs ahead by: only when the study drives all ports together."),
        ],
        creates: en("Wave Port.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Leave a piece of even guide before the port, about its width: waves that die out near a bend would meet it otherwise."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_wave_gap",
        summary: en("Puts a source with a resistance between two conductors."),
        when: en("For the feed of an antenna, the end of a printed line, or a part of a circuit that is small against the wave length."),
        steps: &[
            en("Draw a small body of air or insulator that fills the gap between both conductors."),
            en("Click the face of it that reaches from one to the other, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: flat; two separate pieces of metal have to meet their rim."),
            en("Resistance: of the source; the scattering parameters refer to it."),
            en("Pair: two ports with the same number are driven as one as well, against each other and together; 0: none."),
            en("Part of the power, runs ahead by: only when the study drives all ports together."),
        ],
        creates: en("Gap Port.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Keep the face below a tenth of a wave length. The face adds a small inductance of its own, as a real feed does."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
];
