// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window side of the kinds of study that are only described
//! (docs/patterns/study-kinds.md). `kangal-model` says what a kind asks for and
//! gives; a file here adds how it is computed, its texts, its help and its
//! icons. Everything else is made from the description: the dialog, the rows
//! of its loads, the results, the report.
//!
//! A new kind is a file here with its [`Window`] and a line in [`WINDOWS`].

pub(crate) mod adjoint;
mod alternating;
mod battery;
pub(crate) mod bearing;
mod bent_far;
mod blocks;
mod boards;
mod bulk;
mod burst;
mod cage_motor;
mod cavitation;
mod cell;
mod coated;
pub(crate) mod condensed;
mod conditions;
mod coupled;
mod crack;
mod creep_life;
mod cylinder;
mod dies;
mod electric;
mod even;
mod fast_field;
mod fast_warmth;
mod flame;
mod floating;
mod flow_structure;
mod forming;
mod frame;
mod free_surface;
mod gas_cell;
mod heat_path;
mod improve;
mod light;
mod list;
mod load_scatter;
mod machine;
mod magnetic;
pub(crate) mod mechanism;
mod melting;
mod mixture;
mod moulding;
mod moving_field;
mod network;
mod nonlinear_motion;
mod offered;
mod on_voxels;
mod particles;
mod passage;
pub(crate) mod presets;
mod printing;
mod random_life;
mod results;
mod room;
mod rows;
mod running_gap;
mod sector;
mod shape;
mod sought;
mod sound;
mod splash;
mod squeal;
mod thin;
mod thin_blow;
pub(crate) mod told_first;
mod unbalance;
mod uneven_shaft;
mod vehicle;
mod waves;
mod weigh;
mod weld_fatigue;
mod wheel;
mod wheel_response;
mod wheel_strength;
mod who_warms;
mod worst;
mod wound;

pub(crate) use list::{Entries, Entry};
pub(crate) use passage::in_turns;
pub(crate) use results::{chart, table, OfForm};
pub(crate) use rows::{in_words, rows, said, set};
pub(crate) use sector::sides_alike;
pub(crate) use thin::{plies_not_judged, seen as seen_walls, SeenWalls};

use crate::analysis::{Filled, Load, LoadForm, StudyForm, StudyKind};
use crate::analysis_source::Source;
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::What;
use crate::engines::Engine;
use crate::help::ToolHelp;
use crate::registry::icon::Icon;
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::ribbon::MAX_SMALL;
use crate::workbench::WorkbenchId::Analysis as ANA;
use std::collections::{BTreeMap, BTreeSet};

/// In the order of `kangal_model::analysis::STUDIES`.
static WINDOWS: &[&Window] = &[
    &wheel::WINDOW,
    &unbalance::WINDOW,
    &mechanism::WINDOW,
    &thin::WINDOW,
    &thin_blow::WINDOW,
    &frame::WINDOW,
    &crack::GROWTH,
    &crack::CASE,
    &sound::MODES,
    &sound::TONES,
    &sound::SENT,
    &electric::WINDOW,
    &magnetic::WINDOW,
    &alternating::WINDOW,
    &shape::WINDOW,
    &sound::FILLED,
    &adjoint::WINDOW,
    &wheel_response::WINDOW,
    &sound::FLOWING,
    &sound::JUDGED,
    &burst::WINDOW,
    &creep_life::WINDOW,
    &weld_fatigue::WINDOW,
    &waves::RESONATOR,
    &waves::PORTS,
    &waves::ANTENNA,
    &waves::BODY,
    &waves::PATTERN,
    &waves::CONDUCTORS,
    &waves::PULSE,
    &waves::CABLES,
    &printing::WINDOW,
    &bulk::WINDOW,
    &splash::WINDOW,
    &forming::WINDOW,
    &forming::BLANK_WINDOW,
    &light::PATH,
    &light::LIGHTING,
    &bearing::ROLLING,
    &bearing::PLAIN,
    &flame::WINDOW,
    &passage::WINDOW,
    &running_gap::WINDOW,
    &squeal::WINDOW,
    &boards::COOLED,
    &boards::SHAKEN,
    &boards::PRESSED,
    &even::WINDOW,
    &network::WINDOW,
    &nonlinear_motion::WINDOW,
    &worst::WINDOW,
    &random_life::WINDOW,
    &machine::WINDOW,
    &battery::PACK,
    &battery::SAFETY,
    &battery::LAYERS,
    &battery::AGEING,
    &improve::WINDOW,
    &weigh::WINDOW,
    &flow_structure::WINDOW,
    &moulding::WINDOW,
    &moulding::GATE_WINDOW,
    &cell::WINDOW,
    &load_scatter::WINDOW,
    &fast_warmth::WINDOW,
    &fast_field::WINDOW,
    &free_surface::WINDOW,
    &cavitation::WINDOW,
    &mixture::WINDOW,
    &melting::WINDOW,
    &floating::WINDOW,
    &heat_path::WINDOW,
    &wheel_strength::WINDOW,
    &uneven_shaft::WINDOW,
    &sound::MET,
    &sound::PANEL,
    &who_warms::WINDOW,
    &light::BENT,
    &light::LAYERS,
    &light::GUIDE,
    &light::GRATING,
    &coupled::CERAMIC,
    &coupled::GROUND,
    &coupled::MOIST,
    &wound::WINDING_WINDOW,
    &wound::CURING_WINDOW,
    &wound::CORNER_WINDOW,
    &blocks::WINDOW,
    &cage_motor::WINDOW,
    &vehicle::WINDOW,
    &dies::WINDOW,
    &dies::BLOWN,
    &moving_field::WINDOW,
    &waves::ON_BODY,
    &cylinder::WINDOW,
    &gas_cell::WINDOW,
    &coated::WINDOW,
    &condensed::WINDOW,
];

/// What the window and the run need of a described kind.
pub(crate) struct Window {
    pub(crate) form: &'static StudyForm,
    pub(crate) engine: Engine,
    /// The lines of its list as the analysed document has them now.
    pub(crate) entries: Option<fn(&Source) -> Vec<Entry>>,
    /// Makes its dialog: `|_| study(&FORM)`.
    pub(crate) create: Factory,
    /// Make the dialogs of the loads only it has, in the order of the form:
    /// `|_| load(FORM.loads[0])`. A load of an earlier kind is left out.
    pub(crate) loads: &'static [Factory],
    /// The text key of the group its loads stand in.
    pub(crate) group: &'static str,
    /// `(key, English, Turkish)`; English only for now.
    pub(crate) texts: &'static [(&'static str, &'static str, &'static str)],
    pub(crate) help: &'static [ToolHelp],
    /// Of its command and those of its loads.
    pub(crate) icons: &'static [Icon],
}

/// The window side of `form`.
pub(crate) fn window(form: &StudyForm) -> &'static Window {
    let mut all = WINDOWS.iter().copied();
    let own = all.find(|w| w.form.id == form.id);
    own.unwrap_or_else(|| panic!("the kind of study {} has no window", form.id))
}

/// The dialog of a new study of the kind `form`.
fn study(form: &'static StudyForm) -> Box<dyn Command> {
    Box::new(StudySetup::new(StudyKind::Form(Filled::usual(form))))
}

/// The same with setting `id` at `v` instead of what files without it mean.
fn study_with(form: &'static StudyForm, id: &str, v: f64) -> Box<dyn Command> {
    let usual = Filled::usual(form);
    let kind = StudyKind::Form(usual.with(id, v).unwrap_or(usual));
    Box::new(StudySetup::new(kind))
}

/// The dialog of a new load `form`.
fn load(form: &'static LoadForm) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(Load::Form(Filled::usual(form)))))
}

/// The studies stand behind those with code of their own.
const AFTER_CASES: u32 = 200;
/// The groups of loads stand behind that of the rotors.
const AFTER_ROTOR: u32 = 57;

pub(crate) fn register(r: &mut Registrar, tab: &'static str) {
    r.strings(TEXT);
    r.strings(sought::TEXT);
    r.strings(bent_far::TEXT);
    sound::register(r);
    r.strings(waves::TEXT);
    r.strings(waves::NEARBY);
    r.strings(light::TEXT);
    r.strings(bearing::TEXT);
    let mut so_far = SoFar::default();
    for (n, w) in (0u32..).zip(WINDOWS) {
        r.command(Cmd::new(w.form.kind.command).on(ANA).create(w.create));
        r.item("tb_ana_cases", AFTER_CASES + n, w.form.kind.command);
        register_loads(r, w, tab, &mut so_far);
        r.strings(w.texts);
        r.help(w.help);
        r.icons(w.icons);
    }
    boards::register(r);
    blocks::register(r, tab);
}

/// The commands of the loads of `form` that no kind before it has.
fn own_loads(form: &StudyForm, made: &BTreeSet<&'static str>) -> Vec<&'static str> {
    let all = form.loads.iter().map(|l| l.command);
    all.filter(|id| !made.contains(id)).collect()
}

/// The first two loads stand large, the next ones small as far as there is
/// room; the rest is in the menu of the group. Kinds that share a group stand
/// behind each other in it.
fn register_loads(r: &mut Registrar, w: &Window, tab: &'static str, so_far: &mut SoFar) {
    let ids = own_loads(w.form, &so_far.made);
    debug_assert_eq!(ids.len(), w.loads.len(), "the loads of {}", w.form.id);
    so_far.made.extend(&ids);
    if ids.is_empty() {
        return;
    }
    let ids: &'static [&'static str] = Vec::leak(ids);
    let there = so_far.groups.entry(w.group).or_insert(0);
    if *there == 0 {
        let (large, rest) = ids.split_at(ids.len().min(2));
        let small = &rest[..rest.len().min(MAX_SMALL)];
        r.group(Group {
            name: w.group,
            place: Place::Ribbon(ANA, tab),
            order: AFTER_ROTOR,
            large,
            small,
        });
    }
    for (id, create) in ids.iter().zip(w.loads) {
        *there += 1;
        r.command(Cmd::new(id).on(ANA).create(*create));
        r.item(w.group, 10 * *there, id);
    }
}

/// What the kinds before one have registered.
#[derive(Default)]
struct SoFar {
    /// The commands of their loads.
    made: BTreeSet<&'static str>,
    /// Their groups, with the number of items in each.
    groups: BTreeMap<&'static str, u32>,
}

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_tree_form_solution", "Solution.{}", ""),
    ("f_ana_verdict", "What it says", ""),
    (
        "err_ana_course",
        "Type two or more pairs of time and size, by rising time from 0 on: 0 0; 0.5 1; 8 1",
        "",
    ),
    ("f_ana_save_file", "Save as a file for other programs", ""),
];

#[cfg(test)]
mod reads_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::STUDIES;

    #[test]
    fn every_form_has_its_window() {
        let ids =
            |all: Vec<&'static StudyForm>| -> Vec<&str> { all.iter().map(|f| f.id).collect() };
        let windows = WINDOWS.iter().map(|w| w.form).collect();
        assert_eq!(ids(windows), ids(STUDIES.to_vec()));
    }

    /// The dialogs of the loads of a window stand in the order of the form,
    /// without those an earlier kind has.
    #[test]
    fn every_load_has_one_dialog() {
        let mut made = BTreeSet::new();
        for w in WINDOWS {
            let own = own_loads(w.form, &made);
            assert_eq!(own.len(), w.loads.len(), "{}: {own:?}", w.form.id);
            made.extend(own);
        }
    }

    /// Their words and icons are looked for where the texts are
    /// (`kangal-commands`, `core_tests/study_form_words_tests.rs`).
    #[test]
    fn lists_have_their_lines_and_choices_their_names() {
        for w in WINDOWS {
            let form = w.form;
            assert_eq!(form.list.is_some(), w.entries.is_some(), "{}", form.id);
            let of_list = form.list.iter().flat_map(|l| l.settings);
            let of_loads = form.loads.iter().flat_map(|l| l.settings);
            for s in form.settings.iter().chain(of_list).chain(of_loads) {
                if let crate::analysis::Takes::Choice { ids, keys, .. } = s.takes {
                    assert_eq!(ids.len(), keys.len(), "{}: {}", form.id, s.id);
                }
            }
        }
    }
}
