// SPDX-License-Identifier: AGPL-3.0-or-later
//! The analysis document (docs/design/analysis-document.md): the studies
//! of one part. Materials, meshes and studies are separate items with
//! permanent ids: a study refers to its mesh and its material, holds its
//! own restraints, loads, sensors and solution, and can name other studies
//! whose results go into it (`graph.rs`).
//!
//! `file.rs` holds the `.kanalysis` file (docs/format/kanalysis.md),
//! `check.rs` what must hold in a file, `items.rs` the rows of the tree as a selection holds them.
//!
//! An analysis is held by a [`crate::doc::Document`] like a drawing: its
//! state (`DocState::analysis`) is part of the undo history and of the
//! "modified" test. It has no features; it points to its part by permanent
//! id, and to the part's faces by their persistent names, so an edited
//! part keeps its restraints and loads. The numbers of the last solution
//! are stored with a stamp of what they were computed from; whether they
//! still hold is worked out, never stored (`analysis_state.rs`).

mod analysis_numbers;
mod back;
mod bearing_feeds;
mod bodies;
mod bodies_grain;
mod buckling_values;
mod check;
mod conditions;
mod connection_numbers;
mod connections;
mod course_feeds;
mod course_rows;
mod design_plan;
mod design_results;
mod design_scatter;
mod diagram;
mod directions;
mod fastener_values;
mod fatigue_values;
mod file;
mod flaws;
mod flow_air_values;
mod flow_course;
mod flow_values;
mod flow_zone;
mod forms;
mod formula;
mod gives;
mod gives_impact;
mod graph;
mod groups;
/// The rules that find faces.
#[doc(hidden)]
pub use kangal_simulation::selection;
mod hand_check;
mod heat_loads;
mod heat_values;
mod held_scheme;
mod idle_loads;
mod impact_values;
mod items;
mod join;
mod joints;
mod kept;
mod kinds;
mod leaves;
mod load_steps;
mod load_swings;
mod made_of;
mod material;
mod material_inputs;
mod mesh_controls;
mod nonlinear_values;
mod off;
mod open;
mod own_limits;
mod parameter_study;
mod peaks;
mod picks;
mod recording;
mod report_setup;
mod response_values;
mod room_course;
mod rotor_values;
mod runs;
mod sensors;
mod settings;
mod shield_values;
mod simpler;
mod slice;
mod sources;
mod study_template;
#[cfg(test)]
mod tests;
mod usable;
mod varies;
mod wall_limits;
mod wearing;

pub use analysis_numbers::{AnalysisNumber, SIZE};
pub use back::{Back, BackWay};
pub use bearing_feeds::{given_to_load, given_to_restraint, BEARING, BEARING_HEAT};
pub use bodies::{shown_id, AnalysedBody};
pub use bodies_grain::{Grain, GrainFrom};
pub use buckling_values::{BucklingValues, FactorValue};
pub use conditions::{
    Amount, BearingAt, DownAxis, FacesNeeded, Load, PointAxes, PointHold, Restraint, SupportAxes,
    Uneven,
};
pub use connections::{
    Behaviour, BodyPlace, BoltValues, Connection, FoundBolt, HeatPass, Measured, Origin,
    PressedFaces, Side, SpringValues, Start,
};
pub use course_feeds::{
    around, course_at, course_points, courses_of_load, courses_of_table, runs_along, CourseFrom,
    CourseLine, CourseQuantity, COURSE,
};
pub use design_plan::{DesignPlan, NoDesigns, PlanKind};
pub use design_results::{
    Broken, DesignResult, Goal, LimitSide, NumberOffered, StudyNumber, StudyNumbers, Wish,
};
pub use design_scatter::{InputScatter, MeasuredRow, Measurement, Relation, ScatterKind};
pub use directions::SystemAxes;
pub use fastener_values::{
    BreakValues, GlueValues, Motion, MotionValues, StrutValues, Tightened, WeldForm, WeldValues,
};
pub use fatigue_values::{CycleCount, FatigueValues, LONGEST, SAFEST};
pub use file::{read, to_json_at};
pub use flaws::{Flaws, MOST_ROWS};
pub use flow_air_values::{AirAge, AirFelt, AirValues};
pub use flow_course::{
    FlowAverage, FlowCourse, FlowHeard, FlowPlace, FlowSpectrum, FlowSteps, FlowSwing,
};
pub use flow_values::{
    DropFilm, FireValues, FlowEnd, FlowGrade, FlowQualityValues, FlowValues, GrainGroup,
    GrainValues, GrainWorn, GrainsDone, IceValues, StreamForce,
};
pub use flow_zone::FlowZone;
pub use forms::{
    bends_far, burst, creep_life, good, load_forms, quantity_of_setting, weld_fatigue, ChartForm,
    CourseForm, Driven, EntrySettings, FieldForm, FieldId, FieldValues, Filled, Form, FormCell,
    FormValues, GivenFile, Line, ListForm, LoadForm, Moves, RowsForm, Said, Setting, Settings,
    StudyForm, Symbol, TableForm, Takes, Watched, Weight, ADJOINT, ALTERNATING, ANTENNA,
    ANTENNA_ON_BODY, BARS_INSIDE, BAR_ASKS, BATTERY_CELLS, BATTERY_PACK, BATTERY_SAFETY,
    BEARING_SUPPORT, BELT, BLADED_DISC, BLANK_ESTIMATE, BLANK_NECKING, BLANK_THICKNESS,
    BLANK_THINNING, BLOCKS, BLOWING, BLOWN_SHEET, BLOWN_SURFACE, BOARD, BOARD_ALLOYS, BOARD_BODY,
    BOARD_BOW, BOARD_COPPER, BOARD_EVENT, BOARD_NEEDLE, BOARD_PART, BOARD_PRESSED, BOARD_SAG,
    BOARD_SHAKEN, BOARD_SKIN, BOARD_VIAS, BOILING_WALL, BULK_FLOW, BULK_HARDEST, BULK_PUSH, BURST,
    CABLES, CAGE_MOTOR, CAM, CARRIED_MASS, CAVITATION, CELL, CELL_AGEING, CELL_KINDS, CELL_LAYERS,
    CHANNEL_STREAM, CHOSEN_WALL, CLOSED_ROOM, COATED, CONDENSED, CONDENSED_PART, CONDENSED_SECOND,
    CONDENSED_THIRD, CONDUCTORS, CONDUCTOR_END, CONDUCTOR_START, CONTACT, COOLED_WALL,
    COOLING_ITEM, COUPLED_MACHINE, COURSES, CRACK_BLOCKS, CRACK_CASE, CRACK_GROWTH, CRACK_PLACE,
    CREEP_LIFE, CURED_CORNER, CURING, CYLINDER, DIES, DIE_OUTLETS, ELECTRIC, END_HINGE, EVEN,
    EVENT_CASES, FACE_COAT, FAST_FIELD, FAST_RUNS, FAST_WARMTH, FILLED_PART, FILM_BY_TEMPERATURE,
    FLAME, FLOATING, FLOAT_BODY, FLOAT_DEPTH, FLOAT_OPENING, FLOAT_WEIGHT, FLOW_NOISE,
    FLOW_STRUCTURE, FORCE_PAIR, FORMING, FRAME, FREE_INLET, FREE_LEVEL, FREE_OPENING, FREE_PART,
    FREE_SURFACE, GAP, GASES_IN, GAS_CELL, GATE, GATE_FACES, GATE_SEARCH, GRAIN_FILL, GRAIN_FORCE,
    GRAIN_GROUP, GRAIN_INFLOW, GRAIN_SPEED, GRAIN_WALL, GRAIN_WARMTH, GROUND, HEAT_OF_CELLS,
    HEAT_PATH, HIGHEST_PRESSURE, ICE_HEATER, IMPROVE, JUDGED_FACES, JUDGED_SOUND, KEPT_PLACE,
    LARGEST_K, LIFE_FACTORS, LIGHTING, LIGHT_ANGLE, LIGHT_BENT, LIGHT_ERROR, LIGHT_EYE,
    LIGHT_FINISH, LIGHT_GLASS, LIGHT_GRATING, LIGHT_GUIDE, LIGHT_IN, LIGHT_LAYERS, LIGHT_ON_FACES,
    LIGHT_PATH, LIGHT_PLANE, LIGHT_SEEN, LIGHT_SKY, LIGHT_SOURCE, LIGHT_STOP, LIQUID_BODY,
    LIQUID_FILL, LIQUID_INFLOW, LIQUID_PRESSURE, LIQUID_SPEED, LOAD_EVENT, LOAD_SCATTER, MACHINE,
    MAGNETIC, MEASURED_FLOW, MECHANISM, MECHANISM_ID, MELTING, MIXTURE, MIXTURE_LAYERS, MOISTURE,
    MOULDING, MOULD_GATE, MOVED_PART, MOVING, MOVING_FIELD, NECKING_USED, NETWORK, NETWORK_ID,
    NONLINEAR_MOTION, OUTLET, OWN_CURRENT, PART_BY_RESISTANCES, PASSAGE, PIEZO, PLAIN_BEARING,
    PLIES_IN_BODY, PLY_RESERVE, PRESSURE_ALONG, PRINTING, PRINT_BEND, PRINT_YIELDED, RANDOM_HOURS,
    RANDOM_LIFE, RANDOM_MIDDLE, RANDOM_PACE, RANDOM_REGULAR, RANDOM_STRESS, RANDOM_USED,
    REGULATED_HEAT, RESONATOR, ROLLING_BEARING, ROOM_ABSORBER, ROOM_ENDLESS, ROOM_MICROPHONE,
    ROOM_MODES, ROOM_OPENING, ROOM_POINT_SOURCE, ROOM_SOUND, ROOM_SOURCE, RUBBING_FACES,
    RULED_LINES, RULES_MOVED, RULES_PULL, RULES_PUSH, RULES_STRESS, RUNNING_GAP, SCATTERED,
    SCATTER_ABOVE, SCATTER_MEAN, SCATTER_MOVED, SCATTER_MOVED_SPREAD, SCATTER_SPREAD, SEA_WAVES,
    SEEBECK_VALUES, SENT_SOUND, SETTLING, SHAPE, SHEET_PRESSED, SHEET_THICKNESS, SHEET_THINNING,
    SHINING_WALL, SKIN_CURRENT, SKIN_CURRENT_NOW, SMALL_ANTENNA, SOUNDING_FACES, SOUND_LEVEL,
    SOUND_MOMENT, SOUND_ON_BODY, SOUND_SHAPE, SOUND_SIZE, SOUND_THROUGH, SOUND_VELOCITY, SPEEDS,
    SPLASHING, SPLASH_HARDEST, SPLASH_PUSH, SPRAY_NOZZLE, SPRING, SQUEAL, STUDIES, SURFACE_SPEED,
    SWEPT_CYCLES, SWINGING_TORQUE, SWUNG_STRESS, TABLE_FORCE, TAUGHT, TEETH, TESTED, THIN,
    THIN_BLOW, THIN_LAYERS, TOLD_HEATS, TOOL_MOVED, TURNING_MIRROR, TURNING_SURFACE, UNBALANCE,
    UNEVEN_SHAFT, VAPOUR_SHARE, VEHICLE, WALL_LAYERS, WALL_THICKNESS, WARM_WALL, WAVE_BODY,
    WAVE_ELECTRIC, WAVE_ELECTRIC_NOW, WAVE_GAP, WAVE_INTO_METAL, WAVE_MAGNETIC, WAVE_MAGNETIC_NOW,
    WAVE_MATERIAL, WAVE_PATTERN, WAVE_PORT, WAVE_PORTS, WAVE_PULSE, WAVE_WALL, WEAR_DEPTH, WEIGH,
    WEIGHED, WELD_FATIGUE, WELD_ROOT, WELD_TOE, WHEEL, WHEEL_RESPONSE, WHEEL_STRENGTH,
    WHO_WARMS_WHOM, WINDING, WORST, WORST_MOVED, WORST_PULL, WORST_PUSH, WORST_STRESS,
};
pub use formula::{Formula, Reads, ResultFormula};
pub use gives::{Given, Gives};
pub use graph::{
    Feed, FeedChoice, Moment, BEGUN, CUT_FROM, FILM, FLOW_PUSH, HARDEST_PUSH, LEFT, LOADED, LOSSES,
    MEAN_PUSH, RESIDUAL, SOLUTION, SOLVED, SOUNDING, SWINGING, TEMPERATURE,
};
pub use groups::{FaceGroup, FillRule};
pub use hand_check::HandCheck;
pub use heat_loads::{Moving, Sees};
pub use heat_values::{
    ElectricValues, HeatFlowValue, HeatQualityValues, HeatValues, MomentValue, TerminalValue,
};
pub use held_scheme::HeldScheme;
pub use impact_values::{
    BearingPush, BlowMoment, BlowPoint, BlowQuality, BlowTrust, ImpactValues, BROKE_DOWN,
};
pub use items::{has_item, item, item_of, material_item, owner_of, solution_item, solution_of};
pub use joints::{
    Demand, DemandOf, JointCondition, JointDetail, JointValue, SolvedBody, WeldPieceValue,
};
pub use kept::{
    Against, AgainstHow, Arrows, Beyond, Colours, Course, CutAt, Cuts, Kept, KeptResult, OwnValue,
    PathValues, Picture, PointValues, Shown,
};
pub use kinds::{
    AsMade, Basis, BelowCurve, Bent, Beside, Blow, BurnsBy, CarriedGas, CountedStress, Critical,
    DrawnLoaded, DropLiquid, EventsMeet, Fall, Falling, Family, Finish, FlowBegins, FlowBending,
    FlowCells, FlowClosing, FlowDraught, FlowEddies, FlowEnds, FlowFire, FlowFollowed, FlowFuel,
    FlowGas, FlowGases, FlowGrains, FlowHeat, FlowIce, FlowLayers, FlowListener, FlowModel,
    FlowOnset, FlowOverTime, FlowPace, FlowPeople, FlowRefine, FlowSection, FlowShear, FlowShine,
    FlowSlice, FlowStir, FlowSun, FlowTuning, Flowing, Following, FrictionOfSliding, GasLaw,
    GrainActs, GrainAtWall, GrainDrops, GrainSpread, GrainWear, Held, Hit, Judging, Kind, Loading,
    MeanRule, Medium, NotchRule, OverTime, OwnFluid, OwnLiquid, Piece, Reach, Reached, Repeating,
    Repeats, Reserve, ShakenBy, Shaking, ShearLaw, Shields, Shows, Speeds, StandsOn,
    StiffnessRange, StrainMeanRule, StreamAround, StudyKind, SunBy, SunHere, Sweep, Swirls,
    ThroughFlow, Thrown, Together, Toward, Way, CONSTANT, DROP_FILM, FOURTH, FREE_SHAPE,
    GRAIN_WORN, ICE_FROZEN, ICE_SHARE, ICE_THICK, ICE_WALL, ICE_WATER, LIFE_TURN, SECOND, THIRD,
};
pub use kinds::{Looked, Running, Stiff, SupportsGo, TwoDampings};
pub use leaves::{leaves, measured, with_leaf, Leaf, LeafValue};
pub use load_steps::{asks_for_motion, LoadStep, StepCell, StepChange, MOST_KEPT, MOST_STEPS};
pub use load_swings::LoadSwing;
pub use made_of::{MadeKind, MadeOf};
pub use material_inputs::{is_material, MATERIAL};
pub use mesh_controls::{
    turned_axes, Divisions, HoleRings, Join, Layers, LocalSize, Region, ShortAt, SweptLayers,
};
pub use nonlinear_values::{
    EnteredValue, FreeShape, JointState, NonlinearValues, StateValue, WornValue,
};
pub use off::Off;
pub use open::{Base, Shared};
pub use own_limits::OwnLimit;
pub use parameter_study::{
    CaseNumbers, DesignOutcome, DesignRow, DesignSize, DesignTable, Designs, ParameterStudy,
    Varied, VariedValues,
};
pub use peaks::{AwayValue, FalseBy, HighPlace, PeakTrial, StressPeaks, Tried, VON_MISES_AWAY};
pub use recording::{Recording, RECORDING_ROW};
pub use report_setup::{ReportSection, ReportSetup};
pub use response_values::{DampedMotion, Peak, ResponseValues, Room};
pub use room_course::RoomCourse;
pub use rotor_values::{CriticalValue, Judged, RotorValues, TorqueSwing, TwistValues};
pub use runs::StudyRun;
pub use sensors::{Sensor, SensorKind};
pub use settings::{Filling, Fineness, MeshDetail, Refinement};
pub use shield_values::{LeftUnbalance, ShieldHole, ShieldValues, ShieldVerdict, Shielding};
pub use simpler::{Simpler, StandIn};
pub use slice::{Slice, SliceWay};
pub use sources::{SourceCard, SourceRow};
pub use study_template::{Asked, AskedValue, Brought, StudyTemplate};
pub use varies::{OffPoints, Ready, Spreading, Varies, VariesBy, MOST_POINTS};
pub use wall_limits::{WallLimits, WallLine, WallLoad};
pub use wearing::Wearing;

use crate::doc::FeatureId;
use crate::material::Material;
use crate::naming::{FaceName, Meet};
use crate::product::{ComponentId, Link};
use kangal_artisan::GraphDoc;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// 0 °C in kelvin.
pub const ZERO_CELSIUS: f64 = 273.15;

/// The file format's name (the `format` member).
pub const FORMAT_NAME: &str = crate::name::ending::ANALYSIS;
/// The file extension, without the dot.
pub use kangal_sketch::link::ANALYSIS_EXTENSION as EXTENSION;
/// The media type of an analysis file.
pub const MEDIA_TYPE: &str = crate::name::media_type!("analysis");
/// The uniform type identifier (Apple).
pub const UTI: &str = crate::name::type_identifier!("analysis");
/// The name of the file type in dialogs.
pub const FILE_TYPE_NAME: &str = concat!(crate::name::shown!(), " analysis");
/// Version of the `.kanalysis` format written by this build.
pub const FORMAT_VERSION: u32 = 1;

/// The id of a material, mesh, study, restraint, load, local size, sensor,
/// analysed body, connection, face group, parameter study or hand calculation:
/// one counter for all of them, never reused.
pub type ItemId = u64;

/// A face of the part a restraint, load or local size stands on, or for a
/// local size one of its edges. Two are equal when they also say the same of
/// what they stand on (`picks.rs`); [`Support::is_same`] asks for the place
/// alone.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Support {
    /// The components from the analysed product down to the part of the
    /// body; empty when a part is analysed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component: Vec<ComponentId>,
    /// The body whose solid holds the face.
    pub body: FeatureId,
    /// The face's persistent name in the part.
    pub face: FaceName,
    /// The name it was shown with when it was picked (`Pad.1\EndCap.1`):
    /// what is said of it when the part no longer has it.
    pub label: String,
    /// The edge meant, when it is not the whole face; where three faces or
    /// more meet it is a corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<Meet>,
}

impl Support {
    /// Does it stand for a corner of the body?
    pub fn is_corner(&self) -> bool {
        self.edge.as_ref().is_some_and(|e| e.faces.len() > 2)
    }

    /// Is it the same face or edge?
    pub fn is_same(&self, other: &Support) -> bool {
        self.component == other.component
            && self.body == other.body
            && self.face == other.face
            && self.edge == other.edge
    }
}

/// The order of the elements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElementOrder {
    /// Ten-node tetrahedra.
    #[default]
    Parabolic,
    /// Four-node tetrahedra: too stiff in bending, for quick looks.
    Linear,
}

impl ElementOrder {
    pub const ALL: [ElementOrder; 2] = [ElementOrder::Parabolic, ElementOrder::Linear];
    pub const KEYS: &'static [&'static str] = &["ana_order_parabolic", "ana_order_linear"];
}

/// A material of the analysis' own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnMaterial {
    pub id: ItemId,
    pub material: Material,
}

/// A mesh of a body, for the studies that refer to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshPart {
    pub id: ItemId,
    /// `Tetrahedron Mesh.1`.
    pub name: String,
    /// The body meshed; absent: the first solid of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<FeatureId>,
    /// The element size, mm; absent: proposed from the size of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// The largest sag, mm; absent: in proportion to the size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sag: Option<f64>,
    #[serde(default)]
    pub order: ElementOrder,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_sizes: Vec<Item<LocalSize>>,
    #[serde(default, skip_serializing_if = "MeshDetail::is_usual")]
    pub detail: MeshDetail,
    /// What each restraint, load and connection stands on, when faces are joined for
    /// the mesh: none of it is moved. Worked out as the mesh is made, never stored.
    #[serde(skip)]
    pub conditions: Vec<Vec<Support>>,
}

/// A restraint, load or local size: its id, its name (`Clamp.1`), its
/// faces and what it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item<T> {
    pub id: ItemId,
    pub name: String,
    pub supports: Vec<Support>,
    /// Named groups whose faces it stands on too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ItemId>,
    pub what: T,
    /// Of a load of heat in a study over time: its main value
    /// ([`Load::with_value`], in the unit it is kept in) at times, s; straight between
    /// them, the last one from then on. Two at one time are a jump. Of a load or a
    /// displacement in a blow: factors on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over_time: Vec<[f64; 2]>,
    /// Of a described load: the table typed for it (`forms::RowsForm`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<f64>>,
    /// Of a pressure: how it differs from place to place. Its number is then how
    /// many times these values, MPa, act.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub varies: Option<Varies>,
}

/// The numbers of a solution, kept with the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solution {
    /// What it was computed from (`analysis_state::stamp`): it holds only
    /// while the stamp of the document now is the same.
    pub stamp: String,
    pub nodes: usize,
    pub elements: usize,
    pub values: Values,
    /// Which nodes and skin triangles of the fields belong to which body;
    /// none for a single solid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<SolvedBody>,
    /// What each connection carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<JointValue>,
    /// What the computation has to say, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Where the stress is highest and what is known of these places;
    /// absent: they were not looked at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peaks: Option<StressPeaks>,
    /// What the stamp is of, one by one: they say what changed when it no
    /// longer holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_of: Vec<MadeOf>,
    /// What each mesh of a refinement gave, the last one that of the
    /// solution; a static case has them in its values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rounds: Vec<RoundValue>,
}

/// What one mesh of a refinement gave a study that is no static case.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundValue {
    pub nodes: usize,
    pub elements: usize,
    /// The estimated error, percent of the energy norm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<f64>,
    /// What the study is about: the lowest frequency (Hz), the lowest load
    /// factor, the highest temperature (°C), the largest displacement (mm) or
    /// stress (MPa).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// The largest change since the mesh before of what is watched, percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
}

impl Solution {
    /// The solution of a single solid.
    pub fn new(stamp: String, nodes: usize, elements: usize, values: Values) -> Solution {
        Solution {
            stamp,
            nodes,
            elements,
            values,
            bodies: Vec::new(),
            joints: Vec::new(),
            notes: Vec::new(),
            peaks: None,
            made_of: Vec::new(),
            rounds: Vec::new(),
        }
    }

    pub fn as_static(&self) -> Option<&StaticValues> {
        match &self.values {
            Values::Static(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_frequency(&self) -> Option<&FrequencyValues> {
        match &self.values {
            Values::Frequency(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_fatigue(&self) -> Option<&FatigueValues> {
        match &self.values {
            Values::Fatigue(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_rotor(&self) -> Option<&RotorValues> {
        match &self.values {
            Values::Rotor(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_response(&self) -> Option<&ResponseValues> {
        match &self.values {
            Values::Response(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_nonlinear(&self) -> Option<&NonlinearValues> {
        match &self.values {
            Values::Nonlinear(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_impact(&self) -> Option<&ImpactValues> {
        match &self.values {
            Values::Impact(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_flow(&self) -> Option<&FlowValues> {
        match &self.values {
            Values::Flow(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_heat(&self) -> Option<&HeatValues> {
        match &self.values {
            Values::Heat(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_buckling(&self) -> Option<&BucklingValues> {
        match &self.values {
            Values::Buckling(v) => Some(v),
            _ => None,
        }
    }
}

/// What came out, by the kind of study.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Values {
    Static(StaticValues),
    Frequency(FrequencyValues),
    Buckling(BucklingValues),
    Heat(HeatValues),
    Rotor(RotorValues),
    Fatigue(FatigueValues),
    Response(ResponseValues),
    Nonlinear(NonlinearValues),
    Impact(ImpactValues),
    Flow(FlowValues),
    Form(FormValues),
}

impl Study {
    /// Is there something to draw of what was computed? Some kinds give numbers and
    /// tables alone, and a rotor without a critical speed has no shape.
    pub fn has_picture(&self) -> bool {
        let Some(solution) = &self.solution else {
            return false;
        };
        self.kind.draws(&solution.values)
    }
}

impl StudyKind {
    /// Is there something to draw when `values` came out of such a study?
    pub fn draws(self, values: &Values) -> bool {
        let has = match values {
            Values::Rotor(v) => !v.criticals.is_empty(),
            Values::Buckling(v) => !v.factors.is_empty(),
            Values::Frequency(v) => !v.modes.is_empty(),
            _ => true,
        };
        has && !self.about().gives.fields.is_empty()
    }
}

impl Values {
    /// The step of the fields that says most: the end of the way of the
    /// loads, or the moment of the largest stress; else the first one.
    pub fn telling_step(&self) -> usize {
        match self {
            Values::Nonlinear(v) => v.states.len().saturating_sub(1),
            Values::Impact(v) => v.worst_moment(),
            Values::Form(v) => v.step,
            // Its end.
            Values::Flow(v) => {
                let moments = v
                    .course
                    .as_ref()
                    .map_or(1, |c| c.averages.len() + c.moments.len());
                moments.saturating_sub(1)
            }
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StaticValues {
    /// mm, and where.
    pub max_displacement: f64,
    pub max_displacement_at: [f64; 3],
    /// MPa, and where.
    pub max_von_mises: f64,
    pub max_von_mises_at: [f64; 3],
    /// Strain energy, J; absent of a combined case, where it is not the sum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<f64>,
    /// The resultant of the restraints, N.
    pub reaction: [f64; 3],
    /// What each restraint carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<ReactionValue>,
    /// The resultant of the loads, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<[f64; 3]>,
    /// The estimated error, percent of the energy norm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<f64>,
    /// What each mesh of a refinement gave, the last one that of the
    /// solution.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<PassValue>,
    /// How many times larger the stresses could be before the material yields
    /// somewhere, with its strength at the temperature of each place; absent
    /// where one strength holds for a whole body, or none is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<f64>,
}

/// What a restraint carries: the force (N) and the moment (N·m) on the part
/// about `at`, the middle of its faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReactionValue {
    /// The restraint.
    pub item: ItemId,
    pub at: [f64; 3],
    pub force: [f64; 3],
    pub moment: [f64; 3],
}

/// What one mesh of a refinement gave.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassValue {
    pub elements: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<f64>,
    pub max_displacement: f64,
    pub max_von_mises: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrequencyValues {
    /// The mass of the mesh, kg.
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<ModeValue>,
}

/// One way the part vibrates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModeValue {
    /// Hz.
    pub frequency: f64,
    /// The part of the mass that moves along X, Y and Z, 0 to 1.
    pub participation: [f64; 3],
    /// The part of the moment of inertia about X, Y and Z through the centre
    /// of mass that turns, 0 to 1; absent of a solution of an earlier
    /// version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turning: Option<[f64; 3]>,
}

/// A result of another study that goes into this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Input {
    /// The study it comes from.
    pub from: ItemId,
    /// Which of its results ([`SOLUTION`]).
    pub what: String,
    /// How many times it counts.
    #[serde(default = "once", skip_serializing_if = "is_once")]
    pub factor: f64,
    /// Of a result over time, which moment.
    #[serde(default, skip_serializing_if = "Moment::is_last")]
    pub moment: Moment,
    /// Of temperatures: the temperature at which the part is free of stress,
    /// °C; absent: room temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_at: Option<f64>,
    /// Of temperatures: the stiffness and the strength of the material are those
    /// of the temperature at each place, not of one for the whole body.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_place: bool,
    /// Of the films of a flow: the flow is computed again with the
    /// temperatures of the walls until both agree.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_ways: bool,
    /// Of a calculated bearing: the restraint or load of this study whose
    /// values it gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<ItemId>,
    /// Of a course: the line of a chart over time it is. A load can take
    /// several inputs of this sort, one of each quantity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<CourseFrom>,
}

fn once() -> f64 {
    1.0
}

fn is_once(factor: &f64) -> bool {
    *factor == 1.0
}

/// A study: what holds the part, what loads it, what came out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub id: ItemId,
    /// `Static.1`.
    pub name: String,
    /// The number of its sets in the tree (`Restraints.2`), given once.
    pub number: u32,
    pub kind: StudyKind,
    /// Where its card stands on the study map; absent: it is laid out by its
    /// links. So is one that a file has off the map.
    #[serde(
        default,
        deserialize_with = "kangal_artisan::place::read_place",
        skip_serializing_if = "Option::is_none"
    )]
    pub place: Option<[f64; 2]>,
    /// The mesh it is computed on.
    pub mesh: ItemId,
    /// A material of the analysis' own; absent: the one of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<ItemId>,
    /// Its inputs that nothing was led to yet: `mesh` and `material` then
    /// say nothing ([`Study::is_open`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<Shared>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restraints: Vec<Item<Restraint>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<Item<Load>>,
    /// Restraints and loads that are kept but switched off.
    #[serde(default, skip_serializing_if = "Off::is_empty")]
    pub off: Off,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sensors: Vec<Sensor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    /// Results of studies made with this one that come back into it, until
    /// all agree.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub back: Vec<Back>,
    /// Of a response case, the table of its shaking: a size at each
    /// frequency (Hz) or time (s), docs/design/response-cases.md.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    /// Of a study that judges a recorded sound: its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<Recording>,
    /// Of a described kind: its tables over time, h, by the settings that ask
    /// for them (forms/courses.rs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub courses: BTreeMap<String, Vec<[f64; 2]>>,
    /// Of a described kind with a list, what is asked for each line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<EntrySettings>,
    /// Of a flame that burns by the steps of a file (held_scheme.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<HeldScheme>,
    /// Of a nonlinear case whose loads go by steps: the table (load_steps.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<LoadStep>,
    /// Of a study that is drawn: its blocks and wires (diagram.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<GraphDoc>,
    /// Of a harmonic case: the loads that swing larger, smaller or ahead of
    /// the others (load_swings.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub swings: Vec<LoadSwing>,
    /// Of a static case; absent: computed on the one mesh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refine: Option<Refinement>,
    /// What it is computed on instead of the whole bodies; absent: on them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<Slice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solution: Option<Solution>,
    /// The numbers of its computations, the last one's at the end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<StudyRun>,
    /// Pictures and values kept of its results.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
}

/// A restraint, load or local size without what it does.
#[derive(Clone, Copy, Debug)]
pub struct Supported<'a> {
    pub id: ItemId,
    pub name: &'a str,
    /// The faces picked for it.
    pub supports: &'a [Support],
    /// The groups whose faces it stands on too.
    pub groups: &'a [ItemId],
}

impl<T> Item<T> {
    /// The item without what it does.
    pub fn supported(&self) -> Supported<'_> {
        Supported {
            id: self.id,
            name: &self.name,
            supports: &self.supports,
            groups: &self.groups,
        }
    }
}

impl Study {
    fn blank(kind: StudyKind, mesh: ItemId) -> Study {
        Study {
            id: 0,
            name: String::new(),
            number: 0,
            kind,
            place: None,
            mesh,
            material: None,
            open: Vec::new(),
            restraints: Vec::new(),
            loads: Vec::new(),
            off: Off::default(),
            sensors: Vec::new(),
            inputs: Vec::new(),
            back: Vec::new(),
            curve: Vec::new(),
            recording: None,
            courses: BTreeMap::new(),
            entries: Vec::new(),
            scheme: None,
            steps: Vec::new(),
            diagram: None,
            swings: Vec::new(),
            refine: None,
            slice: None,
            solution: None,
            runs: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// Is it computed from the bodies, not from other solutions alone?
    pub fn needs_bodies(&self) -> bool {
        matches!(self.kind.about().basis, Basis::Mesh | Basis::Own)
    }

    /// Is it computed on the volume mesh of the bodies?
    pub fn needs_mesh(&self) -> bool {
        self.kind.about().basis == Basis::Mesh && self.slice.is_none()
    }

    /// Do displacements and stresses under loads come out of it? Those of plies are of
    /// many layers, which nothing that takes a stress over knows.
    pub fn gives_stress(&self) -> bool {
        self.kind.about().shows == Shows::Stress && !self.has_plies()
    }

    /// Do its stresses grow with its loads? Residual stresses in them stay as
    /// they are, however large the loads are and however often they come.
    pub(crate) fn stress_follows_loads(&self) -> bool {
        self.gives_stress() && self.input(RESIDUAL).is_none()
    }

    /// Can `load` stand in it?
    pub fn takes_load(&self, load: &Load) -> bool {
        if let Some(takes) = forms::taken_by(self.kind, load) {
            return takes;
        }
        let own = matches!(load, Load::Form(l) if self.kind.has_load_form(l.of));
        own || self.kind.about().loads.is_some_and(|takes| takes(load))
    }

    /// Can `restraint` stand in it?
    pub fn takes_restraint(&self, restraint: &Restraint) -> bool {
        (self.kind.about().restraints)(restraint)
    }

    /// Can `load` in it differ from place to place?
    pub fn takes_values_by_place(&self, load: &Load) -> bool {
        let own = match load {
            Load::Pressure(_) => {
                matches!(self.kind, StudyKind::Static | StudyKind::Nonlinear(_))
                    || self.kind.shaking().is_some()
            }
            _ => {
                load.varies_in().is_some()
                    && matches!(
                        self.kind,
                        StudyKind::HeatSteady | StudyKind::HeatOverTime(_)
                    )
            }
        };
        own && self.slice.is_none()
    }

    /// The restraints and loads in it that cannot stand in it.
    pub fn not_taken(&self) -> impl Iterator<Item = Supported<'_>> {
        let held = self.restraints.iter();
        let held = held.filter(|r| !self.takes_restraint(&r.what));
        let taken = |l: &Item<Load>| {
            self.takes_load(&l.what) && (l.varies.is_none() || self.takes_values_by_place(&l.what))
        };
        let loads = self.loads.iter().filter(move |l| !taken(l));
        held.map(Item::supported).chain(loads.map(Item::supported))
    }

    /// Does the solution of study `id` go into it?
    pub fn takes(&self, id: ItemId) -> bool {
        self.inputs.iter().any(|i| i.from == id)
    }

    /// Its restraints and loads.
    pub fn supported(&self) -> impl Iterator<Item = Supported<'_>> {
        (self.restraints.iter().map(Item::supported)).chain(self.loads.iter().map(Item::supported))
    }

    /// Does it hold restraint, load, sensor or kept result `id`?
    #[doc(hidden)]
    pub fn holds(&self, id: ItemId) -> bool {
        self.with_off().any(|i| i.id == id)
            || self.sensors.iter().any(|s| s.id == id)
            || self.kept_of(id).is_some()
    }
}

impl MeshPart {
    /// Are faces joined for this mesh, by hand or by the rule?
    pub fn joins_faces(&self) -> bool {
        self.detail.join_slivers || self.local_sizes.iter().any(|i| i.what.joined.is_some())
    }

    /// Does the mesh depend on what carries a load or a support?
    pub fn keeps_conditions(&self) -> bool {
        self.joins_faces() || self.detail.in_any_case
    }

    fn supported(&self) -> impl Iterator<Item = Supported<'_>> {
        self.local_sizes.iter().map(Item::supported)
    }
}

/// The analysis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    /// The part or product analysed; absent until one is chosen. In the file it is the
    /// one entry of `documents`, the member products and drawings have too:
    /// a vault finds and pins the links there.
    #[serde(
        default,
        rename = "documents",
        with = "one_link",
        skip_serializing_if = "Option::is_none"
    )]
    pub document: Option<Link>,
    /// The bodies of an assembly or of a part of several; empty: the one
    /// solid of a part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<AnalysedBody>,
    /// Bodies computed on without their small detail, or as plain ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simpler: Vec<Simpler>,
    /// How the bodies hold on to each other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<Connection>,
    /// Faces with a name, for restraints, loads and connections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<FaceGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<OwnMaterial>,
    /// The temperature (°C) the values of the materials are taken at.
    /// Absent: room temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// At least one.
    pub meshes: Vec<MeshPart>,
    /// The studies in tree order; none in a new analysis.
    pub studies: Vec<Study>,
    /// What stands on the study map for studies to be computed on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceCard>,
    pub next_id: ItemId,
    /// Per base name (`Clamp`), how many were made.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    /// The cases computed for several values of parameters of the design.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameter_studies: Vec<ParameterStudy>,
    /// Simple calculations the studies are held against.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hand_checks: Vec<HandCheck>,
    /// The limits of mesh quality the user changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_limits: Vec<OwnLimit>,
    /// The report as the user set it; absent: the usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportSetup>,
    /// Studies kept to be used again (docs/design/study-projects.md).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<StudyTemplate>,
    /// Fields of the file this version does not know, kept for writing back
    /// (docs/format/kanalysis.md, "Unknown members").
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The part's link as a list of at most one.
mod one_link {
    use super::Link;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(link: &Option<Link>, s: S) -> Result<S::Ok, S::Error> {
        link.as_slice().serialize(s)
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Option<Link>, D::Error> {
        let mut links = Vec::<Link>::deserialize(d)?;
        if links.len() > 1 {
            return Err(serde::de::Error::custom("an analysis has one document"));
        }
        Ok(links.pop())
    }
}

impl Default for Analysis {
    fn default() -> Self {
        Self::new()
    }
}

impl Analysis {
    /// An analysis of nothing yet, without a study.
    pub fn new() -> Self {
        let mut a = Analysis {
            document: None,
            bodies: Vec::new(),
            simpler: Vec::new(),
            connections: Vec::new(),
            groups: Vec::new(),
            materials: Vec::new(),
            temperature: None,
            meshes: Vec::new(),
            studies: Vec::new(),
            sources: Vec::new(),
            next_id: 1,
            counters: BTreeMap::new(),
            parameter_studies: Vec::new(),
            hand_checks: Vec::new(),
            mesh_limits: Vec::new(),
            report: None,
            templates: Vec::new(),
            extra: Map::new(),
        };
        let (id, name) = a.name_new("Tetrahedron Mesh");
        a.meshes.push(MeshPart {
            id,
            name,
            body: None,
            size: None,
            sag: None,
            order: ElementOrder::default(),
            local_sizes: Vec::new(),
            detail: MeshDetail::default(),
            conditions: Vec::new(),
        });
        a
    }

    /// An analysis with an empty static case that has all it needs of the
    /// part: what tests begin with.
    #[doc(hidden)]
    pub fn with_static_case() -> Self {
        let mut a = Analysis::new();
        let mesh = a.meshes[0].id;
        a.add_study(StudyKind::Static, mesh, None);
        a
    }

    /// A new, empty study on `mesh`, after the others. Its id.
    #[doc(hidden)]
    pub fn add_study(&mut self, kind: StudyKind, mesh: ItemId, material: Option<ItemId>) -> ItemId {
        let (id, name) = self.name_new(kind.base());
        let number = self.studies.iter().map(|s| s.number).max().unwrap_or(0) + 1;
        let sensors = (kind.first_sensors().iter())
            .map(|k| self.new_sensor(*k))
            .collect();
        let blank = Study::blank(kind, mesh);
        // One computed from solutions has the material of theirs.
        let material = material.filter(|_| blank.needs_bodies());
        self.studies.push(Study {
            id,
            name,
            number,
            material,
            sensors,
            ..blank
        });
        id
    }

    /// A static study that is not in the analysis, on its first mesh.
    #[doc(hidden)]
    pub fn blank_study(&self) -> Study {
        Study::blank(StudyKind::Static, self.meshes[0].id)
    }

    #[doc(hidden)]
    pub fn new_sensor(&mut self, what: SensorKind) -> Sensor {
        let (id, name) = self.name_new(what.base());
        Sensor { id, name, what }
    }

    pub fn study(&self, id: ItemId) -> Option<&Study> {
        self.studies.iter().find(|s| s.id == id)
    }

    pub fn study_mut(&mut self, id: ItemId) -> Option<&mut Study> {
        self.studies.iter_mut().find(|s| s.id == id)
    }

    /// The mesh `study` is computed on. A checked document has it.
    pub fn mesh_of(&self, study: &Study) -> &MeshPart {
        let found = self.meshes.iter().find(|m| m.id == study.mesh);
        found.unwrap_or(&self.meshes[0])
    }

    pub fn mesh_mut(&mut self, id: ItemId) -> Option<&mut MeshPart> {
        self.meshes.iter_mut().find(|m| m.id == id)
    }

    /// Every restraint, load and local size, those switched off too: its id, name and faces.
    pub fn supported(&self) -> impl Iterator<Item = Supported<'_>> {
        (self.meshes.iter().flat_map(MeshPart::supported))
            .chain(self.studies.iter().flat_map(Study::with_off))
    }

    /// The name of item `id`, except of a sensor or a study.
    pub fn name_of(&self, id: ItemId) -> Option<&str> {
        (self.supported().find(|i| i.id == id).map(|i| i.name))
            .or_else(|| Some(&self.body(id)?.name))
            .or_else(|| Some(&self.connection(id)?.name))
            .or_else(|| Some(&self.group(id)?.name))
            .or_else(|| Some(&self.parameter_study(id)?.name))
            .or_else(|| Some(&self.hand_check(id)?.name))
    }

    /// A new id for something that has its name already.
    #[doc(hidden)]
    pub fn new_id(&mut self) -> ItemId {
        self.take_id()
    }

    fn take_id(&mut self) -> ItemId {
        self.next_id += 1;
        self.next_id - 1
    }

    /// A new id and the name `<base>.<n>` for something new.
    #[doc(hidden)]
    pub fn name_new(&mut self, base: &str) -> (ItemId, String) {
        let n = self.counters.entry(base.to_owned()).or_insert(0);
        *n += 1;
        let name = format!("{base}.{n}");
        (self.take_id(), name)
    }

    /// The name the next `<base>.<n>` gets.
    #[doc(hidden)]
    pub fn next_name(&self, base: &str) -> String {
        let made = self.counters.get(base).copied().unwrap_or(0);
        format!("{base}.{}", made + 1)
    }

    /// Can study `id` go? One whose result goes into another stays.
    pub(crate) fn can_remove_study(&self, id: ItemId) -> bool {
        self.study(id).is_some()
            && !self
                .studies
                .iter()
                .any(|s| s.inputs.iter().any(|i| i.from == id))
    }

    /// Takes out the studies, restraints, loads, sensors, kept results,
    /// local sizes, bodies, connections, groups, parameter studies and hand
    /// calculations `ids`; false when none of them could go.
    pub fn remove(&mut self, ids: &[ItemId]) -> bool {
        let before = self.clone();
        for id in ids {
            if self.can_remove_study(*id) {
                self.studies.retain(|s| s.id != *id);
            }
        }
        for m in &mut self.meshes {
            m.local_sizes.retain(|i| !ids.contains(&i.id));
        }
        for s in &mut self.studies {
            s.restraints.retain(|i| !ids.contains(&i.id));
            s.loads.retain(|i| !ids.contains(&i.id));
            s.off.remove(ids);
            s.forget_in_steps(ids);
            s.swings.retain(|w| !ids.contains(&w.load));
            s.sensors.retain(|i| !ids.contains(&i.id));
            s.kept.retain(|i| !ids.contains(&i.id));
            s.drop_lost_given();
        }
        self.bodies.retain(|b| !ids.contains(&b.id));
        self.connections.retain(|c| !ids.contains(&c.id));
        self.remove_groups(ids);
        self.parameter_studies.retain(|p| !ids.contains(&p.id));
        self.hand_checks.retain(|h| !ids.contains(&h.id));
        self.drop_lost_kept();
        self.drop_lost_cases();
        self.drop_lost_checks();
        self.drop_unused();
        *self != before
    }

    /// Takes out the meshes and materials nothing uses: no study, no body,
    /// no source card. One mesh stays in any case.
    #[doc(hidden)]
    pub fn drop_unused(&mut self) {
        self.drop_lost_leads();
        self.drop_lost_back();
        let led = |a: &Analysis, what: Base| {
            let of_study =
                |s: &Study| what == Base::Mesh(s.mesh) || what == Base::Material(s.material);
            a.studies.iter().any(of_study) || a.is_on_card(what)
        };
        let of_body = |a: &Analysis, id: ItemId| {
            let uses = |b: &AnalysedBody| b.mesh == Some(id) || b.material == Some(id);
            a.bodies.iter().any(uses)
        };
        let mut materials = std::mem::take(&mut self.materials);
        materials.retain(|m| led(self, Base::Material(Some(m.id))) || of_body(self, m.id));
        self.materials = materials;
        let mut meshes = std::mem::take(&mut self.meshes);
        let spare = match meshes.iter().any(|m| led(self, Base::Mesh(m.id))) {
            true => None,
            false => (meshes.iter().find(|m| !of_body(self, m.id)))
                .or(meshes.first())
                .map(|m| m.id),
        };
        meshes
            .retain(|m| spare == Some(m.id) || led(self, Base::Mesh(m.id)) || of_body(self, m.id));
        self.meshes = meshes;
    }
}
