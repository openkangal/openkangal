// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the Bladed Wheel dialog: the duty, the main dimensions, and
//! the refinements under More. A row is there when the chosen kind of wheel
//! uses it.

use super::report;
use super::{Active, BladedWheelCommand};
use crate::bladed_wheel::turbo::{Duty, Fibres, WheelKind, WheelSpec};
use crate::bladed_wheel::{BladedWheel, WheelResult};
use crate::command::{more_heading, Cx, Field, FieldValue, Pick};
use crate::transformation::pick_of;

pub(super) const KIND: &str = "f_bw_kind";
pub(super) const SIZE: &str = "f_bw_size";
pub(super) const WARNINGS: &str = "f_bw_warnings";
pub(super) const NOTE: &str = "f_bw_state";
const SPLITTERS: &str = "f_bw_splitters";
const CLOCKWISE: &str = "f_bw_clockwise";
const FIBRES: &str = "f_bw_fibres";
const RESULT: &str = "f_bw_result";
const OF: &str = "f_bw_of";
const DRIVES: &str = "f_bw_drives";
/// The same box where the vanes stand behind the compressor.
const BEHIND: &str = "f_bw_behind";
/// The box of vanes that take the swirl out behind another wheel.
const AFTER: &str = "f_bw_after";
const PLANE: &str = "f_bw_plane";
const CENTER: &str = "f_bw_center";
const REVERSED: &str = "f_bw_reversed";
const BLADES: &str = "f_bw_blades";
const WALL: &str = "f_bw_wall";
const CLEARANCE: &str = "f_bw_clearance";

/// In the order of `WheelKind::ALL`.
const KINDS: &[&str] = &[
    "bw_radial_compressor",
    "bw_radial_turbine",
    "bw_axial_turbine",
    "bw_guide_vanes",
    "bw_axial_fan",
    "bw_pump",
    "bw_diffuser",
];
/// In the order of `WheelResult::ALL`.
const RESULTS: &[&str] = &["bw_wheel", "bw_passage", "bw_casing"];
const FIBRE_KINDS: [Fibres; 3] = [Fibres::Free, Fibres::Straight, Fibres::Radial];
const FIBRE_NAMES: &[&str] = &["bw_fibres_free", "bw_fibres_straight", "bw_fibres_radial"];

/// Where a splitter starts when they are switched on.
const SPLITTER_START: f64 = 0.38;

/// What the selection boxes hold.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Boxes {
    plane: Option<Pick>,
    center: Option<Pick>,
}

impl Boxes {
    pub fn of(cx: &Cx, data: &BladedWheel) -> Boxes {
        Boxes {
            plane: data.plane.as_ref().map(|r| pick_of(cx, r)),
            center: data.center.as_ref().map(|r| pick_of(cx, r)),
        }
    }
}

/// How the number of a row is written.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::commands) enum As {
    Length,
    Angle,
    Number,
}

type Get<T> = fn(&mut T) -> &mut f64;

/// A row that shows and takes one number of `T`.
pub(in crate::commands) struct Row<T: 'static> {
    pub key: &'static str,
    shown: As,
    of: Get<T>,
}

pub(in crate::commands) const fn row<T>(key: &'static str, shown: As, of: Get<T>) -> Row<T> {
    Row { key, shown, of }
}

impl<T: Clone> Row<T> {
    pub fn field(&self, data: &T) -> Field {
        let v = *(self.of)(&mut data.clone());
        Field {
            key: self.key,
            value: match self.shown {
                As::Length => FieldValue::Length(v),
                As::Angle => FieldValue::Angle(v),
                As::Number => FieldValue::Number(v),
            },
        }
    }

    /// Takes `value` when it is of the row's kind.
    pub fn take(&self, data: &mut T, value: FieldValue) -> bool {
        match (self.shown, value) {
            (As::Length, FieldValue::Length(v))
            | (As::Angle, FieldValue::Angle(v))
            | (As::Number, FieldValue::Number(v)) => {
                *(self.of)(data) = v;
                true
            }
            _ => false,
        }
    }
}

use As::{Angle, Length, Number};

/// The rows of the duty: flow and rise of the kind, then speed and diameter.
fn duty_rows(kind: WheelKind) -> [Row<Duty>; 4] {
    let (flow, rise) = match kind {
        WheelKind::RadialCompressor | WheelKind::Diffuser => {
            ("f_bw_mass_flow", "f_bw_pressure_ratio")
        }
        WheelKind::RadialTurbine | WheelKind::AxialTurbine | WheelKind::GuideVanes => {
            ("f_bw_mass_flow", "f_bw_power")
        }
        WheelKind::AxialFan => ("f_bw_volume_flow", "f_bw_pressure_rise"),
        WheelKind::Pump => ("f_bw_volume_flow", "f_bw_head"),
    };
    [
        row(flow, Number, |d| &mut d.flow),
        row(rise, Number, |d| &mut d.rise),
        row("f_bw_speed", Number, |d| &mut d.speed),
        row("f_bw_diameter", Length, |d| &mut d.diameter),
    ]
}

/// The state of the fluid.
fn fluid_rows(kind: WheelKind) -> Vec<Row<Duty>> {
    match kind {
        WheelKind::AxialFan => vec![row("f_bw_density", Number, |d| &mut d.density)],
        WheelKind::Pump => vec![
            row("f_bw_density", Number, |d| &mut d.density),
            row("f_bw_suction", Number, |d| &mut d.suction),
        ],
        _ => vec![
            row("f_bw_temperature", Number, |d| &mut d.temperature),
            row("f_bw_pressure", Number, |d| &mut d.pressure),
        ],
    }
}

/// The main dimensions, before the blade number and after it.
fn main_rows(kind: WheelKind) -> [Vec<Row<WheelSpec>>; 2] {
    if kind == WheelKind::Diffuser {
        let sizes = vec![
            row("f_bw_vanes_inner", Length, |s: &mut WheelSpec| {
                &mut s.front_tip
            }),
            row("f_bw_vanes_outer", Length, |s| &mut s.back_tip),
            row("f_bw_plate_inner", Length, |s| &mut s.front_hub),
            row("f_bw_plate_outer", Length, |s| &mut s.back_hub),
            row("f_bw_vanes_height", Length, |s| &mut s.width),
            row("f_bw_plate", Length, |s| &mut s.disc),
        ];
        let fillet = row("f_bw_fillet", Length, |s: &mut WheelSpec| &mut s.fillet);
        return [sizes, vec![fillet]];
    }
    let mut sizes = vec![
        row("f_bw_front_hub", Length, |s: &mut WheelSpec| {
            &mut s.front_hub
        }),
        row("f_bw_front_tip", Length, |s| &mut s.front_tip),
    ];
    if kind.radial() {
        sizes.extend([
            row("f_bw_back_tip", Length, |s: &mut WheelSpec| &mut s.back_tip),
            row("f_bw_width", Length, |s| &mut s.width),
        ]);
    } else {
        sizes.extend([
            row("f_bw_back_hub", Length, |s: &mut WheelSpec| &mut s.back_hub),
            row("f_bw_back_tip", Length, |s| &mut s.back_tip),
        ]);
    }
    sizes.push(row("f_bw_length", Length, |s| &mut s.length));
    let body = vec![
        row("f_bw_fillet", Length, |s: &mut WheelSpec| &mut s.fillet),
        row("f_bw_bore", Length, |s| &mut s.bore),
    ];
    [sizes, body]
}

/// The refinements that are numbers.
fn more_rows(kind: WheelKind) -> Vec<Row<WheelSpec>> {
    let mut rows = vec![
        row("f_bw_front_angle_hub", Angle, |s: &mut WheelSpec| {
            &mut s.front_angles[0]
        }),
        row("f_bw_front_angle_mean", Angle, |s| &mut s.front_angles[1]),
        row("f_bw_front_angle_tip", Angle, |s| &mut s.front_angles[2]),
        row("f_bw_back_angle_hub", Angle, |s| &mut s.back_angles[0]),
        row("f_bw_back_angle_mean", Angle, |s| &mut s.back_angles[1]),
        row("f_bw_back_angle_tip", Angle, |s| &mut s.back_angles[2]),
    ];
    if kind == WheelKind::Diffuser {
        // The plate is among the main dimensions; the vanes have no chord
        // of their own.
    } else if kind.radial() {
        rows.extend([
            row("f_bw_disc", Length, |s: &mut WheelSpec| &mut s.disc),
            row("f_bw_boss", Length, |s| &mut s.boss),
        ]);
    } else {
        rows.extend([
            row("f_bw_chord_hub", Length, |s: &mut WheelSpec| {
                &mut s.chords[0]
            }),
            row("f_bw_chord_tip", Length, |s| &mut s.chords[1]),
        ]);
    }
    rows.extend([
        row("f_bw_thickness_hub", Length, |s: &mut WheelSpec| {
            &mut s.thickness[0]
        }),
        row("f_bw_thickness_tip", Length, |s| &mut s.thickness[1]),
        row("f_bw_leading", Number, |s| &mut s.edges[0]),
        row("f_bw_trailing", Number, |s| &mut s.edges[1]),
        row("f_bw_thickest_at", Number, |s| &mut s.thickest_at),
        row("f_bw_nose", Number, |s| &mut s.nose),
        row("f_bw_stacking", Number, |s| &mut s.stacking),
        row("f_bw_lean", Angle, |s| &mut s.lean),
        row("f_bw_loading", Number, |s| &mut s.loading),
        row(CLEARANCE, Length, |s| &mut s.clearance),
        row("f_bw_ring", Length, |s| &mut s.ring),
    ]);
    rows
}

const START: Row<WheelSpec> = row("f_bw_splitter_start", Number, |s| &mut s.splitters);

pub(in crate::commands) fn choice(
    key: &'static str,
    options: &'static [&'static str],
    selected: Option<usize>,
) -> Field {
    Field {
        key,
        value: FieldValue::Choice {
            options,
            selected: selected.unwrap_or(0),
        },
    }
}

pub(in crate::commands) fn flag(key: &'static str, on: bool) -> Field {
    Field {
        key,
        value: FieldValue::Bool(on),
    }
}

impl BladedWheelCommand {
    pub(super) fn rows(&self) -> Vec<Field> {
        // The dimensions of another wheel: nothing to size or type here.
        let own = self.data.of.is_none();
        let mut rows = vec![self.slot(PLANE, self.boxes.plane, Active::Plane)];
        if own {
            rows.extend(self.main());
        }
        rows.extend(crate::commands::feature::note_row(NOTE, self.failure()));
        rows.push(more_heading());
        rows.extend(self.placing());
        if own {
            rows.extend(self.refinements());
        }
        rows
    }

    fn main(&self) -> Vec<Field> {
        let spec = &self.data.spec;
        let kind = spec.kind;
        let at = WheelKind::ALL.iter().position(|k| *k == kind);
        let mut rows = vec![choice(KIND, KINDS, at)];
        let filled = self.drives.map(Pick::Feature);
        match kind {
            WheelKind::AxialTurbine | WheelKind::GuideVanes | WheelKind::RadialTurbine => {
                if self.before.is_none() {
                    rows.push(self.slot(DRIVES, filled, Active::Drives));
                }
                if kind == WheelKind::GuideVanes {
                    let after = filled.filter(|_| self.before.is_some());
                    rows.push(self.slot(AFTER, after, Active::After));
                }
            }
            WheelKind::Diffuser => rows.push(self.slot(BEHIND, filled, Active::Drives)),
            _ => {}
        }
        if self.before.is_none() {
            rows.extend(duty_rows(kind).iter().map(|r| r.field(&self.duty)));
        }
        rows.push(Field {
            key: SIZE,
            value: FieldValue::Button { enabled: true },
        });
        if let Some(sized) = &self.sized {
            if let Ok(s) = sized {
                rows.extend(report::figures(s).into_iter().take(report::SHOWN));
            }
            if sized.as_ref().map_or(true, |s| !s.warnings.is_empty()) {
                rows.push(Field {
                    key: WARNINGS,
                    value: FieldValue::Text,
                });
            }
        }
        let [sizes, body] = main_rows(kind);
        rows.extend(sizes.iter().map(|r| r.field(spec)));
        rows.push(Field {
            key: BLADES,
            value: FieldValue::Integer {
                value: i64::from(spec.blades),
                min: 3,
                max: 200,
            },
        });
        if kind != WheelKind::Diffuser {
            rows.push(flag(SPLITTERS, spec.splitters > 0.0));
        }
        rows.extend(body.iter().map(|r| r.field(spec)));
        rows
    }

    fn slot(&self, key: &'static str, filled: Option<Pick>, active: Active) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled,
                active: self.active == active,
            },
        }
    }

    /// What is made of the wheel, and where.
    fn placing(&self) -> Vec<Field> {
        let at = WheelResult::ALL.iter().position(|r| *r == self.data.result);
        let mut rows = vec![
            choice(RESULT, RESULTS, at),
            self.slot(OF, self.data.of.map(Pick::Feature), Active::Of),
            self.slot(CENTER, self.boxes.center, Active::Center),
            flag(REVERSED, self.data.reversed),
        ];
        if self.data.result == WheelResult::Casing {
            rows.insert(
                1,
                Field {
                    key: WALL,
                    value: FieldValue::Length(self.data.wall),
                },
            );
        }
        rows
    }

    fn refinements(&self) -> Vec<Field> {
        let spec = &self.data.spec;
        let mut rows = vec![flag(CLOCKWISE, spec.clockwise)];
        if self.before.is_none() {
            rows.extend(fluid_rows(spec.kind).iter().map(|r| r.field(&self.duty)));
        }
        if let Some(Ok(s)) = &self.sized {
            rows.extend(report::figures(s).into_iter().skip(report::SHOWN));
        }
        if spec.splitters > 0.0 {
            rows.push(START.field(spec));
        }
        let at = FIBRE_KINDS.iter().position(|f| *f == spec.fibres);
        rows.push(choice(FIBRES, FIBRE_NAMES, at));
        rows.extend(self.section_rows());
        // A ring takes the tips: no gap is left. The running state gives it.
        let typed = spec.ring <= 0.0 && self.data.running.is_none();
        rows.extend(
            more_rows(spec.kind)
                .iter()
                .filter(|r| r.key != CLEARANCE || typed)
                .filter(|r| super::section::counts(spec, r.key))
                .map(|r| r.field(spec)),
        );
        rows.extend(self.running_rows());
        rows.extend(self.shape_rows());
        rows.extend(self.check_rows());
        rows
    }

    pub(super) fn set_row(&mut self, key: &str, value: FieldValue) {
        let taken = self.set_running(key, &value)
            || self.set_shape(key, &value)
            || self.set_section(key, &value)
            || self.set_checks(key, &value);
        if taken {
            return;
        }
        let kind = self.data.spec.kind;
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                if let Some(&k) = WheelKind::ALL.get(selected) {
                    self.choose(k);
                }
            }
            (RESULT, FieldValue::Choice { selected, .. }) => {
                if let Some(&r) = WheelResult::ALL.get(selected) {
                    self.data.result = r;
                }
            }
            (FIBRES, FieldValue::Choice { selected, .. }) => {
                if let Some(&f) = FIBRE_KINDS.get(selected) {
                    self.data.spec.fibres = f;
                }
            }
            (BLADES, FieldValue::Integer { value, .. }) => {
                self.data.spec.blades = value.clamp(3, 200) as u32;
            }
            (SPLITTERS, FieldValue::Bool(on)) => {
                self.data.spec.splitters = if on { SPLITTER_START } else { 0.0 };
            }
            (CLOCKWISE, FieldValue::Bool(on)) => self.data.spec.clockwise = on,
            (REVERSED, FieldValue::Bool(on)) => self.data.reversed = on,
            (WALL, FieldValue::Length(v)) => self.data.wall = v,
            (
                OF | DRIVES | BEHIND | AFTER | PLANE | CENTER,
                FieldValue::Slot { filled, active },
            ) => {
                self.set_box(key, filled.is_none(), active);
            }
            _ => {
                let duty = duty_rows(kind).into_iter().chain(fluid_rows(kind));
                if let Some(r) = duty.into_iter().find(|r| r.key == key) {
                    r.take(&mut self.duty, value);
                    return;
                }
                let [sizes, body] = main_rows(kind);
                let mut all = sizes.into_iter().chain(body).chain(more_rows(kind));
                let found = all
                    .find(|r| r.key == key)
                    .or((key == START.key).then_some(START));
                if let Some(r) = found {
                    r.take(&mut self.data.spec, value);
                }
            }
        }
    }

    fn set_box(&mut self, key: &str, empty: bool, active: bool) {
        let (which, slot) = match key {
            PLANE => (Active::Plane, Some(&mut self.data.plane)),
            CENTER => (Active::Center, Some(&mut self.data.center)),
            DRIVES | BEHIND => (Active::Drives, None),
            AFTER => (Active::After, None),
            _ => (Active::Of, None),
        };
        if empty {
            match which {
                Active::Plane => self.boxes.plane = None,
                Active::Center => self.boxes.center = None,
                _ => {}
            }
            match slot {
                Some(slot) => *slot = None,
                None if which == Active::After => {
                    self.drives = None;
                    self.before = None;
                }
                None if which == Active::Drives => {
                    self.drives = None;
                    self.compressor = None;
                }
                None => self.data.of = None,
            }
        }
        if active {
            self.active = which;
        }
    }
}
