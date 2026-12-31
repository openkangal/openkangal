// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the description of the `.kanalysis` file
//! (analysis_format.rs) that came with several bodies: bodies, connections,
//! groups of faces and what a solution says of them.

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);
const PATH: &str = "The ids of the components from the analysed product down to the part of the body, the outermost first (product format, `Component.id`). Absent when a part is analysed.";

pub(super) const BODY: TypeDef = TypeDef {
    name: "AnalysedBody",
    doc: "A solid of the analysed product, or of a part with several, and how it takes part.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        req("name", Ty::Str, "What it was called when it was found (`Pump.1\\Flange.2`)."),
        opt("component", Ty::Arr(&Ty::Uint), PATH),
        req("body", Ty::Uint, "The feature id of the body in its part."),
        opt("on", Ty::Bool, "`false`: left out of the computation. Default: `true`."),
        opt("material", Ty::Uint, "The id of a material of the analysis' own. Absent: the study's, else the one the body has in its part."),
        opt("mesh", Ty::Uint, "The id of a mesh whose settings count for this body. Absent: those of the study's."),
        f("size", Ty::Num, false, "mm", "The element size in place of that of its mesh."),
        opt("grain", Ty::Obj("Grain"), "Where its material points, for a material whose values differ by direction. Absent: along the axes of the document; studies of strength then take the values along x for every direction."),
        opt("stiffer", Ty::Obj("Varies"), "How many times as stiff its material is at each place, above 0; without `sums`. Only in static, nonlinear, frequency, buckling and response studies. Absent: once."),
        f("locked", VEC3, false, "MPa", "The stress in it before anything loads it, along the axes of its material. In the same studies. Absent: none."),
        opt("flaws", Ty::Obj("Flaws"), "The small holes a scan shows in it, which make it softer and lighter. In static, frequency, buckling and response studies. Absent: none."),
    ]),
};

pub(super) const FLAWS: TypeDef = TypeDef {
    name: "Flaws",
    doc: "Small holes in a body as a scan showed them, in cubes of a grid along the axes of its part.",
    shape: Shape::Object(&[
        req("scan", Ty::Str, "What the scan was called. Informational."),
        f("voxel", Ty::Num, true, "mm", "The side of a cube, above 0."),
        f("from", VEC3, true, "mm", "The middle of the cube 0, 0, 0."),
        req("holes", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Uint))), "Of each hole its rows of cubes along x: the three numbers of the first cube, and how many there are."),
        opt("slim", Ty::Uint, "Flat or long holes that were left out. Default: 0."),
        opt("small", Ty::Uint, "Holes that were too small to count. Default: 0."),
    ]),
};

pub(super) const GRAIN: TypeDef = TypeDef {
    name: "Grain",
    doc: "The material axes of a body.",
    shape: Shape::Object(&[
        req("from", Ty::Obj("GrainFrom"), "The three directions they are counted from."),
        req("first", Ty::Uint, "Which of these the material's x axis lies along, 0 to 2; its y and z axes lie along the ones after it in turn."),
        f("angle", Ty::Num, false, "deg", "Then turned about the material's z axis, x towards y. Default: 0."),
    ]),
};

pub(super) const GRAIN_FROM: TypeDef = TypeDef {
    name: "GrainFrom",
    doc: "Three directions, in the axes of the analysed document.",
    shape: Shape::Choice(&[
        unit("Part", "Those of the document."),
        value(
            "System",
            Ty::Arr(&VEC3),
            "Three unit vectors square to each other.",
        ),
        fields(
            "Round",
            &[
                f("through", VEC3, true, "mm", "A point of a line."),
                req("along", VEC3, "Its direction, any length above 0."),
            ],
            "Outwards, round and along a line, so they turn with the place.",
        ),
    ]),
};

pub(super) const SIMPLER: TypeDef = TypeDef {
    name: "Simpler",
    doc: "How a body is computed on in a simpler shape than it is drawn in.",
    shape: Shape::Object(&[
        opt("component", Ty::Arr(&Ty::Uint), PATH),
        req("body", Ty::Uint, "The feature id of the body in its part."),
        opt("away", Ty::Arr(&Ty::Arr(&Ty::Any)), "The persistent names (`FaceName` of the part format) of the faces taken away, step by step: the faces of a step go together and those beside them are carried on over the gap; a later step is of what the ones before it left. A face the body no longer has is passed over. Default: none."),
        f("below", Ty::Num, false, "mm", "The size up to which its detail was looked for. Informational. Absent: not known."),
        opt("stand_in", Ty::Obj("StandIn"), "A plain body in its place, of the same mass; `away` then does not count. Absent: none."),
    ]),
};

pub(super) const STAND_IN: TypeDef = TypeDef {
    name: "StandIn",
    doc: "A plain body in place of another.",
    shape: Shape::Choice(&[
        unit(
            "Box",
            "The smallest box around it along its own directions.",
        ),
        unit("Cylinder", "The smallest round bar around it."),
    ]),
};

pub(super) const PLACE: TypeDef = TypeDef {
    name: "BodyPlace",
    doc: "A body by its place.",
    shape: Shape::Object(&[
        opt("component", Ty::Arr(&Ty::Uint), PATH),
        req("body", Ty::Uint, "The feature id of the body in its part."),
    ]),
};

pub(super) const CONNECTION: TypeDef = TypeDef {
    name: "Connection",
    doc: "How two groups of faces hold on to each other.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        req("name", Ty::Str, "Its name (`Flange.1 - Gasket.1`)."),
        req("first", Ty::Obj("Side"), "The faces of the first side; of a bolt those under its head."),
        opt("second", Ty::Obj("Side"), "The faces of the second side; of a bolt those under its nut, or the threaded hole. A spring or a joint of a mechanism without them stands on the ground."),
        req("behaviour", Ty::Obj("Behaviour"), "What the sides can do to each other."),
        opt("line", Ty::Arr(&Ty::Obj("Support")), "The edges a weld runs along. Default: found, where edges of one side lie on the other."),
        opt("start", Ty::Obj("Start"), "Where they stand before any load. Default: `Closed`."),
        f("reach", Ty::Num, false, "mm", "Parts of the faces further apart than this are not joined. Absent: in proportion to the elements."),
        opt("same_size", Ty::Bool, "`true`: the faces of both sides are meshed with the smaller of their element sizes. Default: `true` for `Touching`, `Friction` and `Rough`, else `false`."),
        opt("same_mesh", Ty::Bool, "`true`: the two bodies are meshed at once, and faces of them that lie on each other with the same outline get the same elements. Default: `false`."),
        opt("heat", Ty::Obj("HeatPass"), "How heat passes between the sides in a study of heat; not of a bolt or a spring. Default: `Perfect`."),
        f("contact_resistance", Ty::Num, false, "\u{3a9}·mm²", "The electrical resistance of 1 mm² of its faces, above 0, where a current makes heat. Absent: none."),
        f("most_friction", Ty::Num, false, "MPa", "Of `Friction`: it holds no more than this, above 0, however hard the faces are pressed. Absent: no limit."),
        opt("wear", Ty::Obj("Wearing"), "Of `Touching` and `Friction`, in nonlinear statics: what its faces lose where they rub. Absent: nothing."),
        opt("enters", Ty::Num, "Of `Touching`, `Friction` and `Rough`, in nonlinear statics: a pressure on the faces beside it enters where it is pressed with less than this, above 0, times that pressure. Absent: it stays out."),
        opt("on", Ty::Bool, "`false`: kept, but not computed with. Default: `true`."),
        req("origin", Ty::Obj("Origin"), "Where it comes from."),
        opt("reason", Ty::Str, "Why it was proposed, in words."),
        opt("measured", Ty::Obj("Measured"), "What was measured when it was found."),
        opt("bolt", Ty::Obj("FoundBolt"), "The bolt it was found for; kept when the behaviour is another one."),
        opt("alike", Ty::Uint, "The same number (the id of one of them) in all connections that differ only in their place, such as the bolts of a flange. It need not be in use any more."),
    ]),
};

pub(super) const WEARING: TypeDef = TypeDef {
    name: "Wearing",
    doc: "What the faces of a connection lose where they rub: depth over pressure and way.",
    shape: Shape::Object(&[
        req("sides", Ty::Arr(&Ty::Num), "Of the first and the second side, in 1e-6 mm³ for each N and m; 0 or more, and one above 0."),
        opt("repeats", Ty::Num, "How often the way of the study is gone; above 0. Default: 1."),
    ]),
};

pub(super) const HEAT_PASS: TypeDef = TypeDef {
    name: "HeatPass",
    doc: "How heat passes between two faces.",
    shape: Shape::Choice(&[
        unit("Perfect", "Both have one temperature."),
        value("Conductance", Ty::Num, "W/(m²·K), 0 or more; 0: none passes."),
        value("Air", Ty::Num, "Through still air in the gap as drawn and this much more for the roughness, mm, 0 or more."),
        fields("Radiation", &[
            req("emissivity", Ty::Arr(&Ty::Num), "Of the first and the second side, above 0 and up to 1."),
            req("air", Ty::Bool, "Still air fills the gap; else nothing does."),
        ], "By radiation across the gap as drawn, as between wide plates."),
        fields("Filled", &[
            f("thick", Ty::Num, true, "mm", "How thick, above 0."),
            f("conducts", Ty::Num, true, "W/(m\u{b7}K)", "How well it conducts, above 0."),
        ], "Through a paste, a glue, a pad, paint or scale between the sides, which is not drawn."),
        fields("Pressed", &[
            f("pressure", Ty::Num, true, "MPa", "On the area that is drawn, above 0."),
            f("hardness", Ty::Num, true, "MPa", "Of the skin of the softer metal, above 0."),
            f("roughness", Ty::Arr(&Ty::Num), true, "mm", "Root mean square of the first and the second side, above 0."),
            req("slope", Ty::Num, "The mean slope of the flanks of that roughness, above 0."),
            req("air", Ty::Bool, "Still air between the tips; else nothing."),
        ], "Bare metal pressed on bare metal: through the tips that touch and what is between them."),
    ]),
};

pub(super) const SIDE: TypeDef = TypeDef {
    name: "Side",
    doc: "The faces of one side of a connection.",
    shape: Shape::Object(&[
        opt(
            "faces",
            Ty::Arr(&Ty::Obj("Support")),
            "Faces picked or found. Default: none.",
        ),
        opt(
            "groups",
            Ty::Arr(&Ty::Uint),
            "The ids of face groups whose faces belong to it too. Default: none.",
        ),
    ]),
};

pub(super) const BEHAVIOUR: TypeDef = TypeDef {
    name: "Behaviour",
    doc: "What the two sides of a connection can do to each other.",
    shape: Shape::Choice(&[
        unit("Bonded", "They move as one."),
        unit("Sliding", "They slide on each other and never part."),
        unit("Touching", "They slide without friction and may part."),
        value("Friction", Ty::Num, "They may part; while they touch they slide only when pushed along harder than this many times the pressure."),
        unit("Rough", "They may part; while they touch they do not slide."),
        fields("Bolt", &[
            f("preload", Ty::Num, false, "N", "The tension after tightening. Absent: none."),
            f("diameter", Ty::Num, false, "mm", "Of the shank. Absent: that of `bolt`."),
            f("head", Ty::Num, false, "mm", "The diameter of the ring that is loaded at both ends. Absent: that of `bolt`, else 1.6 times the shank."),
            opt("tightened", Ty::Obj("Tightened"), "How it is tightened. Default: `Torque`."),
            f("engaged", Ty::Num, false, "mm", "How much of its thread is in the part. Absent: it has a nut, or it is not known."),
            opt("breaks", Ty::Obj("BreakValues"), "When it breaks in a drop or an impact. Absent: never."),
        ], "A beam from side to side in place of the solids of the bolt."),
        fields("Spring", &[
            f("stiffness", VEC3, true, "N/mm", "Along X, Y and Z."),
            f("turning", VEC3, false, "N·m/rad", "About X, Y and Z. Default: 0."),
        ], "A spring between the middles of the sides."),
        fields("Weld", &[
            req("form", Ty::Obj("WeldForm"), "Its shape."),
            opt("repeats", Ty::Num, "How often the loads come and go in the life of the part. Absent: its life is not judged."),
            opt("fine", Ty::Bool, "Elements as small as its throat beside a seam, whatever the size of the mesh. Default: true."),
            opt("seam", Ty::Uint, "The `number` of the weld of the product it stands for: `form` is as last taken from that. Absent: typed."),
            opt("breaks", Ty::Obj("BreakValues"), "When it breaks in a drop or an impact. Absent: never."),
        ], "A weld between the faces; what else touches is another connection."),
        fields("Glued", &[
            f("thickness", Ty::Num, true, "mm", "Of the layer."),
            f("young", Ty::Num, true, "MPa", "Of the glue."),
            req("poisson", Ty::Num, "Of the glue, from 0 to below 0.5."),
            f("strength", VEC3, true, "MPa", "Two values: the pull and the shear it stands."),
            f("toughness", VEC3, false, "N/mm", "Two values: the work to tear and to shear off each mm². Absent: it breaks at once."),
            opt("mix", Ty::Num, "The exponent, above 0, of the law of Benzeggagh and Kenane for pull and shear together. Absent: their parts of the work add up to 1."),
            opt("friction", Ty::Num, "Where it let go. Default: 0."),
        ], "A layer of glue: it holds until it lets go, then the sides may part."),
        fields("Joint", &[
            req("motions", Ty::Arr(&Ty::Obj("Motion")), "Six values: along its axis and the two directions square to it, then about them."),
            opt("axis", VEC3, "The direction of its axis. Absent: that of the first round face of its sides."),
        ], "A joint of a mechanism or a bushing between the middles of the sides."),
        fields("Strut", &[
            f("stiffness", Ty::Num, true, "N/mm", "0: a damper only."),
            f("tension", Ty::Num, false, "N", "How hard it pulls before any load acts; below zero it pushes. Default: 0."),
            f("damping", Ty::Num, false, "N·s/mm", "The force for each speed between its ends, in studies of shaken parts. Default: 0."),
        ], "A spring and a damper along the line between the middles of the sides."),
    ]),
};

pub(super) const BREAK_VALUES: TypeDef = TypeDef {
    name: "BreakValues",
    doc: "When a bolt or a weld breaks: when the squares of its shares of these limits add up to 1. At least one is above 0.",
    shape: Shape::Object(&[
        f("pull", Ty::Num, true, "N", "Along its axis; 0: not by this one. Of a seam N/mm, the force on each mm of it whichever way it goes, and the only limit it has."),
        f("across", Ty::Num, false, "N", "Across its axis. Default: 0, not by this one."),
        f("bending", Ty::Num, false, "N·m", "Bending moment. Default: 0, not by this one."),
        f("twisting", Ty::Num, false, "N·m", "Moment about its axis. Default: 0, not by this one."),
        f("energy", Ty::Num, false, "J", "Taken while it lets go; of a seam J/m. Default: 0, it is gone at once."),
    ]),
};

pub(super) const START: TypeDef = TypeDef {
    name: "Start",
    doc: "Where the sides stand before any load.",
    shape: Shape::Choice(&[
        unit(
            "Closed",
            "They just touch, whatever small gap or overlap the shapes have.",
        ),
        unit(
            "AsDrawn",
            "As the shapes are: a gap has to close, an overlap presses.",
        ),
        value(
            "Gap",
            Ty::Num,
            "This gap everywhere, mm; below zero a press fit.",
        ),
    ]),
};

pub(super) const ORIGIN: TypeDef = TypeDef {
    name: "Origin",
    doc: "Where a connection comes from. Finding again brings a found one up to date and leaves the others as the user set them.",
    shape: Shape::Choice(&[
        unit("Found", "Found, and not touched since."),
        unit("Changed", "Found, then changed by the user."),
        unit("User", "Made by hand."),
    ]),
};

pub(super) const MEASURED: TypeDef = TypeDef {
    name: "Measured",
    doc: "What was measured when a connection was found.",
    shape: Shape::Object(&[
        f("area", Ty::Num, true, "mm²", "The area that touches."),
        f("gap", VEC3, true, "mm", "Two values: the smallest and the largest gap; below zero where the bodies are in each other."),
    ]),
};

pub(super) const FOUND_BOLT: TypeDef = TypeDef {
    name: "FoundBolt",
    doc: "The bolt a connection was found for. Its line is in the coordinates of the part of the first of `fasteners`, so it moves with that component.",
    shape: Shape::Object(&[
        f("origin", VEC3, true, "mm", "On the axis, where the head presses."),
        req("axis", VEC3, "The direction from there to the other end; of length 1."),
        f("diameter", Ty::Num, true, "mm", "Of the shank."),
        f("clamped_length", Ty::Num, true, "mm", "From the head to the nut or to the threaded hole."),
        f("bearing", Ty::Arr(&Ty::Num), false, "mm", "The outer radius of the ring that presses at the head and at the other end; of a threaded hole its radius. Absent: not measured."),
        req("fasteners", Ty::Arr(&Ty::Obj("BodyPlace")), "The bodies it stands for: the one with the shank, then its nuts."),
    ]),
};

pub(super) const GROUP: TypeDef = TypeDef {
    name: "FaceGroup",
    doc: "Faces with a name, used by restraints, loads, local sizes and connections.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        req("name", Ty::Str, "Its name."),
        req(
            "picked",
            Ty::Arr(&Ty::Obj("Support")),
            "The faces picked for it.",
        ),
        opt(
            "rule",
            Ty::Obj("FillRule"),
            "Which other faces were taken. Default: `Picked`.",
        ),
        opt(
            "found",
            Ty::Arr(&Ty::Obj("Support")),
            "The faces the rule found besides. Default: none.",
        ),
        opt(
            "asks",
            Ty::Any,
            "With the rule `Asked`: what the faces have to be, as one test, `{\"test\": ...}`, or tests put together with `all_of`, `any_of` and `except`. `found` holds what it found, so a reader need not ask it.",
        ),
        opt(
            "dropped",
            Ty::Arr(&Ty::Obj("Support")),
            "Faces the rule finds that are left out. Default: none.",
        ),
        opt(
            "by_itself",
            Ty::Bool,
            "What the rule finds after a change of the part is taken without a question. Default: false.",
        ),
    ]),
};

pub(super) const FILL_RULE: TypeDef = TypeDef {
    name: "FillRule",
    doc: "How a group was filled. The faces are stored: a reader need not apply the rule.",
    shape: Shape::Choice(&[
        unit("Picked", "The picked faces only."),
        unit(
            "SameSize",
            "Faces of the same kind and size on the bodies of the picked ones.",
        ),
        unit("SameRadius", "Cylinders of the same radius on them."),
        unit(
            "Pattern",
            "The same face of every copy a pattern or mirror made.",
        ),
        unit("Asked", "What `asks` of the group finds, on all bodies."),
    ]),
};

pub(super) const SOLVED_BODY: TypeDef = TypeDef {
    name: "SolvedBody",
    doc: "Which part of the fields belongs to a body.",
    shape: Shape::Object(&[
        req("body", Ty::Uint, "The id of the analysed body."),
        req(
            "nodes",
            Ty::Arr(&Ty::Uint),
            "Two values: its first node and the one after its last.",
        ),
        req(
            "skin",
            Ty::Arr(&Ty::Uint),
            "The same of its skin triangles.",
        ),
    ]),
};

pub(super) const JOINT: TypeDef = TypeDef {
    name: "JointValue",
    doc: "What a connection carries: the force and the moment on its first side. A weld on several lines has one for each of them.",
    shape: Shape::Object(&[
        req("connection", Ty::Uint, "The id of the connection."),
        f("at", VEC3, true, "mm", "The point the moment is about."),
        f("force", VEC3, true, "N", "The force."),
        f("moment", VEC3, true, "N·m", "The moment."),
        f(
            "area",
            Ty::Num,
            false,
            "mm²",
            "The area that touches. Default: 0.",
        ),
        f(
            "pressure",
            Ty::Num,
            false,
            "MPa",
            "The largest pressure between the faces. Default: 0.",
        ),
        f(
            "gap",
            Ty::Num,
            false,
            "mm",
            "The largest distance the faces parted. Default: 0.",
        ),
        f(
            "tension",
            Ty::Num,
            false,
            "N",
            "The tension of a bolt with all loads acting.",
        ),
        req("state", Ty::Obj("JointCondition"), "How it stands."),
        opt("detail", Ty::Obj("JointDetail"), "What a weld, a joint of a mechanism or a layer of glue carries besides."),
        opt("demands", Ty::Arr(&Ty::Obj("Demand")), "What rules ask of a weld or a bolt. Default: not judged."),
        opt("remarks", Ty::Arr(&Ty::Str), "What to know of the demands, in words. Default: nothing."),
    ]),
};

pub(super) const CONDITION: TypeDef = TypeDef {
    name: "JointCondition",
    doc: "How a connection stands under the loads.",
    shape: Shape::Choice(&[
        unit(
            "Holding",
            "All that touched still does, and nothing slides.",
        ),
        unit("Sliding", "Some or all of it slides."),
        unit("PartlyOpen", "Some of it parted."),
        unit("Open", "Nothing touches any more."),
    ]),
};
