// SPDX-License-Identifier: AGPL-3.0-or-later
//! Print Plate: bodies of the part with their supports, as many of each as
//! asked, on as few plates of the printer as they need, with a file for each
//! plate (docs/design/additive.md, "The plate").

use super::plate_file::{stl, three_mf, Names};
use super::plate_piece::{bodies, typed_up, Foot, Making, Piece};
use super::plate_rows::{COUNT, UP};
use super::way::{Process, Way};
use super::{kept_rows, subject};
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request, Sheet,
};
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::units::NumberFormat;
use glam::{DVec2, DVec3};
use kangal_make::nest::{least, Ask, Laid, Shape as Flat, Turns};
use kangal_make::printing::plate::{lay, Item, Laying, Sizes};
use kangal_make::printing::ways;
use kangal_make::shop::PrintLimits;
use kangal_make::{Part, Shop};

const PARTS: &str = "f_plate_parts";
const BEST: &str = "f_plate_best";
const WAY: &str = "f_make_way";
const GAP: &str = "f_nest_gap";
const BORDER: &str = "f_nest_border";
const TURNS: &str = "f_nest_turns";
const FOOT: &str = "f_plate_foot";
const LAYER: &str = "f_make_up_layer";
const BRIM: &str = "f_plate_brim";
const RAFT_OUT: &str = "f_plate_raft_out";
const RAFT_LAYERS: &str = "f_plate_raft_layers";
const RAFT_GAP: &str = "f_plate_raft_gap";
const SAID: &str = "f_plate_said";
const PICTURE: &str = "f_plate_picture";
const PLATES: &str = "f_plate_plates";
const SAVE: &str = "f_plate_save";
const SAVE_STL: &str = "f_plate_save_stl";
const SHRINK: &str = "f_plate_shrink";
const SHRINK_UP: &str = "f_plate_shrink_up";
const INWARDS: &str = "f_plate_inwards";
const TRIES: &str = "f_nest_tries";
/// Kept for the next part.
const KEPT: &[&str] = &[
    WAY,
    GAP,
    BORDER,
    TURNS,
    FOOT,
    LAYER,
    BRIM,
    RAFT_OUT,
    RAFT_LAYERS,
    RAFT_GAP,
    SHRINK,
    SHRINK_UP,
    INWARDS,
    TRIES,
];

const TURNED: &[&str] = &["plate_no_turn", "nest_half", "nest_quarter", "nest_eighth"];
const FEET: &[&str] = &["plate_foot_none", "plate_foot_brim", "plate_foot_raft"];
/// The most pieces, tries and layers of a raft.
const MOST: usize = 1000;
const TRIED: i64 = 500;
const LAYERS: i64 = 50;

pub struct Plate {
    pub(super) pieces: Vec<Piece>,
    /// The pieces as they are laid, in the same order.
    pub(super) items: Vec<Item>,
    pub(super) laying: Laying,
    /// The least distance of two parts, and of a part from the edge.
    pub(super) least: [Option<f64>; 2],
    way: usize,
    shop: Shop,
    gap: f64,
    border: f64,
    turns: usize,
    tries: usize,
    making: Making,
    chosen: usize,
    seen: Option<(Ask, f64, Making, Vec<(usize, DVec3)>)>,
    name: String,
    pub(super) lang: Lang,
    pub(super) reading: NumberFormat,
}

impl Default for Plate {
    fn default() -> Plate {
        Plate {
            pieces: Vec::new(),
            items: Vec::new(),
            laying: Laying::default(),
            least: [None; 2],
            way: 0,
            shop: Shop::default(),
            gap: 5.0,
            border: 5.0,
            turns: 2,
            tries: 20,
            making: Making {
                foot: Foot::None,
                layer: 0.2,
                brim: 5.0,
                raft_out: 3.0,
                raft_layers: 3,
                raft_gap: 0.2,
                sizes: Sizes::default(),
            },
            chosen: 0,
            seen: None,
            name: String::new(),
            lang: Lang::default(),
            reading: NumberFormat::default(),
        }
    }
}

impl Plate {
    pub(super) fn limits(&self) -> PrintLimits {
        match Process::Printing.ways()[self.way] {
            Way::Printed(kind) => PrintLimits::of(&self.shop, kind),
            _ => unreachable!("a way of printing"),
        }
    }

    /// What lies on the chosen plate.
    pub(super) fn on_plate(&self) -> impl Iterator<Item = &Laid> {
        let own = self.chosen;
        self.laying.laid.iter().filter(move |l| l.sheet == own)
    }

    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        self.name.clone_from(&cx.doc.state.name);
        let now: Vec<Piece> = bodies(cx).into_iter().map(|s| Piece::of(cx, s)).collect();
        let before = std::mem::take(&mut self.pieces);
        let mut before: Vec<Option<Piece>> = before.into_iter().map(Some).collect();
        for mut piece in now {
            let known = |p: &&mut Option<Piece>| p.as_ref().is_some_and(|p| p.body == piece.body);
            let old = before.iter_mut().find(known).and_then(Option::take);
            self.pieces.push(match old {
                Some(mut old) if old.same(&piece) => {
                    // Names and what is known of the supports may be new.
                    old.name = piece.name;
                    old.supports = piece.supports;
                    old
                }
                Some(old) => {
                    piece.count = old.count;
                    if piece.supports.is_none() {
                        piece.up = old.up;
                    }
                    self.seen = None;
                    piece
                }
                None => {
                    self.seen = None;
                    piece
                }
            });
        }
        self.lay();
    }

    fn lay(&mut self) {
        let limits = self.limits();
        let [x, y, high] = limits.size;
        let ask = Ask {
            sheet: DVec2::new(x, y),
            gap: self.gap,
            border: self.border,
            turns: Turns::ALL[self.turns],
            openings: false,
            tries: self.tries,
        };
        let wanted: Vec<(usize, DVec3)> = self.pieces.iter().map(|p| (p.count, p.up)).collect();
        let now = (ask, high, self.making, wanted);
        if self.seen.as_ref() == Some(&now) {
            return;
        }
        let making = self.making;
        self.pieces.iter_mut().for_each(|p| p.stand_up(&making));
        // What throws no shadow keeps its number and is not laid.
        self.items = (self.pieces.iter())
            .map(|p| match &p.made {
                Some(made) => Item {
                    count: p.count,
                    ..made.item.clone()
                },
                None => Item {
                    shadow: Flat {
                        outer: vec![DVec2::ZERO, DVec2::X, DVec2::Y],
                        holes: Vec::new(),
                        sag: 0.0,
                        hole_sag: 0.0,
                        area: 0.5,
                    },
                    height: 0.0,
                    volume: 0.0,
                    count: 0,
                },
            })
            .collect();
        self.laying = lay(&now.0, high, &self.items);
        let flats: Vec<Flat> = self.items.iter().map(|i| i.shadow.clone()).collect();
        self.least = least(&now.0, &flats, &self.laying.laid);
        self.chosen = self.chosen.min(self.laying.plates.saturating_sub(1));
        // What Cancel cut short is made again next time.
        self.seen = (!kangal_kernel::interrupt::stopped()).then_some(now);
    }

    /// Stands every body without supports on the way 3D Printing finds best.
    fn stand_best(&mut self, cx: &Cx) {
        let limits = self.limits();
        for p in self.pieces.iter_mut().filter(|p| p.supports.is_none()) {
            if !subject::is_solid(cx, p.body) {
                continue;
            }
            let part = Part::new(&p.shape.solid, &p.shape.mesh, &p.shape.index);
            let best = part.and_then(|part| ways(&part, &limits).first().map(|w| w.up));
            p.up = best.unwrap_or(p.up);
        }
    }
}

impl Command for Plate {
    fn id(&self) -> &'static str {
        "make_plate"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_plate"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        self.shop = settings::shop(cx);
        kept_rows::recall(cx, self, KEPT);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.shop = settings::shop(cx);
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let m = &self.making;
        let plates = self.laying.plates;
        let there = FieldValue::Button {
            enabled: plates > 0,
        };
        let free = self.pieces.iter().any(|p| p.supports.is_none());
        let mut out = vec![
            row(
                PARTS,
                FieldValue::Table {
                    rows: self.pieces.len(),
                    selected: None,
                },
            ),
            row(BEST, FieldValue::Button { enabled: free }),
            row(WAY, choice(Process::Printing.names(), self.way)),
            row(GAP, FieldValue::Length(self.gap)),
            row(BORDER, FieldValue::Length(self.border)),
            row(TURNS, choice(TURNED, self.turns)),
            row(FOOT, choice(FEET, m.foot as usize)),
        ];
        match m.foot {
            Foot::None => {}
            Foot::Brim => out.push(row(BRIM, FieldValue::Length(m.brim))),
            Foot::Raft => out.extend([
                row(RAFT_OUT, FieldValue::Length(m.raft_out)),
                row(
                    RAFT_LAYERS,
                    FieldValue::Integer {
                        value: m.raft_layers as i64,
                        min: 1,
                        max: LAYERS,
                    },
                ),
                row(RAFT_GAP, FieldValue::Length(m.raft_gap)),
            ]),
        }
        if m.foot != Foot::None {
            out.push(row(LAYER, FieldValue::Length(m.layer)));
        }
        out.push(row(SAID, FieldValue::Text));
        if plates > 0 {
            out.push(row(PICTURE, FieldValue::Chart));
            let selected = Some(self.chosen);
            let rows = plates;
            out.push(row(PLATES, FieldValue::List { rows, selected }));
        }
        out.push(row(SAVE, there));
        out.push(row(SAVE_STL, there));
        out.push(more_heading());
        let percent = |v: f64| FieldValue::Number(100.0 * v);
        out.push(row(SHRINK, percent(m.sizes.shrink.x)));
        out.push(row(SHRINK_UP, percent(m.sizes.shrink.z)));
        out.push(row(INWARDS, FieldValue::Length(m.sizes.inwards)));
        out.push(row(
            TRIES,
            FieldValue::Integer {
                value: self.tries as i64,
                min: 0,
                max: TRIED,
            },
        ));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    /// Sizes that are not the drawn ones are shown.
    fn refined(&self) -> bool {
        !self.making.sizes.is_none()
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.parts()
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match column {
            COUNT => {
                let count: usize = text.trim().parse().map_err(|_| "err_make_number")?;
                let others: usize = (self.pieces.iter().enumerate())
                    .filter(|(i, _)| *i != row)
                    .map(|(_, p)| p.count)
                    .sum();
                if others.saturating_add(count) > MOST {
                    return Err("err_plate_many");
                }
                self.pieces.get_mut(row).ok_or("err_make_cell")?.count = count;
            }
            UP => {
                let piece = self.pieces.get_mut(row).ok_or("err_make_cell")?;
                if piece.supports.is_some() {
                    return Err("err_plate_held");
                }
                piece.up = typed_up(text).ok_or("err_plate_up")?;
            }
            _ => return Err("err_make_cell"),
        }
        self.read(cx);
        Ok(())
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.plates().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.plates().heads
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (PLATES, Some(row)) = (key, row.filter(|r| *r < self.laying.plates)) {
            self.chosen = row;
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.picture()
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            PARTS => "f_plate_parts_help",
            BEST => "f_plate_best_help",
            WAY => "f_plate_way_help",
            GAP => "f_plate_gap_help",
            FOOT => "f_plate_foot_help",
            RAFT_GAP => "f_plate_raft_gap_help",
            SHRINK | SHRINK_UP => "f_plate_shrink_help",
            INWARDS => "f_plate_inwards_help",
            TRIES => "f_nest_tries_help",
            SAVE => "f_plate_save_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let m = &mut self.making;
        match (key, value) {
            (WAY, FieldValue::Choice { selected, .. })
                if selected < Process::Printing.ways().len() =>
            {
                self.way = selected;
            }
            (TURNS, FieldValue::Choice { selected, .. }) if selected < TURNED.len() => {
                self.turns = selected;
            }
            (FOOT, FieldValue::Choice { selected, .. }) if selected < FEET.len() => {
                m.foot = Foot::ALL[selected];
            }
            (LAYER, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => m.layer = v,
            (BRIM, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => m.brim = v,
            (RAFT_OUT, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => m.raft_out = v,
            (RAFT_GAP, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => m.raft_gap = v,
            (RAFT_LAYERS, FieldValue::Integer { value, .. }) => {
                m.raft_layers = value.clamp(1, LAYERS) as usize;
            }
            (GAP, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.gap = v,
            (BORDER, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.border = v,
            (SHRINK, FieldValue::Number(v)) if v.abs() < 20.0 => {
                m.sizes.shrink.x = v / 100.0;
                m.sizes.shrink.y = v / 100.0;
            }
            (SHRINK_UP, FieldValue::Number(v)) if v.abs() < 20.0 => m.sizes.shrink.z = v / 100.0,
            (INWARDS, FieldValue::Length(v)) if v.abs() < 5.0 => m.sizes.inwards = v,
            (TRIES, FieldValue::Integer { value, .. }) => {
                self.tries = value.clamp(0, TRIED) as usize;
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let (extension, bytes) = match key {
            BEST => {
                self.stand_best(cx);
                self.read(cx);
                return Ok(Flow::Continue);
            }
            SAVE | SAVE_STL if self.laying.plates == 0 => return Err("err_plate_none"),
            SAVE => {
                let laid: Vec<Laid> = self.on_plate().copied().collect();
                let names = Names {
                    supports: tr(self.lang, "make_supports").to_owned(),
                    foot: tr(self.lang, FEET[self.making.foot as usize]).to_owned(),
                };
                ("3mf", three_mf(&self.pieces, &laid, &names))
            }
            SAVE_STL => {
                let laid: Vec<Laid> = self.on_plate().copied().collect();
                ("stl", stl(&self.pieces, &laid))
            }
            _ => return Ok(Flow::Continue),
        };
        let named = tr(self.lang, "plate_col_plate");
        cx.file_request = Some(FileRequest::Export {
            name: format!("{} {named} {}", self.name, self.chosen + 1),
            extension,
            bytes,
        });
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
