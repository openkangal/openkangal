// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simulation with Commands (docs/design/kinematics.md "Simulation"): a
//! slider for each command, or one for the time their laws run in, moves
//! the mechanism, by hand, in steps or played.
//!
//! As Explode, the placements of the document move while the dialog is
//! open, inside one undo step taken when it starts. Closing it rolls that
//! step back, so the parts are where they were; Keep Position makes the
//! position the product's own, an undo step of its own.

use super::super::absent_rows::{AbsentRows, ABSENT};
use super::super::kept_rows;
use super::{joint_in_use, mechanism_in_use, motion_text};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::clash::{clashes_after, DEFAULT_SAG};
use crate::command::SelItem;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, Unit};
use crate::i18n::{tr, Lang};
use crate::kinematics::analysis::analyse;
use crate::kinematics::analysis::part_name;
use crate::kinematics::command_law::Laws;
use crate::kinematics::drive::Clashes;
use crate::kinematics::drive::Reached;
use crate::kinematics::machine::Machine;
use crate::kinematics::VALUE_ROW;
use crate::kinematics::{keep, MechanismId, Motion};
use crate::product::{view_id, ComponentId, Product};
use crate::units::Quantity;

/// How Play goes on at the end of the range.
const WAYS: &[&str] = &["kin_play_once", "kin_play_again", "kin_play_to_and_fro"];
const AGAIN: usize = 1;
const TO_AND_FRO: usize = 2;

/// The rows the next simulation starts with.
const KEPT: &[&str] = &[
    "f_kin_way",
    "f_kin_seconds",
    "f_kin_steps",
    "f_kin_clash",
    "f_kin_clash_show",
];

/// The laws are followed in at least so many pieces over the whole time.
const PIECES: f64 = 200.0;

/// Two parts that run into each other.
type Hit = (ComponentId, ComponentId);

/// What the slider stands for: a command, or the time of the laws.
#[derive(Clone, Copy)]
struct Slide {
    value: f64,
    lower: f64,
    upper: f64,
    unit: Unit,
}

#[derive(Default)]
pub struct Simulation {
    mechanism: MechanismId,
    /// The product before the motion and the mechanism then.
    start: Option<(Product, Machine)>,
    machine: Option<Machine>,
    /// The undo depth before the command's step.
    base: Option<usize>,
    /// The command the slider moves (the one after the last: the time of
    /// the laws), and the names of their joints.
    chosen: usize,
    names: Vec<String>,
    rows: Vec<ListRow>,
    laws: Option<Laws>,
    /// The time the laws are at, seconds.
    time: f64,
    /// The parts of its range a command goes in one press of a step.
    steps: i64,
    /// How long the whole range takes when played.
    seconds: f64,
    playing: bool,
    /// The row of [`WAYS`] chosen, and whether it is on the way back.
    way: usize,
    back: bool,
    /// Why it stopped before the value asked for, in words.
    stopped: Option<String>,
    /// It stops before two parts run into each other that did not when the
    /// dialog opened (`touching`).
    clash: bool,
    /// What the clash check cannot see.
    absent: AbsentRows,
    touching: Vec<Hit>,
    /// The two it stopped before.
    hit: Option<Hit>,
    /// The parts that run into each other are shown on the way (`crossing`).
    shown: bool,
    crossing: Vec<Hit>,
    /// The parts are where Keep Position has kept them.
    kept: bool,
}

impl Simulation {
    pub fn new() -> Self {
        Simulation {
            steps: 36,
            seconds: 6.0,
            ..Default::default()
        }
    }

    fn slide(&self) -> Option<Slide> {
        let commands = &self.machine.as_ref()?.commands;
        if self.laws.is_some() && self.chosen == commands.len() {
            return Some(Slide {
                value: self.time,
                lower: 0.0,
                upper: self.seconds,
                unit: Unit::Of(Quantity::Time),
            });
        }
        let c = commands.get(self.chosen)?;
        Some(Slide {
            value: c.value,
            lower: c.lower,
            upper: c.upper,
            unit: match c.motion {
                Motion::Angle => Unit::Angle,
                Motion::Length => Unit::Length,
            },
        })
    }

    /// Writes where the machine has the parts into the product.
    fn show(&mut self, cx: &mut Cx) {
        let (Some((start, _)), Some(machine)) = (&self.start, &self.machine) else {
            return;
        };
        let mut p = start.clone();
        self.crossing.clear();
        if let Some(built) = AsBuilt::of(cx) {
            if self.shown {
                self.crossing = Self::hits(start, &built, machine);
            }
            keep::place(&mut p, &built, self.mechanism, machine);
        }
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
        refresh(cx);
        self.rows = machine
            .commands
            .iter()
            .zip(&self.names)
            .map(|(c, name)| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{name}: {}", motion_text(cx, c.motion, c.value))),
            })
            .collect();
        if self.laws.is_some() {
            let t = cx.options.reading_format().text(Quantity::Time, self.time);
            self.rows.push(ListRow {
                key: "kin_laws",
                items: Vec::new(),
                text: Some(t),
            });
        }
    }

    /// The pairs of parts that run into each other where `machine` has them.
    fn hits(p: &Product, built: &AsBuilt, machine: &Machine) -> Vec<Hit> {
        clashes_after(p, built, &machine.placements(), DEFAULT_SAG)
    }

    /// Takes the slider to `to`: the command chosen, or the laws through
    /// the times between.
    fn advance(&mut self, cx: &Cx, to: f64) -> Result<Reached, String> {
        let (Some(machine), Some((start, _))) = (&mut self.machine, &self.start) else {
            return Ok(Reached::Target);
        };
        let built = AsBuilt::of(cx).filter(|_| self.clash);
        let (touching, hit) = (&self.touching, &mut self.hit);
        *hit = None;
        let mut look = |m: &Machine| {
            let Some(built) = &built else { return false };
            let hits = Self::hits(start, built, m);
            let new = hits.into_iter().find(|h| !touching.contains(h));
            *hit = new.or(*hit);
            new.is_some()
        };
        let mut clashes = self.clash.then_some(&mut look as Clashes);
        let laws = self.laws.as_ref();
        let Some(laws) = laws.filter(|_| self.chosen == machine.commands.len()) else {
            return Ok(machine.drive(self.chosen, to, clashes));
        };
        let (from, to) = (self.time, to.clamp(0.0, self.seconds));
        let pieces = ((to - from).abs() / self.seconds * PIECES).ceil().max(1.0);
        for k in 1..=pieces as usize {
            let t = from + (to - from) * k as f64 / pieces;
            let targets = laws.at(t).map_err(|e| e.text(Lang::En))?;
            let clashes = clashes.as_mut().map(|c| &mut **c as Clashes);
            let reached = machine.drive_all(&targets, clashes);
            if reached != Reached::Target {
                return Ok(reached);
            }
            self.time = t;
        }
        Ok(Reached::Target)
    }

    /// Why it stopped, in words.
    fn reason(&self, cx: &Cx, reached: Reached) -> Option<String> {
        let say = |key| tr(Lang::En, key);
        let p = cx.doc.product()?;
        match reached {
            Reached::Target => None,
            Reached::Stuck => Some(say("kin_stuck").to_owned()),
            Reached::Limit(id) => {
                let joint = p.mechanism(self.mechanism)?.joint(id)?;
                Some(say("kin_at_limit").replacen("{}", &joint.name, 1))
            }
            Reached::Clash => {
                let (a, b) = self.hit?;
                let built = AsBuilt::of(cx)?;
                let text = say("kin_at_clash").replacen("{}", &part_name(p, &built, a), 1);
                Some(text.replacen("{}", &part_name(p, &built, b), 1))
            }
        }
    }

    fn drive(&mut self, cx: &mut Cx, to: f64) {
        self.kept = false;
        self.stopped = match self.advance(cx, to) {
            Ok(reached) => self.reason(cx, reached),
            Err(why) => Some(why),
        };
        let Some(c) = self.slide() else {
            return;
        };
        if self.way == TO_AND_FRO {
            self.back = if self.back {
                c.value > c.lower
            } else {
                c.value >= c.upper
            };
        }
        let done = self.way == 0 && c.value >= c.upper;
        self.playing &= self.stopped.is_none() && !done;
        self.show(cx);
    }

    /// Which parts run into each other already where the dialog opened: a
    /// stop there would let nothing move.
    fn note_touching(&mut self, cx: &Cx) {
        if let (Some((p, machine)), Some(built)) = (&self.start, AsBuilt::of(cx)) {
            if self.clash {
                self.touching = Self::hits(p, &built, machine);
            }
        }
    }

    /// Takes an undo step the motion changes the product in.
    fn hold(&mut self, cx: &mut Cx) {
        self.base = Some(cx.doc.undo_depth());
        cx.doc.checkpoint();
    }
}

impl Command for Simulation {
    fn id(&self) -> &'static str {
        "kin_simulation"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_simulation"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.mechanism = mechanism_in_use(cx).ok_or("err_kin_no_mechanism")?;
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let m = p.mechanism(self.mechanism).ok_or("err_kin_no_mechanism")?;
        let machine = Machine::new(p, &built, m);
        if !analyse(p, &built, m, &machine).can_simulate() {
            return Err("err_kin_not_ready");
        }
        self.laws = Laws::of(&cx.doc, m).map_err(|_| "err_kin_law")?;
        let name = |id| m.joint(id).map_or_else(String::new, |j| j.name.clone());
        self.names = machine.commands.iter().map(|c| name(c.joint)).collect();
        let at = joint_in_use(cx, m);
        self.chosen = machine
            .commands
            .iter()
            .position(|c| Some(c.joint) == at)
            .unwrap_or(if self.laws.is_some() {
                machine.commands.len()
            } else {
                0
            });
        self.chosen = machine.leader(self.chosen);
        self.start = Some((p.clone(), machine.clone()));
        self.machine = Some(machine);
        kept_rows::recall(cx, self, KEPT);
        // A table says itself how long it is.
        if let Some(lasts) = self.laws.as_ref().and_then(Laws::lasts) {
            self.seconds = lasts.clamp(0.1, 3600.0);
        }
        self.absent = AbsentRows::of(cx, &[]);
        self.note_touching(cx);
        self.hold(cx);
        self.show(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let button = |key, enabled| field(key, FieldValue::Button { enabled });
        let Some(c) = self.slide() else {
            return Vec::new();
        };
        let mut out = vec![
            field(
                "f_kin_commands",
                FieldValue::List {
                    rows: self.rows.len(),
                    selected: Some(self.chosen),
                },
            ),
            field(
                VALUE_ROW,
                FieldValue::Slider {
                    value: c.value,
                    min: c.lower,
                    max: c.upper,
                    unit: c.unit,
                },
            ),
        ];
        if self.stopped.is_some() {
            out.push(field("f_kin_state", FieldValue::Text));
        } else if self.kept {
            out.push(field("f_kin_state", FieldValue::Info("kin_kept")));
        } else if !self.crossing.is_empty() {
            out.push(field("f_kin_state", FieldValue::Text));
        }
        out.extend([
            if self.playing {
                button("f_kin_pause", true)
            } else {
                button("f_kin_play", true)
            },
            field("f_kin_clash", FieldValue::Bool(self.clash)),
            field("f_kin_clash_show", FieldValue::Bool(self.shown)),
        ]);
        // What the clash check cannot see while it runs.
        out.extend(self.absent.field().filter(|_| self.clash || self.shown));
        out.extend([
            field("f_kin_seconds", FieldValue::Number(self.seconds)),
            field(
                "f_kin_way",
                FieldValue::Choice {
                    options: WAYS,
                    selected: self.way,
                },
            ),
            button("f_kin_back", c.value > c.lower),
            button("f_kin_forward", c.value < c.upper),
            field(
                "f_kin_steps",
                FieldValue::Integer {
                    value: self.steps,
                    min: 1,
                    max: 1000,
                },
            ),
            button("f_kin_reset", true),
            button("f_kin_keep", true),
        ]);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == ABSENT {
            return self.absent.rows();
        }
        self.rows.clone()
    }

    fn text(&self, _key: &str, lang: Lang) -> String {
        if let Some(why) = &self.stopped {
            return why.clone();
        }
        let pairs = self.crossing.len().to_string();
        tr(lang, "kin_crossing").replacen("{}", &pairs, 1)
    }

    fn held(&self) -> Vec<SelItem> {
        let hits = self.hit.iter().chain(&self.crossing);
        let mut parts: Vec<ComponentId> = hits.flat_map(|(a, b)| [*a, *b]).collect();
        parts.sort_unstable();
        parts.dedup();
        parts
            .into_iter()
            .map(|c| SelItem::Feature(view_id(c, 0)))
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == ABSENT {
            return;
        }
        if let Some(row) = row.filter(|r| *r < self.rows.len()) {
            // One that follows another command goes with that one.
            self.chosen = self.machine.as_ref().map_or(row, |m| m.leader(row));
            self.playing = false;
            self.stopped = None;
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (VALUE_ROW, FieldValue::Slider { value, .. }) if value.is_finite() => {
                self.drive(cx, value);
            }
            ("f_kin_clash", FieldValue::Bool(on)) => {
                self.clash = on;
                self.hit = None;
                self.note_touching(cx);
            }
            ("f_kin_clash_show", FieldValue::Bool(on)) => {
                self.shown = on;
                self.show(cx);
            }
            (_, value) => self.set_field(key, value),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_kin_way", FieldValue::Choice { selected, .. }) => {
                self.way = selected.min(TO_AND_FRO);
                self.back = false;
            }
            ("f_kin_steps", FieldValue::Integer { value, .. }) => {
                self.steps = value.clamp(1, 1000);
            }
            ("f_kin_seconds", FieldValue::Number(v)) if v.is_finite() => {
                self.seconds = v.clamp(0.1, 3600.0);
                self.time = self.time.min(self.seconds);
            }
            // Asked for before the dialog opened (a row kept).
            ("f_kin_clash", FieldValue::Bool(on)) => self.clash = on,
            ("f_kin_clash_show", FieldValue::Bool(on)) => self.shown = on,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some(c) = self.slide() else {
            return Ok(Flow::Continue);
        };
        let step = (c.upper - c.lower) / self.steps as f64;
        match key {
            "f_kin_play" => {
                // From the start again once it has reached the end.
                self.back = self.way == TO_AND_FRO && c.value >= c.upper;
                if c.value >= c.upper && !self.back {
                    self.drive(cx, c.lower);
                }
                self.stopped = None;
                self.playing = true;
            }
            "f_kin_pause" => self.playing = false,
            "f_kin_back" => {
                self.playing = false;
                self.drive(cx, c.value - step);
            }
            "f_kin_forward" => {
                self.playing = false;
                self.drive(cx, c.value + step);
            }
            "f_kin_reset" => {
                self.playing = false;
                self.stopped = None;
                self.hit = None;
                self.time = 0.0;
                self.machine = self.start.as_ref().map(|(_, m)| m.clone());
                self.show(cx);
            }
            "f_kin_keep" => {
                self.playing = false;
                let (Some(machine), Some(mut p)) = (&self.machine, cx.doc.product().cloned())
                else {
                    return Ok(Flow::Continue);
                };
                if let Some(built) = AsBuilt::of(cx) {
                    keep::keep(&mut p, &built, self.mechanism, machine);
                }
                self.start = Some((p.clone(), machine.clone()));
                if let Some(now) = cx.doc.product_mut() {
                    *now = p;
                }
                // What was moved so far is an undo step; the motion goes
                // on in the next.
                self.hold(cx);
                self.show(cx);
                self.kept = true;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        let c = self.slide().filter(|_| self.playing)?;
        let (min, max) = (c.lower, c.upper);
        let far = (max - min) * seconds / self.seconds;
        let value = if self.back {
            (c.value - far).max(min)
        } else if self.way == AGAIN && c.value >= max {
            min
        } else {
            (c.value + far).min(max)
        };
        Some((
            VALUE_ROW,
            FieldValue::Slider {
                value,
                min,
                max,
                unit: c.unit,
            },
        ))
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        match self.base.take() {
            Some(b) => {
                cx.doc.roll_back_to(b);
                refresh(cx);
                true
            }
            None => false,
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        self.cancel(cx);
        Ok(Flow::Finish)
    }
}
