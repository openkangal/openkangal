// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kinds of study that are only described (docs/patterns/study-kinds.md).
//! A form says what a kind asks for, which loads it has and what comes out
//! of it; the dialogs, the file, the stamps, the results, the sensors and
//! the report are made from that. A new kind is a file here with its
//! [`StudyForm`] and a line in [`STUDIES`]; how it is computed, its texts and
//! its icons are its file in `kangal-cmd-analysis/src/forms/`.

mod acting;
mod adjoint;
mod alternating;
mod battery;
mod bearing;
mod bent_far;
mod blade_stream;
mod bladed_disc;
mod blocks;
mod blowing;
mod blown_sheet;
mod boards;
mod bulk;
mod bulk_deep;
pub mod burst;
mod cage_motor;
mod cavitation;
mod cell;
mod chosen_wall;
mod circuit;
mod closed_room;
mod coated;
mod condensed;
mod coupled;
mod courses;
mod crack_blocks;
mod crack_case;
mod crack_growth;
mod crack_place;
pub mod creep_life;
mod cylinder;
mod dies;
mod electric;
mod end_hinge;
mod entries;
mod even;
mod fast_field;
mod fast_warmth;
mod fatigue_loads;
mod fields;
mod filled;
mod flame;
mod floating;
mod flow_structure;
mod forming;
mod forming_tools;
mod frame;
mod frame_bodies;
mod free_surface;
mod gas_cell;
mod gases_in;
mod gate_search;
mod grain_wall;
mod heat_path;
mod heat_walls;
mod ice_heater;
mod improve;
mod in_ground;
mod light;
mod load_scatter;
mod machine;
mod made_of;
mod magnetic;
mod mechanism;
mod melting;
mod mixture;
mod moulding;
mod moved_part;
mod moving_field;
mod network;
mod nonlinear_motion;
mod particles;
mod passage;
mod printing;
mod random_life;
mod room;
mod rows;
mod running_gap;
mod sea_waves;
mod settings;
mod shaft_line;
mod shape;
mod shining;
mod sought;
mod sound;
mod splash;
mod spray_nozzle;
mod squeal;
mod standing;
mod stream_rows;
#[cfg(test)]
mod tests;
mod thin;
mod thin_blow;
mod thin_bodies;
mod turning_axis;
mod unbalance;
mod uneven_shaft;
mod values;
mod vehicle;
mod verdict;
mod waves;
mod weigh;
pub mod weld_fatigue;
mod weld_root;
mod wheel;
mod wheel_response;
mod wheel_strength;
mod who_warms;
mod worst;
mod wound;

pub use acting::Driven;
pub use adjoint::ADJOINT;
pub use alternating::ALTERNATING;
pub use battery::{
    BATTERY_CELLS, BATTERY_PACK, BATTERY_SAFETY, CELL_AGEING, CELL_KINDS, CELL_LAYERS,
    HEAT_OF_CELLS,
};
pub use bearing::{BEARING_SUPPORT, LIFE_FACTORS, PLAIN_BEARING, ROLLING_BEARING, SPEEDS};
pub use bent_far::bends_far;
pub use bladed_disc::BLADED_DISC;
pub use blocks::BLOCKS;
pub use blowing::BLOWING;
pub use blown_sheet::BLOWN_SHEET;
pub use boards::{
    BOARD, BOARD_ALLOYS, BOARD_BODY, BOARD_BOW, BOARD_COPPER, BOARD_EVENT, BOARD_NEEDLE,
    BOARD_PART, BOARD_PRESSED, BOARD_SAG, BOARD_SHAKEN, BOARD_SKIN, BOARD_VIAS,
};
pub use bulk::{
    BULK_FLOW, BULK_HARDEST, BULK_PUSH, GRAIN_FILL, GRAIN_FORCE, GRAIN_GROUP, GRAIN_INFLOW,
    GRAIN_SPEED, GRAIN_WARMTH, WEAR_DEPTH,
};
pub use bulk_deep::WARM_WALL;
pub use burst::BURST;
pub use cage_motor::CAGE_MOTOR;
pub use cavitation::{CAVITATION, VAPOUR_SHARE};
pub use cell::CELL;
pub use chosen_wall::CHOSEN_WALL;
pub use closed_room::CLOSED_ROOM;
pub use coated::COATED;
pub(super) use condensed::HOUSING_FEED;
pub use condensed::{CONDENSED, CONDENSED_PART, CONDENSED_SECOND, CONDENSED_THIRD, KEPT_PLACE};
pub use coupled::{MOISTURE, PIEZO, SETTLING};
pub use courses::{CourseForm, COURSES};
pub use crack_blocks::CRACK_BLOCKS;
pub use crack_case::CRACK_CASE;
pub use crack_growth::{CRACK_GROWTH, LARGEST_K};
pub use crack_place::CRACK_PLACE;
pub use creep_life::CREEP_LIFE;
pub(in crate::analysis) use cylinder::ignites_by_scheme;
pub use cylinder::CYLINDER;
pub use dies::{DIES, DIE_OUTLETS, MEASURED_FLOW};
pub use electric::ELECTRIC;
pub use end_hinge::END_HINGE;
pub use entries::{EntrySettings, ListForm};
pub use even::EVEN;
pub use fast_field::{FAST_FIELD, RUNS as FAST_RUNS};
pub use fast_warmth::{FAST_WARMTH, TAUGHT, TESTED};
pub use fatigue_loads::{EVENT_CASES, JUDGED_FACES, LOAD_EVENT};
pub use fields::{FieldForm, FieldId, FieldValues};
pub use filled::{Filled, Form};
pub(in crate::analysis) use flame::by_scheme;
pub use flame::FLAME;
pub use floating::{FLOATING, FLOAT_BODY, FLOAT_DEPTH, FLOAT_OPENING, FLOAT_WEIGHT};
pub use flow_structure::FLOW_STRUCTURE;
pub use forming::{
    BLANK_ESTIMATE, BLANK_NECKING, BLANK_THICKNESS, BLANK_THINNING, FORMING, NECKING_USED,
    SHEET_PRESSED, SHEET_THICKNESS, SHEET_THINNING, TOOL_MOVED,
};
pub use frame::FRAME;
pub use frame_bodies::BAR_ASKS;
pub use free_surface::{
    FREE_INLET, FREE_LEVEL, FREE_OPENING, FREE_SURFACE, HIGHEST_PRESSURE, LIQUID_BODY,
    SURFACE_SPEED,
};
pub use gas_cell::GAS_CELL;
pub use gases_in::GASES_IN;
pub use gate_search::{GATE_FACES, GATE_SEARCH};
pub use grain_wall::GRAIN_WALL;
pub use heat_path::HEAT_PATH;
pub use heat_walls::{
    BLOWN_SURFACE, BOILING_WALL, CHANNEL_STREAM, COOLED_WALL, COOLING_ITEM, FILM_BY_TEMPERATURE,
    PART_BY_RESISTANCES, REGULATED_HEAT, RUBBING_FACES, SEEBECK_VALUES, TURNING_SURFACE,
    WALL_LAYERS,
};
pub use ice_heater::ICE_HEATER;
pub use improve::IMPROVE;
pub use in_ground::GROUND;
pub use light::{
    LIGHTING, LIGHT_ANGLE, LIGHT_BENT, LIGHT_ERROR, LIGHT_EYE, LIGHT_FINISH, LIGHT_GLASS,
    LIGHT_GRATING, LIGHT_GUIDE, LIGHT_IN, LIGHT_LAYERS, LIGHT_ON_FACES, LIGHT_PATH, LIGHT_PLANE,
    LIGHT_SEEN, LIGHT_SKY, LIGHT_SOURCE, LIGHT_STOP, RULED_LINES, THIN_LAYERS, TURNING_MIRROR,
};
pub use load_scatter::{
    LOAD_SCATTER, SCATTERED, SCATTER_ABOVE, SCATTER_MEAN, SCATTER_MOVED, SCATTER_MOVED_SPREAD,
    SCATTER_SPREAD,
};
pub use machine::MACHINE;
pub use made_of::{BARS_INSIDE, FACE_COAT, PLIES_IN_BODY};
pub use magnetic::MAGNETIC;
pub use mechanism::passed_on::{BELT, CAM, TEETH};
pub use mechanism::table_force::TABLE_FORCE;
pub use mechanism::{CONTACT, MECHANISM, MECHANISM_ID, SPRING};
pub use melting::MELTING;
pub use mixture::{MIXTURE, MIXTURE_LAYERS};
pub use moulding::{MOULDING, MOULD_GATE};
pub use moved_part::MOVED_PART;
pub use moving_field::MOVING_FIELD;
pub use network::{NETWORK, NETWORK_ID};
pub use nonlinear_motion::NONLINEAR_MOTION;
pub use particles::{GATE, MOVING, OUTLET};
pub use passage::PASSAGE;
pub use printing::{PRINTING, PRINT_BEND, PRINT_YIELDED};
pub use random_life::{
    RANDOM_HOURS, RANDOM_LIFE, RANDOM_MIDDLE, RANDOM_PACE, RANDOM_REGULAR, RANDOM_STRESS,
    RANDOM_USED, SWEPT_CYCLES, SWUNG_STRESS,
};
pub use rows::RowsForm;
pub use running_gap::{GAP, RUNNING_GAP};
pub use sea_waves::SEA_WAVES;
pub use settings::{always, Setting, Settings, Takes};
pub use shaft_line::{COUPLED_MACHINE, SWINGING_TORQUE};
pub use shape::SHAPE;
pub use shining::SHINING_WALL;
pub use sound::{
    FILLED_PART, FLOW_NOISE, JUDGED_SOUND, ROOM_ABSORBER, ROOM_ENDLESS, ROOM_MICROPHONE,
    ROOM_MODES, ROOM_OPENING, ROOM_POINT_SOURCE, ROOM_SOUND, ROOM_SOURCE, SENT_SOUND,
    SOUNDING_FACES, SOUND_LEVEL, SOUND_MOMENT, SOUND_ON_BODY, SOUND_SHAPE, SOUND_SIZE,
    SOUND_THROUGH, SOUND_VELOCITY,
};
pub use splash::{
    LIQUID_FILL, LIQUID_INFLOW, LIQUID_PRESSURE, LIQUID_SPEED, SPLASHING, SPLASH_HARDEST,
    SPLASH_PUSH,
};
pub use spray_nozzle::SPRAY_NOZZLE;
pub use squeal::SQUEAL;
pub(super) use standing::taken_by;
pub use standing::{CARRIED_MASS, FORCE_PAIR, FREE_PART, PRESSURE_ALONG};
pub use thin::{PLY_RESERVE, THIN, WALL_THICKNESS};
pub use thin_blow::THIN_BLOW;
pub use unbalance::UNBALANCE;
pub use uneven_shaft::UNEVEN_SHAFT;
pub use values::{ChartForm, FormCell, FormValues, GivenFile, Line, Said, TableForm, Weight};
pub use vehicle::VEHICLE;
pub use verdict::good;
pub use waves::{
    ANTENNA, ANTENNA_ON_BODY, CABLES, CONDUCTORS, CONDUCTOR_END, CONDUCTOR_START, OWN_CURRENT,
    RESONATOR, SKIN_CURRENT, SKIN_CURRENT_NOW, SMALL_ANTENNA, WAVE_BODY, WAVE_ELECTRIC,
    WAVE_ELECTRIC_NOW, WAVE_GAP, WAVE_INTO_METAL, WAVE_MAGNETIC, WAVE_MAGNETIC_NOW, WAVE_MATERIAL,
    WAVE_PATTERN, WAVE_PORT, WAVE_PORTS, WAVE_PULSE, WAVE_WALL,
};
pub use weigh::{WEIGH, WEIGHED};
pub use weld_fatigue::{WELD_FATIGUE, WELD_TOE};
pub use weld_root::WELD_ROOT;
pub use wheel::WHEEL;
pub use wheel_response::WHEEL_RESPONSE;
pub use wheel_strength::WHEEL_STRENGTH;
pub use who_warms::{HEATS as TOLD_HEATS, WHO_WARMS_WHOM};
pub use worst::{
    RULES_MOVED, RULES_PULL, RULES_PUSH, RULES_STRESS, WORST, WORST_MOVED, WORST_PULL, WORST_PUSH,
    WORST_STRESS,
};
pub use wound::{CURED_CORNER, CURING, WINDING};

use super::conditions::{FacesNeeded, Load};
use super::gives::Given;
use super::kinds::{Basis, Family, Held, Kind, Shows, StudyKind};
use super::Values;
use crate::units::Quantity;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Every kind that is described, in the order their commands stand in.
pub static STUDIES: &[&StudyForm] = &[
    &WHEEL,
    &UNBALANCE,
    &MECHANISM,
    &THIN,
    &THIN_BLOW,
    &FRAME,
    &CRACK_GROWTH,
    &CRACK_CASE,
    &ROOM_MODES,
    &ROOM_SOUND,
    &SENT_SOUND,
    &ELECTRIC,
    &MAGNETIC,
    &ALTERNATING,
    &SHAPE,
    &FILLED_PART,
    &ADJOINT,
    &WHEEL_RESPONSE,
    &FLOW_NOISE,
    &JUDGED_SOUND,
    &BURST,
    &CREEP_LIFE,
    &WELD_FATIGUE,
    &RESONATOR,
    &WAVE_PORTS,
    &ANTENNA,
    &WAVE_BODY,
    &WAVE_PATTERN,
    &CONDUCTORS,
    &WAVE_PULSE,
    &CABLES,
    &PRINTING,
    &BULK_FLOW,
    &SPLASHING,
    &FORMING,
    &BLANK_ESTIMATE,
    &LIGHT_PATH,
    &LIGHTING,
    &ROLLING_BEARING,
    &PLAIN_BEARING,
    &FLAME,
    &PASSAGE,
    &RUNNING_GAP,
    &SQUEAL,
    &BOARD,
    &BOARD_SHAKEN,
    &BOARD_PRESSED,
    &EVEN,
    &NETWORK,
    &NONLINEAR_MOTION,
    &WORST,
    &RANDOM_LIFE,
    &MACHINE,
    &BATTERY_PACK,
    &BATTERY_SAFETY,
    &CELL_LAYERS,
    &CELL_AGEING,
    &IMPROVE,
    &WEIGH,
    &FLOW_STRUCTURE,
    &MOULDING,
    &GATE_SEARCH,
    &CELL,
    &LOAD_SCATTER,
    &FAST_WARMTH,
    &FAST_FIELD,
    &FREE_SURFACE,
    &CAVITATION,
    &MIXTURE,
    &MELTING,
    &FLOATING,
    &HEAT_PATH,
    &WHEEL_STRENGTH,
    &UNEVEN_SHAFT,
    &SOUND_ON_BODY,
    &SOUND_THROUGH,
    &WHO_WARMS_WHOM,
    &LIGHT_BENT,
    &LIGHT_LAYERS,
    &LIGHT_GUIDE,
    &LIGHT_GRATING,
    &PIEZO,
    &SETTLING,
    &MOISTURE,
    &WINDING,
    &CURING,
    &CURED_CORNER,
    &BLOCKS,
    &CAGE_MOTOR,
    &VEHICLE,
    &DIES,
    &BLOWN_SHEET,
    &MOVING_FIELD,
    &ANTENNA_ON_BODY,
    &CYLINDER,
    &GAS_CELL,
    &COATED,
    &CONDENSED,
];

/// A kind of study.
pub struct StudyForm {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// What is known of any kind; start from [`PLAIN`].
    pub kind: Kind,
    pub settings: &'static [Setting],
    /// Settings asked for once for each of several things.
    pub list: Option<ListForm>,
    /// Does it depend on the joints of the product and their commands?
    pub joints: bool,
    /// The loads only such studies have. Those of other kinds it takes are
    /// said by `kind.loads`.
    pub loads: &'static [&'static LoadForm],
    /// The values by place that no other kind has. What a picture offers is
    /// `kind.gives.fields`.
    pub fields: &'static [&'static FieldForm],
    pub tables: &'static [TableForm],
    pub charts: &'static [ChartForm],
    pub moves: Moves,
    /// Do the size and the order of the study's mesh count? They are left out
    /// of its card, its tree and its stamp when they do not.
    pub sized: bool,
}

/// How the steps of a kind that shows displacements are played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    /// There and back, amplified: a loaded part.
    Loaded,
    /// To both sides, amplified: the shape of a motion.
    Swinging,
    /// From step to step in true size: a mechanism.
    TrueSize,
}

/// A load only described kinds have.
pub struct LoadForm {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// The base name of such a load: `Voltage.1`.
    pub base: &'static str,
    /// The command that makes it, which is also its icon.
    pub command: &'static str,
    pub faces: FacesNeeded,
    pub settings: &'static [Setting],
    /// It does nothing when all these settings are 0; none: it always does
    /// something.
    pub idle_without: &'static [&'static str],
    pub symbol: Symbol,
    /// The text key that says no study takes it.
    pub no_study: &'static str,
}

/// How a load is drawn on its faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    None,
    /// Arrows into the faces.
    Into,
    /// Arrows out of them.
    OutOf,
    /// A short line square to them.
    Line,
}

/// What the kinds have in common unless their form says otherwise: computed
/// on the volume mesh, no restraints, loads or feeds, one step. `base`,
/// `question`, `command`, `prompt`, `solution`, `gives` and `shows` are for
/// each form to say.
pub const PLAIN: Kind = Kind {
    base: "",
    family: Family::Structure,
    question: "",
    command: "",
    prompt: "",
    solution: "ana_tree_form_solution",
    basis: Basis::Mesh,
    held: Held::Not,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    has_values: |m| m.density > 0.0,
    needing: |_| None,
    feeds: &[],
    gives: &super::gives::OF_NOTHING,
    shows: Shows::Form(""),
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[],
    first_sensors: 0,
    is_value: |v| matches!(v, Values::Form(_)),
    is_usable: |kind| matches!(kind, StudyKind::Form(f) if f.settings.is_usable()),
    settings: |kind| match kind {
        StudyKind::Form(f) => f.stamp(),
        _ => String::new(),
    },
    reads_density: false,
};

impl Form for StudyForm {
    const WHAT: &'static str = "kind of study";

    fn id(&self) -> &'static str {
        self.id
    }

    fn settings(&self) -> &'static [Setting] {
        self.settings
    }

    fn find(id: &str) -> Option<&'static StudyForm> {
        STUDIES.iter().copied().find(|f| f.id == id)
    }

    fn later(&self) -> &'static [&'static str] {
        match self.id {
            id if id == PASSAGE.id => passage::LATER,
            id if id == ADJOINT.id => adjoint::LATER,
            _ => &[],
        }
    }
}

impl Form for LoadForm {
    const WHAT: &'static str = "load";

    fn id(&self) -> &'static str {
        self.id
    }

    fn settings(&self) -> &'static [Setting] {
        self.settings
    }

    fn find(id: &str) -> Option<&'static LoadForm> {
        load_forms().find(|f| f.id == id)
    }

    fn later(&self) -> &'static [&'static str] {
        match self.id {
            id if id == BOARD_PART.id => return boards::PART_LATER,
            id if id == BLOWING.id => return blowing::LATER,
            id if id == MOVED_PART.id => return moved_part::LATER,
            _ => {}
        }
        let own = [forming_tools::later, light::later, network::later];
        let mut all = own.into_iter().map(|later| later(self.id));
        all.find(|l| !l.is_empty()).unwrap_or_default()
    }
}

/// Loads that are described while the kinds that take them have code of their own.
static LOOSE: &[&LoadForm] = &[
    &BLADED_DISC,
    &BLOWING,
    &BLOWN_SURFACE,
    &GASES_IN,
    &GRAIN_WALL,
    &ICE_HEATER,
    &MOVED_PART,
    &SPRAY_NOZZLE,
    &SHINING_WALL,
    &TURNING_SURFACE,
    &COOLED_WALL,
    &BOILING_WALL,
    &FILM_BY_TEMPERATURE,
    &CHANNEL_STREAM,
    &REGULATED_HEAT,
    &WALL_LAYERS,
    &RUBBING_FACES,
    &COOLING_ITEM,
    &PART_BY_RESISTANCES,
    &SEEBECK_VALUES,
    &CARRIED_MASS,
    &FREE_PART,
    &PLIES_IN_BODY,
    &BARS_INSIDE,
    &FACE_COAT,
    &PRESSURE_ALONG,
    &CLOSED_ROOM,
    &FORCE_PAIR,
    &COUPLED_MACHINE,
    &SWINGING_TORQUE,
    &LOAD_EVENT,
    &JUDGED_FACES,
];

/// The loads of all forms; one two kinds share comes twice.
pub fn load_forms() -> impl Iterator<Item = &'static LoadForm> {
    let own = STUDIES.iter().flat_map(|f| f.loads);
    own.chain(LOOSE).copied()
}

/// What `key` measures, the row of a setting of any form.
pub fn quantity_of_setting(key: &str) -> Option<Quantity> {
    let own = STUDIES.iter().flat_map(|f| f.settings);
    let own = own.chain(entries::settings_of_lists());
    let mut all = own.chain(load_forms().flat_map(|l| l.settings));
    all.find(|s| s.key == key)?.quantity()
}

impl StudyKind {
    /// Every kind as a new study starts: those with code of their own, then
    /// the described ones.
    pub fn all_new() -> impl Iterator<Item = StudyKind> {
        let described = STUDIES
            .iter()
            .copied()
            .map(|f| StudyKind::Form(Filled::usual(f)));
        StudyKind::NEW.iter().copied().chain(described)
    }

    /// The form of a described kind.
    pub fn form(self) -> Option<Filled<StudyForm>> {
        match self {
            StudyKind::Form(f) => Some(f),
            _ => None,
        }
    }

    /// The commands of the loads only this kind has.
    pub fn form_loads(self) -> impl Iterator<Item = &'static str> {
        let own = self.form().map_or(&[][..], |f| f.of.loads);
        own.iter().map(|l| l.command)
    }

    /// Can anything load it, whether loads of all kinds or its own?
    pub fn has_loads(self) -> bool {
        let twists = matches!(self, StudyKind::Rotor(s) if s.twisting);
        twists
            || self.takes_events()
            || self.about().loads.is_some()
            || self.form_loads().next().is_some()
    }

    /// Is it computed on one sector of a wheel, whose two cuts belong together?
    pub fn is_on_sector(self) -> bool {
        let of = self.form().map(|f| f.of.id);
        of.is_some_and(|id| [WHEEL.id, WHEEL_RESPONSE.id, WHEEL_STRENGTH.id].contains(&id))
    }

    /// Do the size and the order of the mesh count for it?
    pub fn is_sized(self) -> bool {
        match self.about().basis {
            Basis::Mesh => true,
            Basis::Own => self.form().map_or(self.flowing().is_none(), |f| f.of.sized),
            Basis::Numbers | Basis::Solutions => false,
        }
    }

    /// Does it make cells of its own for a fluid? Of the mesh it takes the sizes on faces and
    /// in regions only.
    pub fn makes_cells(self) -> bool {
        let own = [FREE_SURFACE.id, CAVITATION.id];
        self.flowing().is_some() || self.form().is_some_and(|f| own.contains(&f.of.id))
    }

    /// Is `load` one of its own?
    pub(super) fn has_load_form(self, load: &LoadForm) -> bool {
        let own = self.form().map_or(&[][..], |f| f.of.loads);
        own.iter().any(|l| l.id == load.id)
    }

    /// Can `values` be what came out of a study of this kind?
    pub fn has_given(self, values: &Values) -> bool {
        let fits = match (self.form(), values) {
            (Some(f), Values::Form(v)) => v.fits(f.of),
            _ => true,
        };
        fits && (self.about().is_value)(values)
    }
}

impl Load {
    /// Is it the described load `id`?
    pub fn is_form(&self, id: &str) -> bool {
        matches!(self, Load::Form(f) if f.of.id == id)
    }
}

/// A number of a described kind that can be watched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watched {
    pub study: &'static str,
    pub number: &'static str,
}

impl Watched {
    pub const fn new(study: &'static str, number: &'static str) -> Watched {
        Watched { study, number }
    }

    pub fn given(self) -> Option<&'static Given> {
        let form = StudyForm::find(self.study)?;
        let mut numbers = form.kind.gives.numbers.iter();
        numbers.find(|g| g.id == self.number)
    }
}

impl Serialize for Watched {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&format_args!("{}.{}", self.study, self.number))
    }
}

impl<'d> Deserialize<'d> for Watched {
    fn deserialize<D: Deserializer<'d>>(d: D) -> Result<Watched, D::Error> {
        let text = String::deserialize(d)?;
        let found = text.split_once('.').and_then(|(study, number)| {
            let form = StudyForm::find(study)?;
            let given = form.kind.gives.numbers.iter().find(|g| g.id == number)?;
            Some(Watched::new(form.id, given.id))
        });
        found.ok_or_else(|| serde::de::Error::custom(format!("no number {text} to watch")))
    }
}
