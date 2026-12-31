// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: heat of friction, of a moving spot and of electric currents
//! (docs/design/heat.md).

use super::analysis::dev;
use super::study_heat::{CASE, FACES, HEAT_LOAD_FILES, TABLE};
use super::{en, ToolHelp, NONE};

const CURRENT_FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/commands/analysis_heat_values.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_current.rs",
    "crates/kangal-cmd-analysis/src/heat_tables.rs",
    "crates/kangal-analysis/src/heat/current.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_friction_heat",
        summary: en("Makes heat where two bodies rub on each other."),
        when: en("For a brake, a clutch or a plain bearing whose friction power is known."),
        steps: &[
            en("Connect the faces that rub, and say in the connection how heat passes between them."),
            en("Click Friction Heat, click the rubbing faces of one or both bodies, type the heat and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: they must lie on the sides of one connection."),
            en("Heat of friction: in W for all of the common area; force times coefficient of friction times speed."),
            TABLE,
        ],
        creates: en("Friction Heat.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The heat is made between the two faces and goes to both sides, more into the one that leads it away better. A connection can have one Friction Heat."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::FrictionHeat)); engines::heat_loads -> kangal_analysis::heat::Friction", HEAT_LOAD_FILES, "Study::loads (Load::FrictionHeat)"),
    },
    ToolHelp {
        id: "ana_heat_symmetry",
        summary: en("Mirrors radiation where the part was cut in half."),
        when: en("When you compute a half or a quarter of an oven or a housing whose faces see each other."),
        steps: &[
            en("Click Symmetry Plane, click the flat faces that lie in the plane the part was cut at, and click OK."),
            en("Do the same for each other plane of symmetry."),
        ],
        inputs: &[
            CASE,
            en("Faces: flat ones; the whole model lies on one side of each."),
        ],
        creates: en("Symmetry Plane.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("Faces with Radiation that see each other also see those behind the plane. No heat passes the cut faces: give them no other load. For heat that is only conducted, a cut face needs nothing."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::HeatSymmetry)); engines::heat_loads::mirrors -> kangal_analysis::heat::Mirror", HEAT_LOAD_FILES, "Study::loads (Load::HeatSymmetry)"),
    },
    ToolHelp {
        id: "ana_moving_heat",
        summary: en("Runs a spot of heat over faces."),
        when: en("For welding, laser hardening, a torch or a grinding wheel."),
        steps: &[
            en("Make a Heat over Time case that runs as long as the spot needs, and some time to cool."),
            en("Click Moving Heat and the faces it runs over."),
            en("Click the edges of its way in their order, or type the two ends of a straight way."),
            en("Type heat, radius and speed, and click OK."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Edges of its way: one after the other from the side it starts on; without them From and To."),
            en("Heat taken in: in W; what the part takes up, not what the torch or beam gives."),
            en("Radius of the spot: 86 % of the heat lies within it."),
            en("Speed and Sets off at: when it starts and how fast it goes; before and after there is no heat."),
        ],
        creates: en("Moving Heat.n below Loads of the case, one undo step."),
        shortcuts: NONE,
        tips: en("Elements on the way should not be larger than the radius: use Local Size there. Steps are made short enough that the spot does not jump. A material with a melting range and a latent heat melts and freezes on the way."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::MovingHeat)); engines::heat_loads::spot -> kangal_analysis::heat::Spot", HEAT_LOAD_FILES, "Study::loads (Load::MovingHeat(Moving))"),
    },
    ToolHelp {
        id: "ana_voltage",
        summary: en("Gives faces an electric voltage, so that a current warms the part."),
        when: en("For busbars, heating strips and contacts whose voltage is known, and always for the side the current goes out: 0 V."),
        steps: &[
            en("Click Voltage, click the faces of one side, type its voltage and click OK."),
            en("Do the same with 0 V on the other side, or add an Electric Current there."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Voltage: in V, the same all over the faces."),
            TABLE,
        ],
        creates: en("Voltage.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The material needs its electrical resistivity: a body without it does not conduct. Bodies pass current where a connection holds them together or heat passes by a conductance, with the resistance of the contact said there; air, bolts and springs pass none. The part also has to give off its heat somewhere."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Voltage)); engines::heat_current -> kangal_analysis::heat::compute_heated_on", CURRENT_FILES, "Study::loads (Load::Voltage)"),
    },
    ToolHelp {
        id: "ana_electric_current",
        summary: en("Sends an electric current into the part through faces and warms it."),
        when: en("When the current is known: a busbar at 400 A, a fuse, a cable shoe."),
        steps: &[
            en("Click Electric Current, click the faces, type the current and click OK."),
            en("Give the faces at which it goes out a Voltage of 0 V."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Current into the part: in A for all the faces together; negative comes out."),
            en("Goes in: at one voltage, as under a cable shoe, or evenly over the area."),
            TABLE,
        ],
        creates: en("Electric Current.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("Results shows the voltage and the current density as pictures, the heat of the current and, with two terminals, the resistance. For an alternating current type its effective value; that it crowds to the surface is not counted."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Current)); engines::heat_current -> kangal_analysis::heat::compute_heated_on", CURRENT_FILES, "Study::loads (Load::Current)"),
    },
];
