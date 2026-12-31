// SPDX-License-Identifier: AGPL-3.0-or-later
//! The description of the `.kanalysis` file (docs/format/kanalysis.md):
//! one table of types, from which the field reference of the specification
//! and the JSON Schema are generated (with the machinery of `format/`), and
//! against which tests check what the program writes.

use crate::analysis::{FORMAT_NAME, FORMAT_VERSION};
use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use serde_json::Value;

#[path = "analysis_format_fasteners.rs"]
mod fasteners;
#[path = "analysis_format_fatigue.rs"]
mod fatigue;
#[path = "analysis_format_flow.rs"]
mod flow;
#[path = "analysis_format_flow_air.rs"]
mod flow_air;
#[path = "analysis_format_flow_carried.rs"]
mod flow_carried;
#[path = "analysis_format_flow_cells.rs"]
mod flow_cells;
#[path = "analysis_format_flow_fire.rs"]
mod flow_fire;
#[path = "analysis_format_flow_ice.rs"]
mod flow_ice;
#[path = "analysis_format_flow_shine.rs"]
mod flow_shine;
#[path = "analysis_format_flow_sprays.rs"]
mod flow_sprays;
#[path = "analysis_format_forms.rs"]
mod forms;
#[path = "analysis_format_hand_check.rs"]
mod hand_check;
#[path = "analysis_format_heat.rs"]
mod heat;
#[path = "analysis_format_impact.rs"]
mod impact;
#[path = "analysis_format_limits.rs"]
mod limits;
#[path = "analysis_format_made_of.rs"]
mod made_of;
#[path = "analysis_format_nonlinear.rs"]
mod nonlinear;
#[path = "analysis_format_parameter_study.rs"]
mod parameter_study;
#[path = "analysis_format_peaks.rs"]
mod peaks;
#[path = "analysis_format_response.rs"]
mod response;
#[path = "analysis_format_rotor.rs"]
mod rotor;
#[path = "analysis_format_runs.rs"]
mod runs;
#[path = "analysis_format_scheme.rs"]
mod scheme;
#[path = "analysis_format_slice.rs"]
mod slice;
#[path = "analysis_format_sources.rs"]
mod sources;
#[path = "analysis_format_structure.rs"]
mod structure;
#[path = "analysis_format_templates.rs"]
mod templates;
#[path = "analysis_format_varies.rs"]
mod varies;
#[path = "analysis_format_wall_limits.rs"]
mod wall_limits;

/// The specification and the schema as committed.
pub const SPEC_MD: &str = include_str!("../../../docs/format/kanalysis.md");
pub const SCHEMA_JSON: &str = include_str!("../../../docs/format/kanalysis.schema.json");

const VEC3: Ty = Ty::Arr(&Ty::Num);

/// The envelope is the first entry; the others follow in reading order.
pub const TYPES: &[TypeDef] = &[
    TypeDef {
        name: "Envelope",
        doc: "The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the analysis. The envelope members are those of a part file.",
        shape: Shape::Object(&[
            req("format", Ty::Str, "Always `\"kanalysis\"`. A file with another value is not an OpenKangal analysis."),
            req("version", Ty::Uint, "The format version the file was written in. This specification describes version 1."),
            opt("id", Ty::Str, "The permanent id of the document: a UUID in text form, given when the analysis is created and never changed by Save. The results file beside the document names it."),
            opt("origin", Ty::Str, "The `id` of the document this one was copied from. Absent for a document that is not a copy."),
            opt("written_by", Ty::Obj("WrittenBy"), "The program that wrote the file. Informational."),
            opt("created", Ty::Str, "When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock."),
            opt("modified", Ty::Str, "When the file was last written, in the same form."),
            opt("revision", Ty::Obj("Revision"), "Reserved for a data management system. Readers keep it verbatim and never interpret it."),
            req("document", Ty::Obj("Analysis"), "The analysis."),
        ]),
    },
    TypeDef {
        name: "WrittenBy",
        doc: "The program that wrote the file.",
        shape: Shape::Object(&[
            req("application", Ty::Str, "Program name, `OpenKangal` for this program."),
            req("version", Ty::Str, "Program version."),
        ]),
    },
    TypeDef {
        name: "Revision",
        doc: "Revision metadata, reserved for a data management system; every member is optional text, kept verbatim.",
        shape: Shape::Object(&[
            opt("label", Ty::Str, "Revision label."),
            opt("author", Ty::Str, "Who made the revision."),
            opt("date", Ty::Str, "When, RFC 3339."),
            opt("comment", Ty::Str, "Change comment."),
            opt("content_hash", Ty::Str, "Hash of the document content. Reserved."),
        ]),
    },
    TypeDef {
        name: "Analysis",
        doc: "The analysis: the part it is about, and its materials, meshes and studies as separate items that refer to each other by id.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The analysis' name. A reader that opens the file names the analysis after the file instead."),
            opt("part_number", Ty::Str, "The document's number, when it is not the name."),
            opt("description", Ty::Str, "A description."),
            opt("properties", Ty::Map(&Ty::Str), "User properties (name to text). Default: none."),
            opt("units", Ty::Str, "The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen."),
            opt("documents", Ty::Arr(&Ty::Obj("Link")), "The part or product analysed: at most one entry. Default: not chosen yet."),
            opt("bodies", Ty::Arr(&Ty::Obj("AnalysedBody")), "The bodies of an assembly or of a part with several. Default: none, a single solid is analysed (`Mesh.body`)."),
            opt("simpler", Ty::Arr(&Ty::Obj("Simpler")), "Bodies computed on without their small detail, or as plain ones; at most one entry for a body. The part does not change. Default: every body as it is drawn."),
            opt("connections", Ty::Arr(&Ty::Obj("Connection")), "How the bodies hold on to each other. Default: not at all."),
            opt("groups", Ty::Arr(&Ty::Obj("FaceGroup")), "Faces with a name. Default: none."),
            opt("materials", Ty::Arr(&Ty::Obj("OwnMaterial")), "Materials of the analysis' own. Default: none, the part's count."),
            opt("temperature", Ty::Num, "The temperature in °C the values of the materials are taken at. Default: room temperature."),
            req("meshes", Ty::Arr(&Ty::Obj("Mesh")), "The meshes; at least one."),
            req("studies", Ty::Arr(&Ty::Obj("Study")), "The studies (cases) in tree order; none in a new analysis."),
            opt("sources", Ty::Arr(&Ty::Obj("SourceCard")), "What stands on the study map for studies to be computed on. It says where a wire is drawn from; what a study uses is in the study. Default: nothing."),
            req("next_id", Ty::Uint, "The id the next item gets: greater than every id in use. Materials, meshes, studies, restraints, loads, local sizes, sensors, bodies, connections, groups, parameter studies, hand calculations and source cards share the counter; an id is never 0, never changed and never given again after its item is gone."),
            opt("counters", Ty::Map(&Ty::Uint), "Per base name (`Clamp`), how many were made: the next one is `Clamp.n+1`. Default: none."),
            opt("parameter_studies", Ty::Arr(&Ty::Obj("ParameterStudy")), "The cases computed for several values of parameters of the analysed document. Default: none."),
            opt("hand_checks", Ty::Arr(&Ty::Obj("HandCheck")), "Simple calculations the studies are held against. Default: none."),
            opt("mesh_limits", Ty::Arr(&Ty::Obj("OwnLimit")), "Limits of mesh quality that were changed; the others are the reader's usual ones. Default: none."),
            opt("report", Ty::Obj("ReportSetup"), "The report as the user set it. Absent: the usual one."),
            opt("templates", Ty::Arr(&Ty::Obj("StudyTemplate")), "Studies kept to be used again. Default: none."),
        ]),
    },
    structure::BODY,
    structure::GRAIN,
    structure::GRAIN_FROM,
    structure::FLAWS,
    structure::SIMPLER,
    structure::STAND_IN,
    structure::CONNECTION,
    structure::HEAT_PASS,
    structure::WEARING,
    structure::SIDE,
    structure::BEHAVIOUR,
    fasteners::WELD_FORM,
    fasteners::MOTION,
    fasteners::TIGHTENED,
    structure::BREAK_VALUES,
    structure::START,
    structure::ORIGIN,
    structure::MEASURED,
    structure::FOUND_BOLT,
    structure::PLACE,
    structure::GROUP,
    structure::FILL_RULE,
    TypeDef {
        name: "Link",
        doc: "The part or product. Its identity is `id`; `path` only says where it was last found (the product file's link).",
        shape: Shape::Object(&[
            req("id", Ty::Str, "The permanent `id` of its file."),
            req("kind", Ty::Str, "`part` or `product`."),
            req("name", Ty::Str, "The part's name when the analysis was last saved (its file name without the extension)."),
            opt("part_number", Ty::Str, "The part's part number when it is not `name`."),
            opt("path", Ty::Str, "Where the file was when the analysis was last saved: relative to the folder of the analysis file, with `/` between folders; absolute only when no relative path exists. Absent while the part was never saved."),
            opt("revision", Ty::Obj("LinkRevision"), "The revision of the part the analysis was saved against, as in the product file's link. Written by a vault at check-in."),
        ]),
    },
    TypeDef {
        name: "LinkRevision",
        doc: "The revision a link was saved against.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "The revision and iteration label of the document pointed to: `B.2`."),
            opt("content_hash", Ty::Str, "The content hash of that document then, with its algorithm prefix."),
        ]),
    },
    TypeDef {
        name: "OwnMaterial",
        doc: "A material studies can use in place of the part's.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("material", Ty::Any, "The `Material` of the part format (docs/format/kpart.md)."),
        ]),
    },
    TypeDef {
        name: "Mesh",
        doc: "How a body is meshed. Studies that refer to the same mesh are computed on one mesh.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Tetrahedron Mesh.1`)."),
            opt("body", Ty::Uint, "The feature id of the body meshed. Absent: the first solid of the part."),
            f("size", Ty::Num, false, "mm", "The edge length of the elements. Absent: proposed by the reader from the size of the part."),
            f("sag", Ty::Num, false, "mm", "The largest distance between an element edge and the curve it stands for. Absent: in proportion to the size."),
            opt("order", Ty::Obj("ElementOrder"), "Default: `Parabolic`."),
            opt("local_sizes", Ty::Arr(&Ty::Obj("LocalSizeItem")), "Smaller sizes on faces and edges. Default: none."),
            opt("detail", Ty::Obj("MeshDetail"), "Finer settings. Default: all as usual."),
        ]),
    },
    TypeDef {
        name: "MeshDetail",
        doc: "Finer settings of a mesh. An absent member leaves the matter to the reader.",
        shape: Shape::Object(&[
            opt("fineness", Ty::Obj("Fineness"), "How fine the mesh is where nothing else says it. Default: `Medium`."),
            f("min_size", Ty::Num, false, "mm", "The smallest size that curved faces and thin walls may ask for. Usual: an eighth of the size."),
            opt("per_circle", Ty::Uint, "Elements around a full circle, 3 to 90. Usual: 8."),
            opt("growth", Ty::Num, "How many times larger the next element may be, 1.05 to 5. Usual: 1.5."),
            opt("across", Ty::Uint, "Elements across walls and narrow gaps, 1 to 10. Usual: walls are not looked at."),
            f("leave_out", Ty::Num, false, "mm", "Edges and faces of the part smaller than this are left out of the mesh. Usual: none."),
            opt("join_slivers", Ty::Bool, "Slivers, short edges and thin ends of faces are joined with what lies beside them where the surface goes on smoothly; what carries a load stays. Usual: false."),
            opt("filling", Ty::Obj("Filling"), "With what the body is filled. Default: `Tetrahedra`."),
            opt("in_any_case", Ty::Bool, "Where the part cannot be meshed as asked for, a mesh that follows it only nearly is made, with notes that say how far it is off. Usual: false."),
            f("close_gaps", Ty::Num, false, "mm", "Gaps narrower than this are filled in that mesh. Usual: none."),
        ]),
    },
    limits::LIMIT,
    TypeDef {
        name: "Fineness",
        doc: "The usual element size, elements around a circle and growth, taken together.",
        shape: Shape::Choice(&[
            unit("VeryCoarse", "Twice the size proposed for the part."),
            unit("Coarse", "1.4 times the size."),
            unit("Medium", "The size proposed for the part."),
            unit("Fine", "0.7 of the size."),
            unit("VeryFine", "Half the size."),
        ]),
    },
    TypeDef {
        name: "Filling",
        doc: "The kind of elements a body is filled with.",
        shape: Shape::Choice(&[
            unit("Tetrahedra", "Tetrahedra."),
            unit("SweptWherePossible", "Layers of bricks and wedges where the body can be swept from one face to another, else tetrahedra."),
            unit("Swept", "Layers of bricks and wedges; a body that cannot be swept is refused."),
        ]),
    },
    TypeDef {
        name: "ElementOrder",
        doc: "The order of the elements.",
        shape: Shape::Choice(&[
            unit("Parabolic", "Ten-node tetrahedra."),
            unit("Linear", "Four-node tetrahedra."),
        ]),
    },
    TypeDef {
        name: "LocalSizeItem",
        doc: "An element size on faces and edges.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Local Size.1`)."),
            req("supports", Ty::Arr(&Ty::Obj("Support")), "The faces and edges; none for a region."),
            opt("groups", Ty::Arr(&Ty::Uint), "The ids of face groups whose faces it stands on too. Default: none."),
            req("what", Ty::Obj("LocalSize"), "The size."),
        ]),
    },
    TypeDef {
        name: "LocalSize",
        doc: "An element size.",
        shape: Shape::Object(&[
            f("size", Ty::Num, true, "mm", "Greater than 0."),
            opt("divisions", Ty::Obj("Divisions"), "On edges: so many elements along each instead of the size."),
            opt("region", Ty::Obj("SizeRegion"), "The size holds inside this region of space, not on supports."),
            opt("layers", Ty::Obj("ThinLayers"), "On faces: thin layers instead of the size. At most one of these six is given."),
            opt("joined", Ty::Obj("JoinedFaces"), "On faces and edges: what the mesh makes of the details there, instead of the size."),
            opt("swept", Ty::Obj("SweptLayers"), "On one face: the body is filled with layers from there to the face across."),
            opt("rings", Ty::Obj("HoleRings"), "On the walls of holes: rings of ordered elements round them."),
        ]),
    },
    TypeDef {
        name: "HoleRings",
        doc: "Rings of ordered elements round a cylindrical hole.",
        shape: Shape::Object(&[
            req("around", Ty::Uint, "Elements round the hole, 8 to 360."),
            f("width", Ty::Num, false, "mm", "From the rim outwards. Default: as wide as the radius."),
            opt("count", Ty::Uint, "How many rings, 1 to 30. Default: so many that the elements are nearly square."),
        ]),
    },
    TypeDef {
        name: "SweptLayers",
        doc: "Layers of bricks and wedges from one face of a body to the one across from it.",
        shape: Shape::Object(&[
            opt("count", Ty::Uint, "How many, 1 to 500. Default: by the element size."),
            req("ratio", Ty::Num, "The thickest over the thinnest, 1 to 100."),
            req("short", Ty::Obj("ShortAt"), "Where the thin ones are, seen from the face."),
        ]),
    },
    TypeDef {
        name: "JoinedFaces",
        doc: "What the mesh makes of the details on some faces and edges. The part keeps them.",
        shape: Shape::Choice(&[
            unit("Together", "The faces are one for the mesh: slivers, short edges and thin ends among them go. A face alone goes with whatever is beside it."),
            value("Below", Ty::Num, "What is smaller than this, mm, is left out. Greater than 0."),
            unit("Kept", "Every detail stays, whatever the rest of the mesh does."),
        ]),
    },
    TypeDef {
        name: "SizeRegion",
        doc: "A region of the part's space.",
        shape: Shape::Choice(&[
            fields("Ball", &[
                f("center", VEC3, true, "mm", "Its centre."),
                f("radius", Ty::Num, true, "mm", "Greater than 0."),
            ], "A ball."),
            fields("Box", &[
                f("center", VEC3, true, "mm", "Its middle."),
                f("sides", VEC3, true, "mm", "Its whole sides, each greater than 0."),
                f("turned", VEC3, false, "rad", "Turned about its middle by so much about X, then Y, then Z, axes that stay. Default: not turned."),
            ], "A box along X, Y and Z, or turned."),
            fields("Cylinder", &[
                f("ends", Ty::Arr(&VEC3), true, "mm", "The two ends of its axis."),
                f("radius", Ty::Num, true, "mm", "Greater than 0."),
            ], "A cylinder between two points."),
            fields("Body", &[
                req("body", Ty::Uint, "The id it is shown under: that of its feature, in a product a number made from the components and the feature."),
                f("beyond", Ty::Num, false, "mm", "It holds so far beyond the body too, 0 or more. Default: 0."),
            ], "Another body: inside of it."),
        ]),
    },
    TypeDef {
        name: "ThinLayers",
        doc: "Layers of thin elements along faces, the thinnest at the face.",
        shape: Shape::Object(&[
            f("first", Ty::Num, true, "mm", "The height of the first layer."),
            req("growth", Ty::Num, "How many times as high the next one is, 1 to 5."),
            req("count", Ty::Uint, "How many, 1 to 30."),
        ]),
    },
    TypeDef {
        name: "Divisions",
        doc: "Elements along an edge.",
        shape: Shape::Object(&[
            req("count", Ty::Uint, "How many, 1 to 500."),
            req("ratio", Ty::Num, "The length of the longest over that of the shortest, 1 (all even) to 100."),
            req("short", Ty::Obj("ShortAt"), "Where the short ones are."),
        ]),
    },
    TypeDef {
        name: "ShortAt",
        doc: "Where the short elements of an edge are.",
        shape: Shape::Choice(&[
            unit("BothEnds", "At both ends."),
            unit("Middle", "In the middle."),
            unit("Start", "At the start of the edge."),
            unit("End", "At its end."),
        ]),
    },
    TypeDef {
        name: "Support",
        doc: "A face of the part something stands on. A reader that does not find the face MUST keep the support and report it.",
        shape: Shape::Object(&[
            opt("component", Ty::Arr(&Ty::Uint), "The ids of the components from the analysed product down to the part of the body, the outermost first. Absent when a part is analysed."),
            req("body", Ty::Uint, "The feature id of the body whose solid holds the face."),
            req("face", Ty::Any, "The face's persistent name: the `FaceName` of the part format (docs/format/kpart.md), with `seen` where the name rests on a number."),
            req("label", Ty::Str, "The name it was shown with when it was picked (`Pad.1\\EndCap.1`)."),
            opt("edge", Ty::Any, "The edge meant, when it is not the whole face: its persistent name as in the part format, the names of the faces that meet there. `face` is then one of them. A local size, a clamp, a displacement, a distributed force and a force with a moment stand on edges and corners."),
        ]),
    },
    TypeDef {
        name: "Study",
        doc: "A case: what is computed, on which mesh, with which material, restraints and loads, and what came out.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id: other studies and the results file name it."),
            req("name", Ty::Str, "Its name in the tree (`Static.1`)."),
            req("number", Ty::Uint, "The number of its sets in the tree (`Restraints.2`), given once."),
            req("kind", Ty::Obj("StudyKind"), "What it computes."),
            req("mesh", Ty::Uint, "The id of its mesh."),
            opt("place", Ty::Arr(&Ty::Num), "Where its card stands on the study map: two numbers, right and down. Absent: it is laid out by its links."),
            opt("material", Ty::Uint, "The id of its material. Absent: the material of the part."),
            opt("open", Ty::Arr(&Ty::Obj("StudyBase")), "What it was not given yet: it cannot be computed, and `mesh` or `material` then say nothing. Default: none, it has everything."),
            opt("restraints", Ty::Arr(&Ty::Obj("RestraintItem")), "What holds the part. Default: nothing."),
            opt("loads", Ty::Arr(&Ty::Obj("LoadItem")), "What loads it. Default: nothing."),
            opt("off", Ty::Obj("SwitchedOff"), "Restraints and loads that are kept but do not count. Absent: none."),
            opt("sensors", Ty::Arr(&Ty::Obj("Sensor")), "The values watched in the tree. Default: none."),
            opt("inputs", Ty::Arr(&Ty::Obj("Input")), "Results of other studies that go into this one. Default: none."),
            opt("back", Ty::Arr(&Ty::Obj("Back")), "Results of studies made with this one that come back into it: all of them are computed again and again until they agree. Default: none."),
            opt("curve", Ty::Arr(&Ty::Arr(&Ty::Num)), "Of a response case: the table of its shaking, points `[x, size]` by rising `x`. Two points at one `x` are a jump. Of a fatigue case with `Levels`: `[size, cycles]`, how many times the loads and how many of them in one repeat, both above 0, in any order; with `History`: `[moment, times the loads]` by rising moment. Default: none."),
            opt("recording", Ty::Obj("Recording"), "Of `judged_sound` whose `source` is `recording`: the sound file. Absent: none, and the study cannot be computed."),
            opt("courses", Ty::Map(&Ty::Arr(&Ty::Arr(&Ty::Num))), "Tables over time of a kind described by a form, by the names of its settings that stand at `table`: points `[hours, size]` by rising hours, two or more, the last after hour 0; two at one hour are a jump. Of `creep_life`: `loads`, how many times the loads, and `heat`, \u{b0}C. Of `weld_fatigue`: `comes`, moments in any unit of time and how many times the loads. Of `fast_warmth`: `power`, s and how many times the power of the run it learns from. Of `board`: `course`, °C. Default: none."),
            opt("entries", Ty::Arr(&Ty::Obj("EntrySettings")), "Of a described kind with a list, what is asked for each line, such as a joint of a mechanism. Default: everything as usual."),
            opt("scheme", Ty::Obj("HeldScheme"), "Of a `flame` whose setting `scheme` is on: the steps it burns by; of a `cylinder` whose setting `knock` is `scheme`: those its gas may ignite by. Without that setting it is kept and does not count. Absent: none."),
            opt("steps", Ty::Arr(&Ty::Obj("LoadStep")), "Of a nonlinear case with the way `Steps`: what happens one after the other, 200 at most. With another way they are kept and do not count. Default: none."),
            opt("diagram", Ty::Any, "Of `blocks`: what is drawn, a graph as an Artisan feature of a part holds it (docs/format/kpart.md): `graph` with `nodes` and `wires`, and `layout`. Its types of blocks are those that begin with `time.` (docs/design/block-diagrams.md); its wires may go round. 1000 blocks at most. Absent: nothing is drawn."),
            opt("swings", Ty::Arr(&Ty::Obj("LoadSwing")), "Of a harmonic case shaken by its loads: those that do not swing as the others do. Another kind keeps them and they do not count. Default: none, all together."),
            opt("refine", Ty::Obj("Refinement"), "Of a static, nonlinear, frequency, buckling or heat case, and of the fields `electric`, `magnetic`, `alternating`, `conductors`, `resonator`, `wave_ports` and `antenna`: meshes made finer where the solution is wrong. Absent: computed on the one mesh."),
            opt("slice", Ty::Obj("Slice"), "A slice of the bodies it is computed on instead of the whole of them, of a static case or a study of heat; then it has no `refine`. A reader MUST NOT compute the study without it. Absent: the whole bodies."),
            opt("solution", Ty::Obj("Solution"), "The numbers of its last solution. Absent: never computed."),
            opt("runs", Ty::Arr(&Ty::Obj("StudyRun")), "The numbers of its computations, the oldest first and the last one's at the end; 100 at most. Default: none."),
            opt("kept", Ty::Arr(&Ty::Obj("Kept")), "Pictures and values kept of its results. They say what is shown, not the values. Default: none."),
        ]),
    },
    TypeDef {
        name: "Recording",
        doc: "A recorded sound, as the recorder wrote it.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name of the file."),
            req("data", Ty::Str, "The bytes of the WAV file (PCM of 8 to 32 bits, or floating point), base64 (RFC 4648, padded); at most 48 MB before base64."),
        ]),
    },
    TypeDef {
        name: "SwitchedOff",
        doc: "What is switched off in a study: it is computed as if this were not there.",
        shape: Shape::Object(&[
            opt("restraints", Ty::Arr(&Ty::Obj("RestraintItem")), "Default: none."),
            opt("loads", Ty::Arr(&Ty::Obj("LoadItem")), "Default: none."),
            opt("inputs", Ty::Arr(&Ty::Obj("Input")), "What other studies gave to them, each with its `to`. Default: nothing."),
        ]),
    },
    sources::STUDY_BASE,
    sources::CARD,
    sources::ROW,
    sources::BASE,
    TypeDef {
        name: "StudyKind",
        doc: "The kind of a study.",
        shape: Shape::Choice(&[
            unit("Static", "Displacements and stresses under loads that stand still."),
            fields("Frequency", &[
                req("modes", Ty::Uint, "How many modes, 1 to 100."),
            ], "The lowest natural frequencies. Loads count when a static case goes into it."),
            fields("Buckling", &[
                req("factors", Ty::Uint, "How many load factors, 1 to 50."),
                opt("turned", Ty::Bool, "Also those of the loads turned round. Default: no."),
            ], "How many times the loads of the static case that goes into it can grow until the part gives way. It has no restraints and loads of its own."),
            unit("HeatSteady", "The temperatures when they no longer change. It has loads of heat and no restraints."),
            fields("HeatOverTime", &[
                f("end", Ty::Num, true, "s", "How long it runs, from 0; above 0."),
                f("start", Ty::Num, true, "\u{b0}C", "The even temperature the part starts at, when no temperatures go into the study."),
                f("accuracy", Ty::Num, true, "K", "The error a step may make; above 0."),
                req("kept", Ty::Uint, "So many moments are kept, evenly spread, 2 to 200."),
                f("settles", Ty::Num, false, "K", "It ends when no temperature would change by more than this any more, above 0. Default: it does not end so."),
                f("until", Ty::Num, false, "\u{b0}C", "It ends when the warmest place gets here, from below or above. Default: it does not end so."),
            ], "The temperatures while they change."),
            fields("Fatigue", &[
                req("comes", Ty::Obj("Repeats"), "How the loads come and go."),
                req("wanted", Ty::Num, "The repeats the part has to stand, 1 or more."),
                opt("by_strain", Ty::Bool, "`true`: by local strains, for few cycles. Default: by the S-N curve."),
                opt("made", Ty::Obj("AsMade"), "Surface, size and scatter of the parts. Default: like the polished bars of the curve."),
                opt("judged", Ty::Obj("Judging"), "The rules it counts by. Default: those the material and the loads ask for."),
                opt("notch", Ty::Obj("NotchRule"), "The stress that counts at a sharp notch; `Peak` when `by_strain`, and without a `size` in `made` when not `Peak`. Default: `Peak`."),
                opt("meet", Ty::Obj("EventsMeet"), "What the load events do to each other; only when `comes` is `Events`. Default: `Worst`."),
                opt("clean", Ty::Num, "Turns smaller than this share of the range of a history are left out, 0 to 0.5; only when `comes` is `History`. Default: 0."),
            ], "How often the loads of the static or combined case that goes into it can come. It has no mesh and no restraints of its own, and takes the loads of the forms `load_event` (only when `comes` is `Events`) and `judged_faces` (the faces its verdict goes by)."),
            fields("Rotor", &[
                f("most", Ty::Num, true, "1/min", "From rest up to this speed; above 0."),
                f("running", Ty::Num, false, "1/min", "The speed it is made for; 0: not said. Default: 0."),
                req("motions", Ty::Uint, "How many motions are followed, 1 to 20."),
                opt("also", Ty::Num, "Besides once a turn it is driven so many times a turn. Default: 0, nothing."),
                opt("twisting", Ty::Bool, "`true`: the shaft twists about its axis instead of bending across it. Default: no."),
                f("running_to", Ty::Num, false, "1/min", "It runs at every speed from `running` up to this one. Default: 0, at one speed."),
                opt("apart", Ty::Num, "How far the critical speeds should be from where it runs, as a part of the running speed. Default: 0, not said."),
                opt("harmless", Ty::Num, "A critical speed whose peak is no more than so many times as high as at rest may be anywhere. Default: 0, none may."),
                opt("map", Ty::Obj("StiffnessRange"), "The critical speeds are worked out for bearings of every stiffness in this range too. Default: they are not."),
            ], "The whirling of a turning shaft on its bearings, or its twisting. It takes the restraints `ShaftBearing` and `Wheel`; one that twists also the loads of the forms `coupled_machine` and `swinging_torque`, others no loads."),
            fields("Harmonic", &[
                req("shaking", Ty::Obj("Shaking"), "What shakes the part."),
                f("from", Ty::Num, true, "Hz", "The lowest frequency; 0 or above."),
                f("to", Ty::Num, true, "Hz", "The highest one; above `from`."),
                opt("full", Ty::Bool, "Worked out by the full equations, with every damper and the loss of every body as they are, instead of by natural motions; one support that moves alone cannot be taken so. Default: `false`."),
                opt("looked", Ty::Obj("Looked"), "The frequencies looked at. Default: `Even` 200."),
                opt("rate", Ty::Num, "It runs through the range so fast, octaves in a minute, 0 or above; `from` is then above 0. The values are those of a slow run; the cycles are kept for the life. Default: 0, it stays as long as is needed."),
            ], "Everything swings steadily, at one frequency after the other. `curve` of the study is the size over the frequency (Hz); without it the size is 1."),
            value("Random", Ty::Obj("Shaking"), "Shaking without order. `curve` is its spectral density over the frequency (Hz), straight between its points in a diagram with logarithmic axes: g\u{b2}/Hz, or of loads the square of times their size per Hz."),
            value("Shock", Ty::Obj("Shaking"), "A response spectrum; `by` is not `Loads`. `curve` is the acceleration (g) over the natural frequency (Hz), straight between its points in a diagram with logarithmic axes."),
            fields("MotionOverTime", &[
                req("shaking", Ty::Obj("Shaking"), "What shakes the part."),
                f("end", Ty::Num, true, "s", "How long it is followed, from 0; above 0."),
            ], "The part moves while the shaking comes and goes. `curve` is the size over the time (s); without it the size is 1 from the start."),
            value("Nonlinear", Ty::Obj("Loading"), "Displacements and stresses on the way of loads under which the part yields, bends far or is of rubber."),
            value("Drop", Ty::Obj("Fall"), "A fall onto a hard floor."),
            value("Impact", Ty::Obj("Hit"), "Bodies that fly against a wall or against each other."),
            value("FlowThrough", Ty::Obj("ThroughFlow"), "A gas or liquid in the hollow of the bodies. It takes the loads `Inlet` and `OpenEnd`, those of heat except `Radiation`, and `MovingWall`; no restraints."),
            value("FlowAround", Ty::Obj("StreamAround"), "A stream around the bodies. It takes the loads of heat except `Radiation`, and `MovingWall`; no restraints."),
            value("Form", Ty::Obj("StudyForm"), "A kind that is described by a form: its name and its settings."),
            unit("Combined", "The solutions of its inputs, each times its factor, added up. It has no restraints and loads of its own."),
        ]),
    },
    forms::STUDY,
    response::SHAKING,
    response::STIFF,
    response::SUPPORTS_GO,
    response::RUNNING,
    response::TWO_DAMPINGS,
    response::LOOKED,
    response::LOAD_SWING,
    scheme::HELD_SCHEME,
    nonlinear::LOADING,
    impact::FALL,
    impact::HIT,
    impact::THROWN,
    impact::PIECE,
    impact::BLOW,
    impact::FRICTION_OF_SLIDING,
    impact::TOWARD,
    flow::THROUGH,
    flow::AROUND,
    flow::STANDS_ON,
    flow::FLOWING,
    flow::MEDIUM,
    flow::SWIRLS,
    flow::EDDIES,
    flow_shine::SHINE,
    flow_shine::SUN,
    flow_shine::BY,
    flow_shine::HERE,
    flow::GAS,
    flow::GAS_LAW,
    flow::CRITICAL,
    flow::ONSET,
    flow::STIR,
    flow::MODEL,
    flow::LAYERS,
    flow_cells::SECTION,
    flow_cells::REFINE,
    flow_cells::BENDING,
    flow_cells::CLOSING,
    flow::SHEAR,
    flow::SHEAR_LAW,
    flow::BEGINS,
    flow::ENDS,
    flow::HEAT,
    flow::CELLS,
    flow::AMOUNT,
    flow_carried::ZONE,
    flow_carried::TIME,
    flow_carried::PACE,
    flow_carried::LISTENER,
    flow_carried::SLICE,
    flow_carried::GRAINS,
    flow_carried::SPREAD,
    flow_carried::AT_WALL,
    flow_sprays::ACTS,
    flow_sprays::WEAR,
    flow_sprays::DROPS,
    flow_sprays::LIQUID,
    flow_sprays::OWN_LIQUID,
    flow_ice::CLOUD,
    flow_fire::FIRE,
    flow_fire::FUEL,
    flow_fire::BY,
    flow_air::GASES,
    flow_air::GAS,
    flow_air::PEOPLE,
    flow_air::DRAUGHT,
    nonlinear::WAY,
    nonlinear::FALLING,
    nonlinear::BENT,
    nonlinear::DRAWN_LOADED,
    nonlinear::LOAD_STEP,
    nonlinear::STEP_CELL,
    nonlinear::STEP_CHANGE,
    response::SHAKEN_BY,
    response::TOGETHER,
    TypeDef {
        name: "Refinement",
        doc: "When the refinement of the mesh ends.",
        shape: Shape::Object(&[
            req("target", Ty::Num, "The estimated error to reach, percent of the energy norm. Of a field it does not count."),
            req("passes", Ty::Uint, "The most meshes, the first one included, 2 to 8."),
            opt("settles", Ty::Num, "How much the value the study is about may still change from one mesh to the next, percent, above 0 and below 100. Absent: only the error counts; of a field, whose numbers have to change by less twice running: 1."),
            opt("by_stress", Ty::Bool, "Of a static or nonlinear case: that value is the largest von Mises stress, not the largest displacement. Default: false."),
            opt("most_nodes", Ty::Uint, "No mesh with more nodes, all bodies together, is computed. Absent: no limit of its own."),
            opt("coarser", Ty::Num, "Where nothing happens elements may become so many times as large as the mesh asks for, above 1 and up to 8. Absent: never larger."),
        ]),
    },
    slice::SLICE,
    slice::WAY,
    varies::VARIES,
    varies::BY,
    varies::SPREADING,
    varies::BEYOND,
    TypeDef {
        name: "Input",
        doc: "A result of another study that goes into this one. The studies and their inputs form a graph without circles; what leads back stands in `back` of the study. A reader MUST refuse a file that has an input it cannot compute.",
        shape: Shape::Object(&[
            req("from", Ty::Uint, "The id of the study the result comes from."),
            req("what", Ty::Str, "Which result. `solution`: the displacements and stresses, of a static or combined case that is on the same mesh and not refined, into a combined case, or of any such case into a fatigue case; `second` and `constant`: the same into a fatigue case, as the other end of its cycle and as stresses that are always there; `third` and `fourth`: two more for the load events of a fatigue case, which for all four also takes the stresses of thin parts that are not of plies, and of frames; `loaded`: a static case with its loads, on the same mesh and not refined, whose state a buckling, frequency or response case is about, with its temperatures when it has some; `temperature`: the temperatures of a study of heat, on any mesh, as strain into a static case, as the start of a study of heat over time, as those of the walls of a flow, or as the mean of each body into an `alternating` field; `losses`: the heat an alternating field, an electromagnetic wave or a leaking insulator makes in the bodies, into a study of heat; `residual_stress`: the stresses left in a printed part cut off its plate, on any mesh into a static case and on the same mesh into a fatigue case; `left`: the unbalance an impact leaves in a body that let pieces go, into an unbalance case; `swinging`: a harmonic case whose part sends out sound; `sounding`: a study of sound whose result is judged; `warmth`: the temperatures of the metal of a burst or fatigue case, of a study of heat on the same mesh; `course_of_heat`: the temperatures over time of a creep life case; `film`: the film coefficients and the temperatures of the fluid at the walls of a flow computed with heat, into a study of heat; `solved`: a study of any kind that is computed from the shape, into an `adjoint`, which works out how a result of it changes with the shape; `mean_push` and `hardest_push`: what the grains of a bulk flow case or the liquid of a splashing case did to the walls, on any mesh, as forces into a static case, one of the two; `flow_push`: the pressure over that around and the friction of a flow on the walls (of a free surface case at the moment they bore most), on any mesh, as forces into a static case; `begun`: the speeds and pressures of a flow, whatever its cells, into another flow, whose rounds begin from them instead of from what its `begins` says; `bearing`: the stiffness and damping of a calculated bearing over the speed, into a `ShaftBearing` of a rotor or unbalance case, whose own stiffness then does not count and whose damping is added; `bearing_heat`: the heat such a bearing makes at its running speed, times `factor`, into a `HeatFlow` of a study of heat, whose own value then does not count; `cut_from`: the displacements of a static case that sees this detail roughly, on any mesh, for the faces `AsInStudy` of a static case; `condensed`: a condensed part, into a `mechanism`, whose body then bends, or into a rotor or unbalance case, whose bearings then stand on it; `condensed_second` and `condensed_third`: two more into a `mechanism`; `course`: a line over time of a study of a network, named by `course`, into a load or a table of this study, whose own value then does not count: a study through time follows it, another one has its value at `moment`. No other value is defined."),
            opt("factor", Ty::Num, "How many times it counts; of a `course` into a table of loads: the value of the line at which they act once (the stresses of turning go with the square of the speed). Default: 1."),
            opt("moment", Ty::Obj("Moment"), "Of a result over time, which moment goes in. Default: `Last`."),
            f("free_at", Ty::Num, false, "\u{b0}C", "Of temperatures: the temperature at which the part is free of stress. Absent: 20."),
            opt("by_place", Ty::Bool, "Of `temperature` into a static case or a `bladed_wheel`: the stiffness and the strength of the materials are those of the temperature at each place, not of one for a whole body; the strain always follows the place. No other study has it. Default: false."),
            opt("both_ways", Ty::Bool, "Of `film` into a steady heat case: the flow is computed again with the temperatures of the walls until both agree. Default: false."),
            opt("to", Ty::Uint, "Of `bearing` and `bearing_heat`: the id of the restraint or load of this study whose values it gives. MUST be there for these two; of `course`: the load that follows it, absent when it goes into a table. No others have it."),
            opt("course", Ty::Obj("CourseFrom"), "Of `course`: which line it is. MUST be there for it and for no others."),
        ]),
    },
    TypeDef {
        name: "Back",
        doc: "A result that comes back into a study it was made with. The study it comes from takes, directly or not, a result of this one by `inputs`. A reader MUST refuse a file where it does not, where `inputs` give the same result too, or where an input of that study has `both_ways`.",
        shape: Shape::Object(&[
            req("from", Ty::Uint, "The id of the study the result comes from."),
            req("what", Ty::Str, "Which result: `temperature`, of a `HeatSteady` case, into a study that is not over time. No other value is defined."),
            opt("limit", Ty::Num, "They agree when a round changes the result by less than this part of its size, above 0 and below 1; temperatures are measured from that of the materials. Default: 0.001."),
            opt("most", Ty::Uint, "The most rounds, 2 to 500. Default: 30."),
            opt("way", Ty::Obj("BackWay"), "How the values of the next round follow. Default: `Found`."),
            opt("part", Ty::Num, "Of `Part`: how much of the change is taken in each round; of `OneNumber` and `Rounds`: in the first one. Above 0, 1 at most. Default: 0.5."),
            opt("goes_on", Ty::Bool, "The first round has the values of the last run. Default: false, it has none."),
        ]),
    },
    TypeDef {
        name: "BackWay",
        doc: "How the values a round starts with follow from those before.",
        shape: Shape::Choice(&[
            unit("Found", "As they came while that is fast, else as in `Rounds`."),
            unit("AsItIs", "As they came."),
            unit("Part", "A part of the change."),
            unit("OneNumber", "A part of the change that is found from the last two rounds (Aitken)."),
            unit("Rounds", "From all rounds before, by least squares."),
        ]),
    },
    TypeDef {
        name: "CourseFrom",
        doc: "A line of a chart over time. Lines of `temperature` and `metal` are K, of `pressure` MPa against vacuum, of `speed` turns per minute, of `flow` kg/s, all over s. A load takes one line of each of these quantities at most.",
        shape: Shape::Object(&[
            req("chart", Ty::Str, "The name of the chart: one of these five."),
            req("line", Ty::Str, "The name of the line, that of a component or point."),
            opt("into", Ty::Str, "The setting of this study whose table over time it gives. Absent: it goes to the load `to` of the input."),
        ]),
    },
    TypeDef {
        name: "Moment",
        doc: "A moment of a result over time.",
        shape: Shape::Choice(&[
            unit("Last", "The only one, or the last."),
            value("At", Ty::Num, "The one at this time, s."),
        ]),
    },
    TypeDef {
        name: "RestraintItem",
        doc: "A restraint on faces.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Clamp.1`)."),
            req("supports", Ty::Arr(&Ty::Obj("Support")), "The faces."),
            opt("groups", Ty::Arr(&Ty::Uint), "The ids of face groups whose faces it stands on too. Default: none."),
            req("what", Ty::Obj("Restraint"), "What it does."),
            opt("over_time", Ty::Arr(&Ty::Arr(&Ty::Num)), "Of `Directions` in an impact: factors on its displacements at times, each `[s, factor]`, by rising time; straight between them, the last one from then on. Default: it holds at rest."),
        ]),
    },
    TypeDef {
        name: "Restraint",
        doc: "What a restraint does to its faces.",
        shape: Shape::Choice(&[
            unit("Clamp", "No point moves."),
            unit("SurfaceSlider", "Points slide along the face, not off it."),
            fields("Directions", &[
                req("axes", Ty::Obj("SupportAxes"), "What the directions are."),
                f("values", Ty::Any, true, "mm", "Three values: the displacement of every point along each direction, 0 to hold it, `null` to leave it free."),
            ], "Points are held or moved along chosen directions."),
            fields("Elastic", &[
                f("across", Ty::Num, true, "N/mm³", "The pressure that moves the faces by 1 mm square to them, 0 or more."),
                f("along", Ty::Num, true, "N/mm³", "The same along them."),
            ], "The faces rest on springs, which also pull."),
            fields("Resting", &[
                f("across", Ty::Num, false, "N/mm³", "As in `Elastic`. `null` or absent: what they lie on does not give way."),
                f("along", Ty::Num, true, "N/mm³", "The same along them, where they are pressed."),
            ], "The faces lie on something that presses but does not pull. Only in static and nonlinear studies."),
            fields("ShaftBearing", &[
                f("stiffness", Ty::Num, true, "N/mm", "The force that moves the shaft by 1 mm square to its axis."),
                f("damping", Ty::Num, true, "N·s/mm", "The force at 1 mm/s square to the axis, 0 or more."),
                opt("faster", Ty::Obj("BearingAt"), "Other values at a higher speed. Absent: they stay the same."),
                opt("uneven", Ty::Obj("UnevenBearing"), "Other values down than across; `stiffness` and `damping` are then those across. Not together with `faster`."),
            ], "A round seat turns in a bearing. Only in a rotor or unbalance study."),
            unit("Wheel", "The bodies of its faces turn along as rigid wheels. Only in a rotor or unbalance case."),
            unit("AsInStudy", "The faces are a cut through a larger body: each point moves as in the static study that goes in as `cut_from`. Only in a static study of a single part."),
            fields("Point", &[
                f("at", VEC3, false, "mm", "The point. Absent: the middle of the faces."),
                opt("axes", Ty::Obj("PointAxes"), "The directions of the motions. Default: `Part`."),
                req("motions", Ty::Arr(&Ty::Obj("Motion")), "Six: along the three directions, then about them. What is `Driven` moves the faces by so much."),
                opt("stiff", Ty::Bool, "The faces move with the point as one stiff piece. Default: false, they stay free to deform and their mean motion is held."),
                f("within", Ty::Num, false, "mm", "Only what lies this near to the line through the point along the third direction is held. Absent: all of the faces."),
            ], "The faces are held at one point, on them or away from them. Only in static, nonlinear, frequency and response studies."),
        ]),
    },
    TypeDef {
        name: "BearingAt",
        doc: "What a bearing does at a speed; up to it the values change evenly from those at rest, beyond it they stay.",
        shape: Shape::Object(&[
            f("speed", Ty::Num, true, "1/min", "The speed, above 0."),
            f("stiffness", Ty::Num, true, "N/mm", "As at rest."),
            f("damping", Ty::Num, true, "N·s/mm", "As at rest."),
        ]),
    },
    rotor::UNEVEN,
    rotor::DOWN,
    rotor::RANGE,
    TypeDef {
        name: "SupportAxes",
        doc: "Three directions square to each other.",
        shape: Shape::Choice(&[
            unit("Part", "X, Y and Z of the part."),
            unit("Face", "Those of the first face: radial, tangential and axial of a cylinder or a cone; of a plane two directions in it (the X and Y of its frame) and the one square to it."),
        ]),
    },
    TypeDef {
        name: "PointAxes",
        doc: "The three directions of what acts at a point.",
        shape: Shape::Choice(&[
            unit("Part", "X, Y and Z of the part."),
            unit("Face", "Those of the first face: of a cylinder or a cone X and Y of its frame and its axis, of a plane X and Y of its frame and the direction square to it."),
            value("Turned", VEC3, "Those of the part turned about its X, then its Y, then its Z, rad."),
        ]),
    },
    TypeDef {
        name: "LoadItem",
        doc: "A load on faces or on the whole body.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Pressure.1`)."),
            req("supports", Ty::Arr(&Ty::Obj("Support")), "The faces, for a force also edges or corners; none for a load on the body."),
            opt("groups", Ty::Arr(&Ty::Uint), "The ids of face groups whose faces it stands on too. Default: none."),
            req("what", Ty::Obj("Load"), "What it does."),
            opt("over_time", Ty::Arr(&Ty::Arr(&Ty::Num)), "Of a load of heat in a study over time: its main value at times, each `[s, value]`, by rising time; straight between them, two at one time are a jump. The main value is the only one, or `around`. Of another load in a blow: factors on it. Default: the value does not change."),
            opt("rows", Ty::Arr(&Ty::Arr(&Ty::Num)), "Of a `Form`: the table typed for it, all rows of the length its form says. Default: none."),
            opt("varies", Ty::Obj("Varies"), "Of a `Pressure`, `HeatFlux`, `Convection` or `FixedTemperature`: how it differs from place to place. The number of a pressure (values in MPa) and of a heat flux (W/m\u{b2}), and the film coefficient of a convection (W/(m\u{b2}\u{b7}K)), is then how many times these values act. To a fixed temperature the values are added, K. Numbers over time are those numbers. A reader MUST NOT compute the study without it. A pressure only in static cases of whole bodies, nonlinear and response studies; the others only in studies of heat of whole bodies. Absent: the same everywhere."),
        ]),
    },
    heat::SEES,
    heat::MOVING,
    TypeDef {
        name: "Load",
        doc: "What a load does.",
        shape: Shape::Choice(&[
            value("Pressure", Ty::Num, "MPa, square to the faces; positive pushes into the part."),
            value("DistributedForce", VEC3, "The total force over all the faces together: x, y, z in N along the part's axes."),
            value("NormalForce", Ty::Num, "The total force in N, as an even pressure over all the faces together; positive pushes into the part."),
            fields("Remote", &[
                f("force", VEC3, true, "N", "The force."),
                f("moment", VEC3, true, "N·m", "The moment about the point."),
                f("at", VEC3, false, "mm", "The point. Absent: the middle of the faces."),
                opt("axes", Ty::Obj("PointAxes"), "The directions of both. Default: `Part`."),
                opt("follows", Ty::Bool, "With large displacements both turn along with the faces. Default: false, they keep their direction in space."),
            ], "A force and a moment at a point, carried to the faces, which stay free to deform."),
            value("Bearing", VEC3, "The total force in N of a pin on one side of a cylinder, square to its axis (the part along the axis does not count)."),
            fields("Liquid", &[
                f("density", Ty::Num, true, "kg/m³", "The density of the liquid."),
                f("level", Ty::Num, true, "mm", "How far its surface is from the origin along `up`."),
                req("up", VEC3, "The direction out of the liquid; of any length but zero."),
            ], "The pressure of a liquid at rest on the faces below its surface."),
            value("Acceleration", VEC3, "The pull on the whole body, x, y, z in m/s². Its weight is 9.80665 the way it falls."),
            fields("Rotation", &[
                f("speed", Ty::Num, true, "1/min", "How fast it turns."),
                f("spin_up", Ty::Num, true, "rad/s²", "How fast it gains speed."),
                f("point", VEC3, true, "mm", "A point of the line it turns about, when it stands on no face."),
                req("direction", VEC3, "The direction of that line; of any length but zero."),
            ], "The whole body turns about a line: the axis of its face, else the line given."),
            value("Temperature", Ty::Num, "How many K the whole body is warmer than when it was free of stress."),
            value("FixedTemperature", Ty::Num, "Heat: the temperature of the faces, \u{b0}C."),
            value("HeatFlow", Ty::Num, "Heat: W through all the faces together; positive goes into the part."),
            value("HeatFlux", Ty::Num, "Heat: W/m² through the faces; positive goes into the part."),
            fields("Convection", &[
                f("film", Ty::Num, true, "W/(m²·K)", "The film coefficient, 0 or more."),
                f("around", Ty::Num, true, "\u{b0}C", "The temperature of the gas or liquid."),
                opt("film_over_time", Ty::Bool, "`over_time` of the load is that of the film and not of `around`. Default: false."),
            ], "Heat: a gas or liquid passes the faces."),
            fields("Radiation", &[
                req("emissivity", Ty::Num, "0 to 1."),
                f("around", Ty::Num, true, "\u{b0}C", "The temperature of the surroundings."),
                opt("sees", Ty::Obj("Sees"), "What the faces see. Default: `Surroundings`."),
            ], "Heat: the faces radiate."),
            fields("StillAir", &[
                f("around", Ty::Num, true, "\u{b0}C", "The temperature of the air away from the faces."),
                req("up", VEC3, "The direction away from the ground; of any length but zero."),
            ], "Heat: air rises or sinks along the faces by itself; the film follows from their size and place."),
            value("HeatSource", Ty::Num, "Heat: W made inside the bodies its faces are on, together; without faces in all of them."),
            value("FrictionHeat", Ty::Num, "Heat: W made where the faces rub on those of another body, together, 0 or more."),
            unit("HeatSymmetry", "Heat: the flat faces lie in planes of symmetry, at which radiation between faces is mirrored."),
            value("MovingHeat", Ty::Obj("Moving"), "Heat over time: a spot that runs over the faces, along their edges listed with them or straight."),
            value("Voltage", Ty::Num, "Heat of a current: the voltage of the faces, V."),
            fields("Current", &[
                f("amps", Ty::Num, true, "A", "Into the part through all the faces together."),
                req("one_voltage", Ty::Bool, "The faces have one voltage; else the current is even over their area."),
            ], "Heat of a current."),
            fields("Inlet", &[
                req("amount", Ty::Obj("Amount"), "How much enters through all the faces together."),
                f("temperature", Ty::Num, true, "\u{b0}C", "Of what enters."),
                opt("share", Ty::Num, "The part of it that is the substance the flow carries or the stream of fuel, 0 to 1. Default: 0."),
                opt("stir", Ty::Num, "How far its speed wavers, as a part of it, above 0 to 0.5; the eddies are 0.07 of the bore. Absent: 0.05 with eddies of ten times the own viscosity."),
                f("swirl", Ty::Num, false, "\u{b0}", "It turns about the middle of each opening, by the right hand about the way in: so steeply it goes, -75 to 75. Default: 0."),
            ], "Flow: fluid enters through all holes of its flat faces, and through the ends of the passages its other faces are walls of."),
            fields("OpenEnd", &[
                f("pressure", Ty::Num, true, "Pa", "Of the still surroundings, over that around."),
                f("temperature", Ty::Num, true, "\u{b0}C", "Of what comes in."),
                opt("share", Ty::Num, "The part of it that is the substance the flow carries or the stream of fuel, 0 to 1. Default: 0."),
                opt("loss", Ty::Num, "A grille there takes so many times the dynamic pressure of what passes, 0 or more. Default: 0."),
                opt("even", Ty::Bool, "`pressure` is the mean of the static pressure over each opening, which differs from place to place as the flow brings it; `loss` then does not count. Default: `false`."),
            ], "Flow: such ends open into still surroundings."),
            fields("MovingWall", &[
                f("slides", VEC3, true, "m/s", "How the walls move along themselves."),
                f("turns", Ty::Num, true, "1/min", "How fast they turn about the axis of their first round face."),
                f("roughness", Ty::Num, true, "mm", "The height of their sand grains; 0: smooth."),
                opt("slips", Ty::Bool, "They are no walls for the flow, but the plane it is mirrored at: it slides along without friction. The other members then do not count. Default: false."),
            ], "Flow: walls that move or are rough."),
            value("Form", Ty::Obj("LoadForm"), "A load only the kinds described by forms have."),
            value("Zone", Ty::Obj("FlowZone"), "Flow: the bodies of these faces are no walls but mark a part of the room."),
        ]),
    },
    forms::LOAD,
    TypeDef {
        name: "Sensor",
        doc: "A value watched in the tree. The value itself is not stored here.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Energy.1`)."),
            req("what", Ty::Obj("SensorKind"), "What it watches; it must fit the kind of the study."),
        ]),
    },
    TypeDef {
        name: "SensorKind",
        doc: "What a sensor watches.",
        shape: Shape::Choice(&[
            unit("MaxDisplacement", "The largest displacement of a static, nonlinear or response case."),
            unit("MaxVonMises", "The largest von Mises stress of a static, nonlinear or response case."),
            unit("Energy", "The strain energy of a static case."),
            unit("Mass", "The mass of the body."),
            unit("Frequencies", "The frequencies of a frequency case."),
            unit("Safety", "The yield strength of the material over the largest von Mises stress."),
            unit("VonMisesAway", "The largest von Mises stress away from false peaks (`StressPeaks`)."),
            unit("SafetyAway", "The yield strength of the material over that stress."),
            unit("Error", "The estimated error of a static case."),
            unit("Highest", "The highest temperature."),
            unit("Lowest", "The lowest temperature."),
            unit("HeatIn", "The heat that goes in: W, over time J."),
            unit("FatigueSafety", "The smallest factor on the loads of a fatigue case at which the wanted life is just reached."),
            unit("FatigueLife", "The shortest life of a fatigue case."),
            unit("PlasticStrain", "The largest plastic strain of a nonlinear case, a drop or an impact."),
            unit("LoadReached", "How many times its loads could act in a nonlinear case."),
            unit("FloorForce", "The largest force of the floor or wall in a drop or an impact."),
            unit("PressureLoss", "The most total pressure a flow loses between its ends."),
            unit("FlowRate", "All that enters a flow."),
            unit("Fastest", "The largest speed of a flow."),
            unit("FlowForce", "The force of a flow on its walls."),
            unit("DragNumber", "The drag number of bodies in a stream."),
            unit("MaxAcceleration", "The largest acceleration of a response case, g."),
            unit("CriticalSpeed", "The first speed at which unbalance shakes a rotor."),
            unit("LoadFactor", "How many times the loads can grow until the part buckles."),
            value("Form", Ty::Str, "A number of a kind described by a form: the name of the form, a point and the name of the number (`bladed_wheel.lowest`)."),
        ]),
    },
    TypeDef {
        name: "Solution",
        doc: "The numbers of a solution. They hold only while `stamp` equals the stamp of the document and the part now; a reader that cannot work the stamp out MUST NOT show them as current.",
        shape: Shape::Object(&[
            req("stamp", Ty::Str, "What it was computed from, as a hash (section 3)."),
            req("nodes", Ty::Uint, "The number of nodes of the mesh."),
            req("elements", Ty::Uint, "The number of its elements."),
            req("values", Ty::Obj("Values"), "What came out, by the kind of the study."),
            opt("bodies", Ty::Arr(&Ty::Obj("SolvedBody")), "Which nodes belong to which body. Default: none, there is one."),
            opt("joints", Ty::Arr(&Ty::Obj("JointValue")), "What each connection carries. Default: nothing known."),
            opt("notes", Ty::Arr(&Ty::Str), "What the computation has to say, in words. Default: nothing."),
            opt("peaks", Ty::Obj("StressPeaks"), "The highest stresses and what is known of them. Absent: they were not looked at."),
            opt("made_of", Ty::Arr(&Ty::Obj("MadeOf")), "What `stamp` is of, one by one, to say what changed. It never makes a solution hold: only `stamp` does. Default: not known."),
            opt("rounds", Ty::Arr(&Ty::Obj("RoundValue")), "What each mesh of a refinement gave, the last one that of the solution; a static case has them in its values. Default: none."),
        ]),
    },
    TypeDef {
        name: "RoundValue",
        doc: "What one mesh of a refinement gave a study that is no static case.",
        shape: Shape::Object(&[
            req("nodes", Ty::Uint, "The number of nodes, all bodies together."),
            req("elements", Ty::Uint, "The number of elements."),
            opt("error", Ty::Num, "The estimated error, percent of the energy norm. Absent: it could not be told."),
            opt("value", Ty::Num, "What the study is about: the lowest frequency (Hz), the lowest load factor, the highest temperature (\u{b0}C), the largest displacement (mm) or, with `by_stress`, stress (MPa); of a field its energy (J), of a `resonator` its lowest frequency (Hz). Absent: there is none."),
            opt("change", Ty::Num, "The largest change since the mesh before of what is watched, percent. Absent for the first mesh."),
        ]),
    },
    peaks::PEAKS,
    peaks::PLACE,
    peaks::FALSE_BY,
    peaks::TRIAL,
    peaks::TRIED,
    peaks::AWAY,
    made_of::MADE_OF,
    made_of::MADE_KIND,
    structure::SOLVED_BODY,
    structure::JOINT,
    structure::CONDITION,
    fasteners::DETAIL,
    fasteners::WELD_PIECE,
    fasteners::DEMAND,
    fasteners::DEMAND_OF,
    TypeDef {
        name: "Values",
        doc: "What a study gave.",
        shape: Shape::Choice(&[
            fields("Static", &[
                f("max_displacement", Ty::Num, true, "mm", "The largest displacement."),
                f("max_displacement_at", VEC3, true, "mm", "Where, on the part as designed."),
                f("max_von_mises", Ty::Num, true, "MPa", "The largest von Mises stress."),
                f("max_von_mises_at", VEC3, true, "mm", "Where."),
                f("energy", Ty::Num, false, "J", "The strain energy. Absent of a combined case."),
                f("reaction", VEC3, true, "N", "The resultant of the restraints."),
                opt("reactions", Ty::Arr(&Ty::Obj("Reaction")), "What each restraint carries."),
                f("applied", VEC3, false, "N", "The resultant of the loads."),
                opt("error", Ty::Num, "The estimated error, percent of the energy norm."),
                opt("passes", Ty::Arr(&Ty::Obj("Pass")), "What each mesh of a refinement gave; the last one is that of the solution."),
                opt("safety", Ty::Num, "How many times larger the stresses could be before the material yields somewhere, with its strength at the temperature of each place. Absent: one strength holds for each body, or none is known."),
            ], "Of a static or combined case."),
            fields("Frequency", &[
                f("mass", Ty::Num, true, "kg", "The mass of the mesh."),
                req("modes", Ty::Arr(&Ty::Obj("Mode")), "By rising frequency."),
            ], "Of a frequency case."),
            fields("Buckling", &[
                req("factors", Ty::Arr(&Ty::Obj("Factor")), "Those above zero by rising size, then those below zero, of the loads turned round."),
                f("max_von_mises", Ty::Num, true, "MPa", "The largest von Mises stress of the loads as they are."),
                req("complete", Ty::Bool, "Were all that were asked for found?"),
            ], "Of a buckling case."),
            fields("Fatigue", &[
                opt("life", Ty::Num, "Repeats until it cracks at the worst place. Absent: endless."),
                req("damage", Ty::Num, "The share of the life used after the wanted repeats; failure at 1."),
                req("safety", Ty::Num, "The factor on the loads at which the wanted life is just reached; no more than 100."),
                f("at", VEC3, true, "mm", "Where the safety is smallest, on the part as designed."),
                opt("shortest", Ty::Num, "The life with stresses larger by the estimated error of the static case."),
                opt("longest", Ty::Num, "The life with smaller ones."),
                opt("uncertain", Ty::Bool, "The error of the stresses decides whether the part holds. Default: no."),
                opt("over_load", Ty::Arr(&Ty::Arr(&Ty::Num)), "The life there with so many times the loads: `[times, life]` by rising times, without endless ones. Default: none."),
                opt("cycles", Ty::Arr(&Ty::Obj("CycleCount")), "Of a load spectrum or a history: the cycles counted there, the largest range first. Default: none."),
                f("turns", Ty::Num, false, "rad", "The most the direction of the largest pull turns where the part is loaded hard. Absent: with these loads it cannot."),
                f("temperature", Ty::Num, false, "\u{b0}C", "The temperature there, when those of a study of heat go in."),
            ], "Of a fatigue case."),
            fields("Rotor", &[
                req("criticals", Ty::Arr(&Ty::Obj("CriticalValue")), "The speeds at which a motion comes once a turn, rising."),
                f("lines", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Num))), true, "1/min, Hz", "The motions over the speed: each a list of points `[speed, frequency]`."),
                f("stable_up_to", Ty::Num, false, "1/min", "From this speed on a motion grows by itself. Absent: none does."),
                req("remainder", Ty::Num, "What is left of the equations over their parts."),
                opt("twist", Ty::Obj("TwistValues"), "Of a line that twists: `criticals` and `lines` are then of its twisting. Absent: it bends."),
                f("map", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Num))), false, "N/mm, 1/min", "The critical speeds for bearings of other stiffnesses, the same all round and without damping: a line of points `[stiffness, speed]` for each motion."),
            ], "Of a rotor case."),
            fields("Nonlinear", nonlinear::VALUES, "Of a nonlinear case."),
            fields("Impact", impact::VALUES, "Of a drop or an impact."),
            fields("Flow", flow::VALUES, "Of a flow."),
            fields("Form", forms::VALUES, "Of a kind that is described by a form."),
            fields("Response", response::VALUES, "Of a response case. Largest values; they need not come at one moment."),
            fields("Heat", &[
                f("highest", Ty::Num, true, "\u{b0}C", "The highest temperature; over time that of all moments."),
                f("highest_at", VEC3, true, "mm", "Where, on the part as designed."),
                f("lowest", Ty::Num, true, "\u{b0}C", "The lowest temperature."),
                f("lowest_at", VEC3, true, "mm", "Where."),
                f("max_flux", Ty::Num, false, "W/m²", "The largest heat flux. Absent over time."),
                f("max_flux_at", VEC3, false, "mm", "Where."),
                opt("flows", Ty::Arr(&Ty::Obj("HeatFlowValue")), "The heat each load brings in."),
                opt("electric", Ty::Obj("ElectricValues"), "The current that makes heat. Absent: there is none."),
                req("quality", Ty::Obj("HeatQuality"), "What speaks for and against the solution."),
                opt("moments", Ty::Arr(&Ty::Obj("MomentValue")), "The moments kept, by rising time; at least one of a study over time."),
            ], "Of a heat case or a study of heat over time."),
        ]),
    },
    fatigue::REPEATS,
    fatigue::AS_MADE,
    fatigue::FINISH,
    fatigue::REACHED,
    fatigue::NOTCH_RULE,
    fatigue::EVENTS_MEET,
    fatigue::JUDGING,
    fatigue::COUNTED_STRESS,
    fatigue::MEAN_RULE,
    fatigue::STRAIN_MEAN_RULE,
    fatigue::BELOW_CURVE,
    fatigue::RESERVE,
    fatigue::CYCLE_COUNT,
    response::PEAK,
    response::DAMPED,
    response::ROOM,
    nonlinear::STATE,
    nonlinear::JOINT_STATE,
    nonlinear::WORN,
    nonlinear::ENTERED,
    nonlinear::FREE_SHAPE,
    nonlinear::ROOM_COURSE,
    impact::MOMENT,
    impact::POINT,
    impact::SHIELDING,
    impact::SHIELD,
    impact::SHIELD_HOLE,
    impact::BEARING_PUSH,
    impact::SHIELD_VERDICT,
    impact::LEFT,
    flow::END,
    flow::STREAM,
    flow::QUALITY,
    flow::GRADE,
    forms::ENTRY,
    forms::SAID,
    forms::WEIGHT,
    flow_carried::SWING,
    flow_carried::COURSE,
    flow_carried::AVERAGE,
    flow_carried::STEPS,
    flow_carried::PLACE,
    flow_carried::SPECTRUM,
    flow_carried::HEARD,
    flow_carried::GRAIN_VALUES,
    flow_carried::GRAIN_GROUP,
    flow_sprays::DONE,
    flow_sprays::WORN,
    flow_sprays::FILM,
    flow_ice::VALUES,
    flow_fire::VALUES,
    flow_air::VALUES,
    flow_air::AGE,
    flow_air::FELT,
    forms::GRID,
    forms::GRID_KIND,
    impact::TRUST,
    impact::QUALITY,
    TypeDef {
        name: "CriticalValue",
        doc: "A speed at which unbalance meets a motion of the rotor.",
        shape: Shape::Object(&[
            f("speed", Ty::Num, true, "1/min", "The speed."),
            req("sense", Ty::Num, "1: a circle with the turning, -1: against it."),
            req("damping", Ty::Num, "The damping as a part of the critical one."),
            opt("order", Ty::Num, "How many times a turn that comes which meets the motion. Default: 1."),
        ]),
    },
    rotor::TWIST,
    rotor::TORQUE,
    TypeDef {
        name: "HeatFlowValue",
        doc: "The heat a load brings in.",
        shape: Shape::Object(&[
            req("item", Ty::Uint, "The id of the load."),
            req("heat", Ty::Num, "W, over time J up to the end; negative: it takes heat out."),
        ]),
    },
    heat::ELECTRIC,
    heat::TERMINAL,
    TypeDef {
        name: "MomentValue",
        doc: "The coldest and the warmest place at one time.",
        shape: Shape::Object(&[
            f("time", Ty::Num, true, "s", "The time."),
            f("lowest", Ty::Num, true, "\u{b0}C", "The lowest temperature then."),
            f("highest", Ty::Num, true, "\u{b0}C", "The highest."),
        ]),
    },
    TypeDef {
        name: "HeatQuality",
        doc: "How far a solution of heat can be trusted. Heat in W, over time in J.",
        shape: Shape::Object(&[
            req("into", Ty::Num, "All that goes in."),
            req("out", Ty::Num, "All that goes out."),
            opt("stored", Ty::Num, "What the part took up. Default: 0."),
            req("balance_error", Ty::Num, "What is missing between them, as a part of the largest."),
            f("remainder", Ty::Num, true, "K", "The change the last round of the equations still made."),
            req("flux_error", Ty::Num, "The estimated error of the heat flux, as a part of it."),
            opt("view_error", Ty::Num, "Of faces that see each other: the part of their views the numbers missed."),
            f("step_error", Ty::Num, false, "K", "Over time: the largest error of a step."),
            opt("steps", Ty::Uint, "Over time: how many steps."),
            opt("critical", Ty::Arr(&VEC3), "The middles of the elements that follow the flux worst, mm."),
        ]),
    },
    TypeDef {
        name: "Factor",
        doc: "A way the part gives way under growing loads.",
        shape: Shape::Object(&[
            req("factor", Ty::Num, "The loads times this make it buckle."),
            req("remainder", Ty::Num, "What is left of the equations over their parts."),
        ]),
    },
    TypeDef {
        name: "Reaction",
        doc: "What a restraint carries: the force and the moment on the part.",
        shape: Shape::Object(&[
            req("item", Ty::Uint, "The id of the restraint."),
            f("at", VEC3, true, "mm", "The middle of its faces, about which the moment is."),
            f("force", VEC3, true, "N", "The force."),
            f("moment", VEC3, true, "N·m", "The moment."),
        ]),
    },
    TypeDef {
        name: "Pass",
        doc: "What one mesh of a refinement gave.",
        shape: Shape::Object(&[
            req("elements", Ty::Uint, "The number of its elements."),
            opt("error", Ty::Num, "The estimated error, percent."),
            f("max_displacement", Ty::Num, true, "mm", "The largest displacement."),
            f("max_von_mises", Ty::Num, true, "MPa", "The largest von Mises stress."),
        ]),
    },
    TypeDef {
        name: "Mode",
        doc: "A way the part vibrates.",
        shape: Shape::Object(&[
            f("frequency", Ty::Num, true, "Hz", "Its natural frequency."),
            req("participation", VEC3, "The part of the mass that moves along X, Y and Z, 0 to 1."),
            opt("turning", VEC3, "The part of the moment of inertia about X, Y and Z through the centre of mass that turns, 0 to 1. Absent: not known."),
        ]),
    },
    TypeDef {
        name: "Kept",
        doc: "A result kept in the tree. A reader reads its values from the solution, and only while that is up to date.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name in the tree (`Picture.1`)."),
            req("what", Ty::Obj("KeptResult"), "What it shows."),
        ]),
    },
    TypeDef {
        name: "KeptResult",
        doc: "What a kept result shows.",
        shape: Shape::Choice(&[
            value("Picture", Ty::Obj("Picture"), "The part in colours."),
            value("Points", Ty::Obj("PointValues"), "Values at points."),
            value("Path", Ty::Obj("PathValues"), "Values along a path."),
            value("Limits", Ty::Obj("WallLimits"), "Stresses through walls held against limits."),
        ]),
    },
    TypeDef {
        name: "Shown",
        doc: "The value a picture or a table shows.",
        shape: Shape::Choice(&[
            unit("VonMises", "Von Mises stress."),
            unit("Tresca", "The largest principal stress less the smallest."),
            unit("PrincipalMax", "The largest principal stress."),
            unit("PrincipalMid", "The middle one."),
            unit("PrincipalMin", "The smallest one."),
            value("Stress", Ty::Uint, "A component of the stress along the axes: 0 to 5 for xx, yy, zz, yz, xz, xy."),
            unit("Safety", "The yield strength of the material over the von Mises stress."),
            unit("Displacement", "The length of the displacement."),
            value("Along", Ty::Uint, "The displacement along an axis, 0 to 2."),
            unit("Temperature", "The temperature."),
            unit("HeatFlux", "The size of the heat flux."),
            unit("Voltage", "The voltage where a current makes heat."),
            unit("Current", "The size of the current density."),
            unit("Life", "Repeats of the loading until it cracks."),
            unit("Damage", "The share of the life used after the wanted repeats."),
            unit("FatigueSafety", "The factor on the loads at which the wanted life is just reached."),
            unit("PlasticStrain", "The equivalent plastic strain gathered so far."),
            unit("Speed", "The speed in the room of a flow, on a plane that cuts it."),
            unit("Mach", "The speed over that of sound, on a plane that cuts the room of a flow."),
            unit("Share", "The part that is a carried substance, on a plane that cuts the room of a flow."),
            unit("Unburnt", "The part that is fuel not burnt yet, on a plane that cuts the room of a flow."),
            value("Gas", Ty::Uint, "The part of the mass that is the first (0), second (1) or third (2) gas mixed into the air, on a plane that cuts the room of a flow."),
            unit("Age", "How long ago the fluid came in, on a plane that cuts the room of a flow."),
            unit("Felt", "The mean vote of people, -3 cold to 3 hot, on a plane that cuts the room of a flow."),
            unit("FlowPressure", "The pressure of a flow."),
            unit("WallShear", "The pull of a flow along its walls."),
            unit("Film", "The heat exchange at the walls of a flow."),
            unit("CreepStrain", "The equivalent creep strain gathered so far."),
            unit("ContactPressure", "The pressure between faces that can part, on one of the two."),
            unit("WornDepth", "What rubbing took off both faces of a pair together, on one of the two."),
            value("Form", Ty::Str, "A field only a kind described by a form gives, by its name."),
            unit("Own", "What the formula of the picture gives; only in a picture."),
            unit("Mesh", "The mesh, without values."),
            unit("Part", "The part as designed, without values."),
        ]),
    },
    TypeDef {
        name: "Picture",
        doc: "A picture of a result.",
        shape: Shape::Object(&[
            req("shown", Ty::Obj("Shown"), "What the colours stand for."),
            opt("own", Ty::Obj("OwnValue"), "The formula of `Own`; it may stay while something else is shown."),
            opt("step", Ty::Uint, "The mode, counted from 0. Default: 0."),
            opt("axes", Ty::Obj("Support"), "The face whose axes components are along: its own directions when it is flat; radial, tangential and axial when it is round. Absent: `system`, else the axes of the part."),
            opt("system", Ty::Obj("SystemAxes"), "Other axes components are along, when `axes` names no face. Absent: the axes of the part."),
            opt("amplify", Ty::Num, "How many times the displacement is drawn, 0 or more. Absent: left to the reader."),
            opt("still", Ty::Bool, "The displacement is shown without the movement of all bodies as one. Default: false."),
            opt("colours", Ty::Obj("Colours"), "How values become colours. Default: all as usual."),
            opt("each_element", Ty::Bool, "The values of each element, not averaged where elements meet. Default: false."),
            opt("faces", Ty::Arr(&Ty::Obj("Support")), "Only these faces are coloured. Default: all."),
            opt("bodies", Ty::Arr(&Ty::Uint), "The ids of the analysed bodies that are shown. Default: all."),
            opt("extremes", Ty::Bool, "The largest and the smallest value are marked. Default: false."),
            opt("peaks", Ty::Uint, "So many of the largest peaks are marked, 0 to 20. Default: 0."),
            opt("cut", Ty::Obj("CutAt"), "A plane that cuts the part open."),
            opt("beyond", Ty::Obj("Beyond"), "Only what lies above or below a value is shown."),
            opt("arrows", Ty::Obj("Arrows"), "Arrows on the picture. Absent: none."),
            opt("flow_lines", Ty::Uint, "Of a flow: so many lines the fluid follows, 0 to 200. Default: 0."),
            opt("dye", Ty::Bool, "Of a flow over time: the lines are what dye let in all the time would show. Default: false."),
            opt("grains", Ty::Bool, "Of a flow: the ways of its grains. Default: false."),
            opt("outline", Ty::Bool, "The part as designed is drawn as lines. Default: false."),
            opt("target", Ty::Num, "The safety factor to reach, above 0."),
            opt("against", Ty::Obj("Against"), "Another study beside this one."),
        ]),
    },
    TypeDef {
        name: "Colours",
        doc: "How the values of a picture become colours.",
        shape: Shape::Object(&[
            opt("range", Ty::Arr(&Ty::Num), "Two values, rising: those of the first and the last colour, in the unit of what is shown. Absent: its smallest and largest value."),
            opt("bands", Ty::Uint, "So many bands of one colour each, 2 to 24. Absent: smooth."),
            opt("log", Ty::Bool, "Even steps of colour are even factors. Default: false."),
        ]),
    },
    TypeDef {
        name: "CutAt",
        doc: "A plane square to an axis of the part or to another direction.",
        shape: Shape::Object(&[
            req("axis", Ty::Uint, "0 to 2 for X, Y, Z."),
            f("at", Ty::Num, true, "mm", "Where on it."),
            opt("far", Ty::Bool, "What lies on the far side stays, not the near one. Default: false."),
            opt("normal", Ty::Arr(&Ty::Num), "The direction the plane is square to instead of the axis: three numbers, not all 0, of any length; `at` counts along it from the origin. Absent: the axis."),
        ]),
    },
    TypeDef {
        name: "OwnValue",
        doc: "A value of one's own: a formula over the fields of the result.",
        shape: Shape::Object(&[
            req("text", Ty::Str, "The formula, such as `mises(S) / Yield`, up to 10000 characters."),
            opt("name", Ty::Str, "What the scale is called. Absent: the formula itself."),
            opt("unit", Ty::Str, "The unit it is told in, such as `MPa` or `1/s`. Absent: a number without one."),
        ]),
    },
    TypeDef {
        name: "Beyond",
        doc: "A limit of what is shown.",
        shape: Shape::Object(&[
            req("value", Ty::Num, "The limit, in the unit of what is shown."),
            req("above", Ty::Bool, "What lies above it is shown, else what lies below."),
        ]),
    },
    TypeDef {
        name: "Arrows",
        doc: "What arrows on a picture show.",
        shape: Shape::Choice(&[
            unit("Displacement", "The displacement."),
            unit("Principal", "The principal stresses in their directions."),
            unit("Velocity", "The way the fluid goes, on the plane that cuts the picture open."),
            unit("Shown", "The value shown, along its direction."),
        ]),
    },
    TypeDef {
        name: "Against",
        doc: "Another study a picture is held against.",
        shape: Shape::Object(&[
            req("study", Ty::Uint, "Its id."),
            opt("step", Ty::Uint, "Its mode, counted from 0. Default: 0."),
            req("how", Ty::Obj("AgainstHow"), "How the two are shown."),
        ]),
    },
    TypeDef {
        name: "AgainstHow",
        doc: "How two studies are shown.",
        shape: Shape::Choice(&[
            unit("Beside", "Next to each other in the same colours."),
            unit("Difference", "The values of this study less those of the other one; both on one mesh."),
        ]),
    },
    TypeDef {
        name: "PointValues",
        doc: "Values at points of the part.",
        shape: Shape::Object(&[
            req("shown", Ty::Obj("Shown"), "Which value."),
            opt("step", Ty::Uint, "The mode, counted from 0. Default: 0."),
            f("at", Ty::Arr(&VEC3), true, "mm", "The points, on the part as designed. A value is read at the nearest point of the mesh."),
            opt("system", Ty::Obj("SystemAxes"), "Other axes components are along. Absent: the axes of the part."),
        ]),
    },
    TypeDef {
        name: "PathValues",
        doc: "Values along a path.",
        shape: Shape::Object(&[
            req("shown", Ty::Obj("Shown"), "Which value."),
            opt("step", Ty::Uint, "The mode, counted from 0. Default: 0."),
            req("course", Ty::Obj("Course"), "Where it runs."),
            req("count", Ty::Uint, "How many points are read, 3 to 1000; with `cuts` how many cuts, 1 to 200."),
            opt("split", Ty::Bool, "The stress is split into membrane and bending. Default: false."),
            opt("system", Ty::Obj("SystemAxes"), "Other axes components are along. Absent: the axes of the part."),
            opt("cuts", Ty::Obj("Cuts"), "Not a value is read but the force and the moment through cuts square to the path. Absent: `shown` is read."),
        ]),
    },
    TypeDef {
        name: "Cuts",
        doc: "Which part of the cuts along a path counts, and how force and moment are told.",
        shape: Shape::Object(&[
            opt("bodies", Ty::Arr(&Ty::Uint), "Only these bodies of the analysis count, by their ids. Default: all."),
            opt("piece", Ty::Bool, "Only the piece of each cut that is nearest to the path counts. Default: false."),
            opt("part_axes", Ty::Bool, "Along the axes of the part, not along the path and square to it. Default: false."),
            opt("about", VEC3, "The point the moment is about, mm. Absent: the middle of each cut."),
        ]),
    },
    TypeDef {
        name: "Course",
        doc: "Where a path runs.",
        shape: Shape::Choice(&[
            value("Points", Ty::Arr(&VEC3), "Straight from point to point, mm; at least two."),
            value("Edge", Ty::Obj("Support"), "Along an edge of the part: a support with `edge`."),
            value("Sketch", Ty::Uint, "Along the lines of a sketch of the part, by its feature id."),
        ]),
    },
    TypeDef {
        name: "SystemAxes",
        doc: "Directions of the components of a result.",
        shape: Shape::Object(&[
            opt("system", Ty::Uint, "The feature id of an axis system of the analysed document. Absent: the axes of the document."),
            opt("about", Ty::Uint, "0, 1 or 2: radial, tangential and axial about X, Y or Z of it. Absent: along X, Y and Z of it."),
        ]),
    },
    runs::RUN,
    parameter_study::STUDY,
    parameter_study::VARIED,
    parameter_study::VALUES,
    parameter_study::PARAMETER,
    parameter_study::DESIGNS,
    parameter_study::PLAN,
    parameter_study::PLAN_KIND,
    parameter_study::GOAL,
    parameter_study::RESULT,
    parameter_study::STUDY_NUMBER,
    parameter_study::SIDE,
    parameter_study::WISH,
    parameter_study::FORMULA,
    parameter_study::READS,
    parameter_study::RESULT_FORMULA,
    parameter_study::SCATTER,
    parameter_study::SCATTER_KIND,
    wall_limits::LIMITS,
    wall_limits::LINE,
    wall_limits::LOAD,
    parameter_study::RELATION,
    parameter_study::MEASUREMENT,
    parameter_study::MEASURED_ROW,
    parameter_study::TABLE,
    parameter_study::SIZE,
    parameter_study::ROW,
    parameter_study::OUTCOME,
    parameter_study::NUMBERS,
    parameter_study::ALL_NUMBERS,
    hand_check::CHECK,
    TypeDef {
        name: "ReportSetup",
        doc: "What the report holds. The texts are the user's own.",
        shape: Shape::Object(&[
            opt("title", Ty::Str, "Its title. Default: the name of the analysis."),
            opt("author", Ty::Str, "Who made it. Default: not said."),
            opt("notes", Ty::Str, "Notes of the user. Default: none."),
            req("target", Ty::Num, "The safety factor the conclusion is drawn against, above 0."),
            opt("sections", Ty::Arr(&Ty::Any), "The sections in their order, each a pair of its name and whether it goes in: `[\"Mesh\", false]`. The names are `Summary`, `Materials`, `Mesh`, `Connections`, `Restraints`, `Loads`, `Results`, `Forces`, `Pictures`, `Values` and `Trust`. A section not named goes in at its usual place. Default: all."),
            opt("by_itself", Ty::Bool, "The program writes the report beside the analysis after each run. Default: false."),
        ]),
    },
    templates::TEMPLATE,
    templates::CHAIN,
    templates::ASKED,
];

/// The JSON Schema of the file.
pub fn schema() -> Value {
    crate::format::schema_for(
        TYPES,
        FORMAT_NAME,
        FORMAT_VERSION,
        &format!("OpenKangal analysis file (.kanalysis), format version {FORMAT_VERSION}"),
    )
}

/// The schema as committed.
pub fn schema_text() -> String {
    crate::format::pretty(&schema())
}

/// The field reference of the specification.
pub fn reference_markdown() -> String {
    crate::format::reference_markdown_for(TYPES)
}

#[cfg(test)]
#[path = "analysis_format_tests.rs"]
pub mod tests;

#[cfg(test)]
#[path = "analysis_format_kinds_tests.rs"]
mod kinds_tests;

#[cfg(test)]
#[path = "analysis_format_peaks_tests.rs"]
mod peaks_tests;

#[cfg(test)]
#[path = "analysis_format_flow_tests.rs"]
mod flow_tests;
