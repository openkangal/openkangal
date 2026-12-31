// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is changed in the Frame dialog.

use super::rows::*;
use super::{gives_lines, Active, BarFrameCommand, CORNERS};
use crate::command::{Cx, FieldValue, SelItem};
use crate::frame::{
    Corner, CornerKind, FrameLine, OnLine, OwnSection, Plate, PlateKind, Profile, Section,
};
use crate::standard_part::library::{catalogue, Choice};

impl BarFrameCommand {
    fn section_mut(&mut self) -> &mut Section {
        let own =
            (self.bar.as_ref()).and_then(|b| self.data.others.iter().position(|o| o.bar == *b));
        match own {
            Some(i) => &mut self.data.others[i].section,
            None => &mut self.data.section,
        }
    }

    /// An object picked in the view or the tree: into the active box, out of it when it
    /// is there already.
    pub(super) fn take(&mut self, cx: &mut Cx, item: &SelItem) {
        let Some(r) = crate::cutting::whole(cx, item) else {
            return;
        };
        match self.active {
            Active::Lines => {
                let lines = &mut self.data.lines;
                if let Some(at) = lines.iter().position(|l| l.of == r) {
                    lines.remove(at);
                } else if gives_lines(cx, &r) {
                    let id = lines.iter().map(|l| l.id).max().unwrap_or(0) + 1;
                    lines.push(FrameLine { id, of: r });
                }
            }
            Active::Sketch => {
                if let Some(id) = r
                    .features()
                    .first()
                    .filter(|f| cx.doc.sketch(**f).is_some())
                {
                    self.drawn = Some(*id);
                    self.section_mut().profile = Profile::Drawn(*id);
                    self.active = Active::Lines;
                }
            }
            Active::Up => {
                let same = self.data.up.as_ref() == Some(&r);
                self.data.up = (!same).then_some(r);
            }
        }
    }

    /// The node chosen in the list of corners, by its rule.
    pub(super) fn corner_rule(&self) -> Option<&Corner> {
        let node = self.corner?;
        self.data
            .corners
            .iter()
            .find(|c| self.node_of(c) == Some(node))
    }

    fn node_of(&self, c: &Corner) -> Option<usize> {
        let layout = &self.made()?.layout;
        let bar = &layout.bars[layout.find(&c.bar)?];
        Some(bar.nodes[usize::from(c.end)])
    }

    /// How the chosen corner is made.
    pub(super) fn corner_kind(&self) -> Option<CornerKind> {
        let node = self.corner?;
        if let Some(rule) = self.corner_rule() {
            return Some(rule.kind);
        }
        let ending = self.made()?.layout.ending(node).len();
        Some(match ending {
            2 => self.data.two,
            _ => self.data.more,
        })
    }

    /// The bars that end at `node`, the one that goes first at the front.
    pub(super) fn order_at(&self, node: usize) -> Vec<usize> {
        let Some(made) = self.made() else {
            return Vec::new();
        };
        let layout = &made.layout;
        let mut here: Vec<usize> = layout.ending(node).iter().map(|h| h.0).collect();
        let rule = self
            .data
            .corners
            .iter()
            .find(|c| self.node_of(c) == Some(node));
        if let Some(rule) = rule {
            let key = |b: &usize| &layout.bars[*b].key;
            let place = |b: &usize| rule.order.iter().position(|k| k == key(b));
            here.sort_by_key(|b| place(b).unwrap_or(rule.order.len()));
        }
        here
    }

    /// Makes the chosen corner in its own way; none: as the frame says.
    fn set_corner(&mut self, kind: Option<CornerKind>, order: Vec<Vec<u32>>) {
        let Some(node) = self.corner else {
            return;
        };
        let known = (self.data.corners.iter()).position(|c| self.node_of(c) == Some(node));
        if let Some(at) = known {
            self.data.corners.remove(at);
        }
        let Some(layout) = self.made().map(|m| &m.layout) else {
            return;
        };
        let first = layout.ending(node).first().copied();
        if let (Some(kind), Some((bar, end))) = (kind, first) {
            let corner = Corner {
                bar: layout.bars[bar].key.clone(),
                end: end == 1,
                kind,
                order,
            };
            self.data.corners.push(corner);
        }
    }

    fn order_keys(&self) -> Vec<Vec<u32>> {
        let keys = self.bar_keys();
        let here = self.corner.map(|n| self.order_at(n)).unwrap_or_default();
        here.into_iter().map(|b| keys[b].clone()).collect()
    }

    pub(super) fn choose(&mut self, key: &str, row: Option<usize>) {
        match key {
            BARS => {
                let chosen = row.and_then(|i| self.bar_keys().get(i).cloned());
                // A second click lets go of it.
                self.bar = chosen.filter(|b| self.bar.as_ref() != Some(b));
            }
            CORNER_LIST => self.corner = row.and_then(|i| self.meeting().get(i).copied()),
            PLATES => self.plate = row.and_then(|i| self.data.plates.get(i)).map(|p| p.id),
            _ => {}
        }
    }

    pub(super) fn pressed(&mut self, key: &str) -> Result<(), &'static str> {
        match key {
            CORNER_NEXT => {
                let mut order = self.order_keys();
                if !order.is_empty() {
                    order.rotate_left(1);
                }
                self.set_corner(Some(CornerKind::InTurn), order);
            }
            PLATE_ADD => {
                let bar = match &self.bar {
                    Some(bar) => bar.clone(),
                    None => self
                        .bar_keys()
                        .into_iter()
                        .next()
                        .ok_or("err_frame_no_line")?,
                };
                let id = self.data.plates.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                // The end that is free, if one is.
                let free = self.made().and_then(|m| {
                    let own = &m.layout.bars[m.layout.find(&bar)?];
                    (0..2).find(|e| {
                        let node = own.nodes[*e];
                        let taken = |p: &Plate| p.bar == bar && usize::from(p.end) == *e;
                        m.layout.ending(node).len() == 1
                            && m.layout.passing[node].is_empty()
                            && !self.data.plates.iter().any(taken)
                    })
                });
                self.data.plates.push(Plate {
                    id,
                    bar,
                    end: free == Some(1),
                    kind: PlateKind::Cap,
                    thickness: 5.0,
                });
                self.plate = Some(id);
            }
            PLATE_REMOVE => {
                let gone = self.plate.take();
                self.data.plates.retain(|p| Some(p.id) != gone);
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn set(&mut self, key: &str, value: FieldValue) {
        if self.set_box(key, &value) || self.set_section(key, &value) || self.set_plate(key, &value)
        {
            return;
        }
        let data = &mut self.data;
        match (key, value) {
            (SINGLE, FieldValue::Bool(v)) => self.single = v,
            (OWN, FieldValue::Bool(v)) => {
                let Some(bar) = self.bar.clone() else {
                    return;
                };
                data.others.retain(|o| o.bar != bar);
                if v {
                    let section = data.section.clone();
                    data.others.push(OwnSection { bar, section });
                }
            }
            (TWO, FieldValue::Choice { selected, .. }) => {
                data.two = CORNERS[selected.min(1)];
            }
            (MORE, FieldValue::Choice { selected, .. }) => {
                data.more = CORNERS[selected.min(1)];
            }
            (GAP, FieldValue::Length(v)) => data.gap = v,
            (FLAT, FieldValue::Bool(v)) => data.flat = v,
            (PARTED, FieldValue::Bool(v)) => data.parted = v,
            (CORNER_KIND, FieldValue::Choice { selected, .. }) => {
                let kind = selected.checked_sub(1).map(|i| CORNERS[i.min(1)]);
                let order = self.order_keys();
                self.set_corner(kind, order);
            }
            _ => {}
        }
    }

    fn set_box(&mut self, key: &str, value: &FieldValue) -> bool {
        let FieldValue::Slot { filled, active } = value else {
            return false;
        };
        let box_ = match key {
            LINES => Active::Lines,
            SKETCH => Active::Sketch,
            UP => Active::Up,
            _ => return false,
        };
        if filled.is_none() {
            match box_ {
                Active::Lines => self.data.lines.clear(),
                Active::Sketch => self.section_mut().profile = Profile::Drawn(NO_SKETCH),
                Active::Up => self.data.up = None,
            }
        }
        if *active {
            self.active = box_;
        }
        true
    }

    fn set_section(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (FROM, FieldValue::Choice { selected: 0, .. }) => {
                self.section_mut().profile = Profile::Library(self.choice.clone());
                self.active = Active::Lines;
            }
            (FROM, FieldValue::Choice { .. }) => {
                let drawn = self.drawn.unwrap_or(NO_SKETCH);
                self.section_mut().profile = Profile::Drawn(drawn);
                if drawn == NO_SKETCH {
                    self.active = Active::Sketch;
                }
            }
            (FAMILY, FieldValue::Choice { selected, .. }) => {
                if let Some(family) = catalogue::profiles().nth(*selected) {
                    let sizes = family.sizes();
                    // The size of the same name, else one in the middle.
                    let now = sizes.iter().find(|s| **s == self.choice.size);
                    let size = now.or_else(|| sizes.get(sizes.len() / 2));
                    let size = size.copied().unwrap_or_default();
                    self.take_choice(Choice::new(family.about().id, size));
                }
            }
            (SIZE, FieldValue::Choice { selected, .. }) => {
                let Profile::Library(own) = &self.section().profile else {
                    return true;
                };
                let family = catalogue::family(&own.family);
                let size = family.and_then(|f| f.sizes().get(*selected).copied());
                if let Some((family, size)) = family.zip(size) {
                    self.take_choice(Choice::new(family.about().id, size));
                }
            }
            (AT, FieldValue::Choice { selected, .. }) => {
                if let Some(at) = OnLine::ALL.get(*selected) {
                    self.section_mut().at = *at;
                }
            }
            (OFFSET_X, FieldValue::Length(v)) => self.section_mut().offset[0] = *v,
            (OFFSET_Y, FieldValue::Length(v)) => self.section_mut().offset[1] = *v,
            (TURN, FieldValue::Angle(v)) => self.section_mut().turn = *v,
            (MIRRORED, FieldValue::Bool(v)) => self.section_mut().mirrored = *v,
            _ => return false,
        }
        true
    }

    fn take_choice(&mut self, choice: Choice) {
        self.choice = choice.clone();
        self.section_mut().profile = Profile::Library(choice);
    }

    fn set_plate(&mut self, key: &str, value: &FieldValue) -> bool {
        let bars = self.bar_keys();
        let chosen = self.plate;
        let Some(plate) = (self.data.plates.iter_mut()).find(|p| Some(p.id) == chosen) else {
            return false;
        };
        match (key, value) {
            (PLATE_BAR, FieldValue::Choice { selected, .. }) => {
                if let Some(bar) = bars.get(*selected) {
                    plate.bar.clone_from(bar);
                }
            }
            (PLATE_END, FieldValue::Choice { selected, .. }) => plate.end = *selected == 1,
            (PLATE_KIND, FieldValue::Choice { selected, .. }) => {
                if *selected != plate_index(&plate.kind) {
                    plate.kind = match selected {
                        0 => PlateKind::Cap,
                        1 => PlateKind::Inside { room: 0.5 },
                        2 => PlateKind::Foot {
                            border: 40.0,
                            hole: 11.0,
                            edge: 20.0,
                        },
                        _ => PlateKind::Gusset {
                            other: neighbour(&bars, &plate.bar),
                            legs: [100.0, 100.0],
                            clear: 10.0,
                        },
                    };
                }
            }
            (PLATE_THICKNESS, FieldValue::Length(v)) => plate.thickness = *v,
            (key, value) => match (&mut plate.kind, key, value) {
                (PlateKind::Inside { room }, PLATE_ROOM, FieldValue::Length(v)) => *room = *v,
                (PlateKind::Foot { border, .. }, PLATE_BORDER, FieldValue::Length(v)) => {
                    *border = *v;
                }
                (PlateKind::Foot { hole, .. }, PLATE_HOLE, FieldValue::Length(v)) => *hole = *v,
                (PlateKind::Foot { edge, .. }, PLATE_EDGE, FieldValue::Length(v)) => *edge = *v,
                (PlateKind::Gusset { legs, .. }, PLATE_LEG1, FieldValue::Length(v)) => legs[0] = *v,
                (PlateKind::Gusset { legs, .. }, PLATE_LEG2, FieldValue::Length(v)) => legs[1] = *v,
                (PlateKind::Gusset { clear, .. }, PLATE_CLEAR, FieldValue::Length(v)) => {
                    *clear = *v;
                }
                (
                    PlateKind::Gusset { other, .. },
                    PLATE_OTHER,
                    FieldValue::Choice { selected, .. },
                ) => {
                    if let Some(bar) = bars.get(*selected) {
                        other.clone_from(bar);
                    }
                }
                _ => return false,
            },
        }
        true
    }
}

/// Some other bar than `bar`, to begin with.
fn neighbour(bars: &[Vec<u32>], bar: &[u32]) -> Vec<u32> {
    let mut others = bars.iter().filter(|b| *b != bar);
    others.next().cloned().unwrap_or_default()
}
