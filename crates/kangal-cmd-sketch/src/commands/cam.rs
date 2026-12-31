// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cam from a Lift: the outline of a cam from a table of the lift of its
//! follower over the angle of the cam (docs/design/sketch-options.md, "Cam from
//! a lift"). The table stays in a feature the curve follows, or is given up.

use super::formula_curve::add_held;
use crate::command::{number_text, Command, Cx, Field, FieldValue, Flow, Request, Sheet};
use crate::doc::{FeatureId, FeatureKind};
use crate::formula_curve::{through, NoCurve};
use crate::geom2;
use crate::i18n::{tr, Lang};
use crate::kinematics::time_table::Between;
use crate::sketch::SketchEntity;
use crate::table_curve::{table_curve, CamLift, CamMade, TableCurve};
use crate::units::{NumberFormat, Quantity};
use glam::DVec2;
use kangal_cmd_base::commands::feature::commit;
use kangal_cmd_base::commands::pair_table::{self, Pairs};
use kangal_cmd_base::commands::table_curve::into_sketch;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::f64::consts::TAU;

const TABLE: &str = "f_cam_table";
const ADD: &str = "f_cam_add";
const REMOVE: &str = "f_cam_remove";
const WAY: &str = "f_cam_way";
const BASE: &str = "f_cam_base";
const FOLLOWER: &str = "f_cam_follower";
const ROLLER: &str = "f_cam_roller";
const BESIDE: &str = "f_cam_beside";
const OTHER_WAY: &str = "f_cam_other_way";
const H: &str = "f_cam_h";
const V: &str = "f_cam_v";
const ANGLE: &str = "f_cam_angle";
const TOLERANCE: &str = "f_cam_tolerance";
const KEPT: &str = "f_cam_kept";
const RIGID: &str = "f_cam_rigid";
const NOTE: &str = "f_cam_note";
/// What the feature is called in the tree.
const NAME: &str = "Cam";

const FOLLOWERS: &[&str] = &["cam_roller", "cam_flat"];
const PAIRS: Pairs = Pairs {
    quantities: [Quantity::Angle, Quantity::Length],
    heads: ["cam_col_angle", "cam_col_lift"],
};
/// A push that leans more than this is told: the follower may bind.
const LEANS: f64 = 30.0;

/// The outline as the sketch would draw it, and what is to be said of it.
struct Made {
    curve: SketchEntity,
    cam: CamMade,
}

pub struct Cam {
    /// The feature that is edited.
    editing: Option<FeatureId>,
    /// Its place and all else it holds beside the cam.
    data: TableCurve,
    lift: CamLift,
    row: Option<usize>,
    /// The size of the roller, also while a plate is chosen.
    roller: f64,
    /// The table stays with the curve, which follows it.
    kept: bool,
    tolerance: f64,
    rigid: bool,
    format: NumberFormat,
    lang: Lang,
    made: Result<Made, NoCurve>,
    preview: Option<Mesh>,
}

impl Default for Cam {
    fn default() -> Self {
        // Up in a third of a turn, held, and back in a third.
        let rows = [[0.0, 0.0], [120.0, 10.0], [180.0, 10.0], [300.0, 0.0]];
        let roller = 8.0;
        Cam::of(CamLift {
            rows: rows.map(|[a, s]: [f64; 2]| [a.to_radians(), s]).to_vec(),
            between: Between::Rest,
            base: 30.0,
            roller: Some(roller),
            beside: 0.0,
            clockwise: false,
        })
    }
}

fn no(why: &'static str) -> NoCurve {
    NoCurve { why, at: None }
}

impl Cam {
    fn of(lift: CamLift) -> Cam {
        let mut cam = Cam {
            editing: None,
            data: TableCurve {
                columns: [1, 2, 0],
                closed: true,
                ..TableCurve::default()
            },
            row: None,
            roller: lift.roller.unwrap_or(8.0),
            lift,
            kept: true,
            tolerance: 1e-3,
            rigid: true,
            format: NumberFormat::default(),
            lang: Lang::default(),
            made: Err(no("err_cam_table")),
            preview: None,
        };
        cam.made = cam.outline();
        cam
    }

    /// On the cam that feature `id` keeps; `None` when it keeps none.
    pub fn edit(id: FeatureId, data: &TableCurve) -> Option<Cam> {
        Some(Cam {
            editing: Some(id),
            data: data.clone(),
            ..Cam::of(data.cam.clone()?)
        })
    }

    /// The feature as the rows have it.
    fn feature(&self) -> TableCurve {
        TableCurve {
            cam: Some(self.lift.clone()),
            ..self.data.clone()
        }
    }

    /// The outline about the origin, its follower along V.
    fn outline(&self) -> Result<Made, NoCurve> {
        let cam = self.lift.made().map_err(no)?;
        let point = |angle: f64| Some(DVec2::from_array(cam.at(angle)));
        Ok(Made {
            curve: through(point, [0.0, TAU], self.tolerance)?,
            cam,
        })
    }

    fn placed(&self, curve: &SketchEntity) -> SketchEntity {
        let turn = DVec2::from_angle(self.data.angle);
        let [x, y, _] = self.data.at;
        geom2::map_curve(curve, |p| DVec2::new(x, y) + turn.rotate(p), false)
    }

    fn note(&self, lang: Lang) -> String {
        let made = match &self.made {
            Ok(made) => made,
            Err(no) => return tr(lang, no.why).to_owned(),
        };
        let mm = |key: &str, v: f64| {
            tr(lang, key).replacen("{}", &self.format.result(Quantity::Length, v), 1)
        };
        let cam = &made.cam;
        let mut out = vec![mm("cam_sharpest", cam.shape.sharpest)];
        if self.lift.roller.is_none() {
            out.push(mm("cam_reach", cam.reach()));
        } else {
            let degrees = cam.shape.leans.abs().to_degrees();
            let leans = number_text(degrees, 1);
            out.push(tr(lang, "cam_leans").replacen("{}", &leans, 1));
            if degrees > LEANS {
                out.push(tr(lang, "cam_binds").to_owned());
            }
        }
        if cam.beyond > 0.0 {
            out.push(mm("cam_beyond", cam.beyond));
        }
        out.join(" ")
    }
}

impl Command for Cam {
    fn id(&self) -> &'static str {
        "sketch_cam"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sketch_cam"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: self.editing.is_none(),
            dialog: true,
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        self.lang = cx.options.language;
        // A feature edited is seen where it lies.
        self.preview = None;
        if let Some(id) = self.editing.filter(|_| self.made.is_ok()) {
            let body = |f: FeatureId| cx.build.body(cx.build.home(f));
            let made = table_curve(&cx.doc, &cx.build, &self.feature(), id, &body);
            self.preview = made.ok().map(|(b, _)| preview_mesh(&b.solid));
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.preview.clone()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |enabled| FieldValue::Button { enabled };
        let points = &self.lift.rows;
        let flat = self.lift.roller.is_none();
        let options = Between::LABELS;
        let selected = self.lift.between.index();
        let mut out = vec![
            row(TABLE, pair_table::field(points, self.row)),
            row(ADD, button(true)),
            row(REMOVE, button(!points.is_empty())),
            row(WAY, FieldValue::Choice { options, selected }),
            row(BASE, FieldValue::Length(self.lift.base)),
            row(
                FOLLOWER,
                FieldValue::Choice {
                    options: FOLLOWERS,
                    selected: usize::from(flat),
                },
            ),
        ];
        if !flat {
            out.push(row(ROLLER, FieldValue::Length(self.roller)));
            out.push(row(BESIDE, FieldValue::Length(self.lift.beside)));
        }
        out.extend([
            row(OTHER_WAY, FieldValue::Bool(self.lift.clockwise)),
            row(H, FieldValue::Length(self.data.at[0])),
            row(V, FieldValue::Length(self.data.at[1])),
            row(ANGLE, FieldValue::Angle(self.data.angle)),
        ]);
        if self.editing.is_none() {
            out.push(row(KEPT, FieldValue::Bool(self.kept)));
        }
        if !self.kept {
            out.push(row(TOLERANCE, FieldValue::Length(self.tolerance)));
            out.push(row(RIGID, FieldValue::Bool(self.rigid)));
        }
        out.push(row(NOTE, FieldValue::Text));
        out
    }

    fn sheet(&self, _key: &str) -> Sheet {
        PAIRS.sheet(&self.lift.rows, &self.format, self.lang)
    }

    fn takes_number(&self, _key: &str, cell: Option<(usize, usize)>) -> bool {
        cell.is_some()
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        at: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.row = PAIRS.type_in(&mut self.lift.rows, at, text, &self.format)?;
        self.made = self.outline();
        Ok(())
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == TABLE {
            self.row = row;
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            TABLE => PAIRS.lines(&self.lift.rows, &self.format),
            NOTE => self.note(lang),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == TABLE {
            self.lift.rows = PAIRS.read(text, &self.format)?;
            self.row = None;
            self.made = self.outline();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (WAY, FieldValue::Choice { selected, .. }) => {
                self.lift.between = Between::ALL[selected.min(Between::ALL.len() - 1)];
            }
            (BASE, FieldValue::Length(v)) if v.is_finite() => self.lift.base = v,
            (FOLLOWER, FieldValue::Choice { selected, .. }) => {
                self.lift.roller = (selected != 1).then_some(self.roller);
            }
            (ROLLER, FieldValue::Length(v)) if v.is_finite() => {
                self.roller = v;
                self.lift.roller = self.lift.roller.map(|_| v);
            }
            (BESIDE, FieldValue::Length(v)) if v.is_finite() => self.lift.beside = v,
            (OTHER_WAY, FieldValue::Bool(on)) => self.lift.clockwise = on,
            (H, FieldValue::Length(v)) if v.is_finite() => self.data.at[0] = v,
            (V, FieldValue::Length(v)) if v.is_finite() => self.data.at[1] = v,
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => self.data.angle = v,
            (TOLERANCE, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.tolerance = v,
            (KEPT, FieldValue::Bool(on)) => self.kept = on,
            (RIGID, FieldValue::Bool(on)) => self.rigid = on,
            _ => return,
        }
        if !matches!(key, H | V | ANGLE | KEPT | RIGID) {
            self.made = self.outline();
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD => self.row = Some(pair_table::add(&mut self.lift.rows)),
            REMOVE => {
                pair_table::remove(&mut self.lift.rows, self.row);
                self.row = None;
            }
            _ => return Ok(Flow::Continue),
        }
        self.made = self.outline();
        Ok(Flow::Continue)
    }

    fn point(&mut self, _cx: &mut Cx, p: DVec2) -> Flow {
        (self.data.at[0], self.data.at[1]) = (p.x, p.y);
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let made = self.made.iter().filter(|_| self.editing.is_none());
        made.map(|m| self.placed(&m.curve)).collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let made = self.made.as_ref().map_err(|no| no.why)?;
        let kind = || FeatureKind::TableCurve(Box::new(self.feature()));
        match self.editing {
            Some(_) => {
                commit(cx, self.editing, NAME, kind());
            }
            None if self.kept => into_sketch(cx, &self.feature(), NAME)?,
            None => add_held(cx, self.placed(&made.curve), self.rigid),
        }
        Ok(Flow::Finish)
    }
}
