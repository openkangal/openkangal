// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help of carried masses, free parts, what bodies are made of, pressure along a
//! direction, closed rooms and of switching off.

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/standing.rs",
    "crates/kangal-cmd-analysis/src/analysis_standing.rs",
    "crates/kangal-analysis/src/structure/masses.rs",
    "crates/kangal-analysis/src/structure/floating.rs",
];
const ROOM_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/closed_room.rs",
    "crates/kangal-cmd-analysis/src/analysis_standing.rs",
    "crates/kangal-analysis/src/structure/closed.rs",
    "crates/kangal-fe/src/rooms/mod.rs",
    "crates/kangal-fe/src/nonlinear/rooms.rs",
    "crates/kangal-impact/src/rooms.rs",
];
const MADE_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/made_of.rs",
    "crates/kangal-cmd-analysis/src/engines/made_of.rs",
    "crates/kangal-cmd-analysis/src/engines/plies.rs",
    "crates/kangal-analysis/src/structure/by_place.rs",
    "crates/kangal-analysis/src/laid/solid.rs",
    "crates/kangal-composite/src/through.rs",
    "crates/kangal-fe/src/directions/inside.rs",
];
const OFF_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/off.rs",
    "crates/kangal-core/src/analysis_session.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_carried_mass",
        summary: en("Lets faces carry a mass that is not modelled."),
        when: en("For whatever is fixed to the part and only weighs: a device, a load, a cover, paint."),
        steps: &[
            en("Click Carried Mass, click the faces it is fixed to and type the mass."),
            en("Choose whether it acts as a point the faces lead or is spread over them. Click OK."),
        ],
        inputs: &[
            en("Case: the study it goes into."),
            en("Faces of one body. Give each body a mass of its own."),
            en("Mass in kg, or with a unit typed."),
            en("Acts as a point: at the middle of the faces, or at a place of its own; with its moments of inertia about X, Y and Z through that point (kg\u{b7}mm\u{b2}). Spread: even over the area."),
        ],
        creates: en("Carried Mass.n below Loads, one undo step. In a static or nonlinear case weight, turning and the inertia of a free part pull on it; in a frequency or response case it swings with the part."),
        shortcuts: NONE,
        tips: en("The faces stay free to deform: a stiff device makes a part stiffer than this says. By itself it loads nothing: add an acceleration for its weight. A study that turns seen from itself, one of a bladed wheel, a rotor, an impact or a motion over time refuses it by name."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, CARRIED_MASS)); kangal_analysis::structure::CarriedMass", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_free_part",
        summary: en("Computes a part that nothing holds, or not in every direction."),
        when: en("For what flies, floats, is pulled or thrown; or when the loads balance each other and a clamp would put stress where there is none."),
        steps: &[
            en("Click Free Part and choose what keeps it. Click OK. No support is needed then."),
        ],
        inputs: &[
            en("Its inertia: the part gains speed under the loads, and the inertia of all its masses balances them. Only the directions the supports leave free: a half model keeps its symmetry."),
            en("Weak springs: for loads that balance each other. They are refused when the springs would have to carry more than a thousandth of the loads."),
        ],
        creates: en("Free Part.n below Loads of the static case, one undo step. The solution tells how fast the part gains speed and turning, and its displacements without that motion."),
        shortcuts: NONE,
        tips: en("The material needs a density. A part that turns already needs a Rotation beside: the loads do not say how fast it turns."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FREE_PART)); kangal_analysis::structure::Floating", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_plies_in_body",
        summary: en("Computes the solid of a Layup with the stiffness and the strength of each of its plies."),
        when: en("For thick laminates, and where they are held, bent sharply or joined, so that the stress through the plies counts. For thin walls a Thin Part case is quicker and knows the order of the plies in every element."),
        steps: &[
            en("Make the solid in the Layup and a mesh of its body. Several elements through the thickness, one through each ply at best."),
            en("Click Plies in Body, choose what the plies fail by and click OK. No face is needed: all bodies with a Layup are taken; faces pick among several."),
        ],
        inputs: &[
            en("Case: a static or a frequency study."),
            en("Directions of the draped cloth: the way the fibres really lie. Off: every ply keeps its angle."),
            en("Plies fail by: what the reserve is judged by, as in Thin Part. Shear between the plies is judged beside it, together with the pull that opens them."),
            en("Warmer than when cured: below 0 for a part cooled after hardening. The shrinking of the resin is that of the ply material."),
        ],
        creates: en("Plies in Body.n below Loads, one undo step. The notes of the solution name the weakest ply, its place and how it gives way; the safety factor and its picture are those of the plies."),
        shortcuts: NONE,
        tips: en("An element that holds several plies takes one stiffness in place of them, and the notes say how many do: pulled it is right, bent it does not know their order. The reserve is on the whole stress, that of the cure with it, so above 1 it holds. The stress drawn is that of the element, not of a ply; Fatigue and other studies that go on from a stress do not take it. A body that Bodies makes stiffer in some places or stresses before the loads is refused: its plies have a stiffness and a stress of their own. The body still needs a material, which gives the density."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, PLIES_IN_BODY)); kangal_analysis::laid::LaidSolid", MADE_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_bars_inside",
        summary: en("Puts bars into a body without modelling or meshing them."),
        when: en("For steel in concrete, wires in rubber or plastic, stiff rods cast in: many thin bars that carry along themselves."),
        steps: &[
            en("Click Reinforcing Bars and type the points of the first bar, two at least."),
            en("Type its diameter, modulus and strength; for a row of them the number and the way from one to the next. Click OK."),
        ],
        inputs: &[
            en("Case: a static or a frequency study."),
            en("A face of the body they are in, when the study has several."),
            en("Points: X, Y and Z along the axes of the part, one point in a row. The bar goes straight from each to the next and must stay inside the body."),
            en("Diameter, elastic modulus and strength; with a strength of 0 the bars are not judged."),
        ],
        creates: en("Reinforcing Bars.n below Loads, one undo step. The notes of the solution tell the largest stress in them and where; with a strength they count in the safety factor."),
        shortcuts: NONE,
        tips: en("They move with the body: they do not slip, yield or bend, and the body does not crack. They take the place of the body where they lie, and their mass is not added. They are refused with a warming, whose growth in them is not known, and in studies about a loaded state."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, BARS_INSIDE)); kangal_fe::directions::Inside", MADE_FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_face_coat",
        summary: en("Gives faces a thin layer that stiffens the body."),
        when: en("For plating, enamel, glued foil or a skin on foam, far thinner than an element."),
        steps: &[
            en("Click Coat, click the faces, type the thickness and the elastic constants and click OK."),
        ],
        inputs: &[
            en("Case: a static or a frequency study."),
            en("Faces it lies on."),
            en("Thickness, elastic modulus and Poisson's ratio of the coat."),
        ],
        creates: en("Coat.n below Loads, one undo step."),
        shortcuts: NONE,
        tips: en("The coat only stretches with the face; it does not bend by itself, come off or weigh, and its own stress is not told. It lies on the surface as drawn, not half its thickness above. Not with a warming or in studies about a loaded state."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FACE_COAT)); kangal_fe::directions::Coat", MADE_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_pressure_along",
        summary: en("Presses on faces along one direction, whatever way they look."),
        when: en("For snow, wind, a stream or friction along a surface; for a pressure square to the faces take Pressure."),
        steps: &[
            en("Click Directed Pressure, click the faces, type the pressure and the direction and click OK."),
        ],
        inputs: &[
            en("Case: the study it goes into."),
            en("Faces it acts on."),
            en("Pressure: force for each area, in the unit shown or with one typed."),
            en("Direction X, Y, Z along the axes of the part; its length does not count."),
            en("On the area seen along it: the pressure counts for the area as seen along the direction, and only on faces that look against it. Off: for the whole area of every face."),
        ],
        creates: en("Directed Pressure.n below Loads, one undo step."),
        shortcuts: NONE,
        tips: en("The direction stays as it is when a nonlinear case turns the faces."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, PRESSURE_ALONG)); kangal_analysis::Action::Along", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_closed_room",
        summary: en("Fills a room that faces close all round with a gas or a liquid, which presses by the volume that is left."),
        when: en("For air springs, bags, tyres, bellows, sealed boxes and full tanks: where the pressure rises as the walls come nearer. For a pressure that stays the same take Pressure."),
        steps: &[
            en("Click Closed Room and click every face that looks into the room, of one body or of several."),
            en("Choose what it is full of, type the pressure above that outside and click OK."),
        ],
        inputs: &[
            en("Case: a nonlinear static study or a nonlinear motion with large displacements, a drop test or an impact."),
            en("Faces: all those round the room. Where one is missing, the study names the place of the open edge. Bodies with meshes of their own may close it together where their edges meet."),
            en("Full of a gas, a liquid, or a liquid with gas above it, which is given in percent of the volume."),
            en("Pressure above that outside, as a gauge shows it, and the absolute pressure outside. A gas presses back by its absolute pressure, so both count; the result tells both. At 0 it is shut in under the pressure outside."),
            en("A gas that is pressed quickly keeps its heat: exponent 1.4 for air, for swings and blows. Slowly: 1. In between it lies between the two: compute both. Or an exponent of its own."),
            en("Bulk modulus of the liquid: about 2200 MPa for water."),
            en("Has this pressure where the filling ends: in a nonlinear case the walls give way under it first, and then the room is closed. At the volume as drawn: the pressure falls as the walls give way. In a blow both mean the volume at its start."),
            en("Cut by planes of symmetry: the open edges lie in planes square to X, Y or Z, and the part that is there stands for the whole room."),
            en("Area of a hole: in a drop or an impact the gas leaves through it, no faster than sound. A sharp edge lets the jet fill 0.6 of it. 0: none. With the temperature and the gas constant of the gas, 287.05 for air."),
        ],
        creates: en("Closed Room.n below Loads, one undo step. The solution tells pressure and volume at the end, the highest pressure, and what left through the hole; Results draws the pressure over the load or the time."),
        shortcuts: NONE,
        tips: en("In a nonlinear case the room is filled by the factor of the load: put it into the first load step and the push into the next. With a table over the time in a blow gas is let in. A liquid that is pulled below no pressure at all is told: a real one boils. The gas has no weight and does not slosh; for that take the Splashing study."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, CLOSED_ROOM)); kangal_analysis::structure::ClosedRoom", ROOM_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_force_pair",
        summary: en("Pulls two sides of a part together, or pushes them apart, with two equal forces."),
        when: en("For a clamp, a tool or a spring that is not drawn and holds on to both sides: together the two forces have no resultant, so the supports carry nothing of them."),
        steps: &[
            en("Click Pair of Forces, click the face of one side, then the face or faces of the other."),
            en("Type the force and click OK."),
        ],
        inputs: &[
            en("Case: the study it goes into."),
            en("Faces: the first one is one side, all the others together are the other. Faces of groups come behind those clicked."),
            en("Force that pulls them together, in the unit shown or with one typed; negative pushes them apart. It acts on the line between the middles of both sides."),
        ],
        creates: en("Pair of Forces.n below Loads, one undo step."),
        shortcuts: NONE,
        tips: en("Each force is spread evenly over its side. In a nonlinear case with large displacements both keep the direction of the parts as drawn."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FORCE_PAIR)); force_pair", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_switch",
        summary: en("Switches the selected restraints and loads off, or on again."),
        when: en("To see what one of them does, or to keep one for later without deleting it."),
        steps: &[en("Select them in the tree and click Switch Off / On. When some of them are on, those are switched off.")],
        inputs: &[],
        creates: en("One undo step. What is off is kept with its values, struck out at the end of its set, and the study is computed, reported and compared as if it were not there."),
        shortcuts: en("The menu of its row in the tree."),
        tips: en("Values another study gave to it come back with it, unless that study is gone."),
        dev: dev("Session::switch_analysis_items -> Analysis::switch", OFF_FILES, "Study::off"),
    },
];
