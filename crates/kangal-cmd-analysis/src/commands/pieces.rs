// SPDX-License-Identifier: AGPL-3.0-or-later
//! The piece that breaks off a turning body, as rows of the dialog of an
//! Impact study and as lines of the report (docs/design/impact-cases.md, "A
//! piece that breaks off"): beyond a plane, which is clicked, chosen or
//! typed, or given by its own faces. What is clicked is copied into the typed
//! rows.

use super::blow::WAYS;
use super::piece_rims::Rims;
use super::thrown::THROWN;
use super::thrown_axis::line_of;
use crate::analysis::{Hit, ItemId, Piece, StudyKind, Thrown, Toward};
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::naming::SubRef;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;

const PIECE: &str = "f_ana_piece";
const ON: &str = "f_ana_piece_on";
const FACES: &str = "f_ana_piece_faces";
const DATUM: &str = "f_ana_piece_datum";
const TOWARD: &str = "f_ana_piece_toward";
const ALONG: [&str; 3] = [
    "f_ana_piece_along_x",
    "f_ana_piece_along_y",
    "f_ana_piece_along_z",
];
const AT: [&str; 3] = ["f_ana_piece_x", "f_ana_piece_y", "f_ana_piece_z"];
pub(super) const TURN_ROUND: &str = "f_ana_piece_turn_round";
/// How the piece is said.
const HOWS: &[&str] = &["ana_piece_whole", "ana_piece_plane", "ana_piece_faces"];
const WHOLE: usize = 0;
const BY_PLANE: usize = 1;
const BY_FACES: usize = 2;
/// Smaller parts of a direction are rounding.
const TINY: f64 = 1e-12;

/// A point and what is square to the plane.
type Flat = (DVec3, DVec3);

#[derive(Default)]
pub(super) struct Pieces {
    /// The next click in the view is for its box, not for that of the axis.
    pub active: bool,
    by_faces: bool,
    /// The plane was chosen: it does not follow the axis any more.
    own: bool,
    offered: Vec<(String, Flat)>,
    typed: String,
    chosen: usize,
    clicked: Option<Pick>,
    /// The solid the faces are of, and them.
    faces: Option<(FeatureId, Vec<usize>)>,
    rims: Rims,
}

fn thrown_of(kind: &mut StudyKind) -> Option<&mut Thrown> {
    match kind {
        StudyKind::Impact(hit) => hit.thrown.as_mut(),
        _ => None,
    }
}

/// Half of what turns, until a plane is chosen.
fn half(thrown: &Thrown) -> Piece {
    Piece::half(thrown.through, thrown.direction())
}

/// `v` without what is rounding.
fn clean(v: DVec3) -> [f64; 3] {
    v.to_array().map(|v| if v.abs() < TINY { 0.0 } else { v })
}

/// The plane `sub` of `solid` lies in or, for an edge, is square to; out of
/// the solid for a face.
fn flat_of(solid: &Shape, sub: SubRef) -> Option<Flat> {
    if let SubRef::Face(f) = sub {
        let plane = solid.solid.faces.get(f)?.plane()?;
        return Some((plane.origin, plane.x.cross(plane.y).try_normalize()?));
    }
    line_of(solid, sub)
}

impl Pieces {
    pub(super) fn of(kind: StudyKind, source: Option<&Source>, lang: Lang) -> Pieces {
        let mut offered = Vec::new();
        let names = ["ana_toward_x", "ana_toward_y", "ana_toward_z"];
        for s in source.iter().flat_map(|s| &s.reference.systems) {
            for (key, axis) in names.into_iter().zip(s.axes) {
                let square = tr(lang, "ana_piece_square_to").replacen("{}", &s.name, 1);
                offered.push((square.replacen("{}", tr(lang, key), 1), (s.origin, axis)));
            }
        }
        let own = match kind {
            StudyKind::Impact(hit) => hit.thrown.and_then(|t| t.piece.map(|p| (t, p))),
            _ => None,
        };
        Pieces {
            by_faces: own.is_some_and(|(_, p)| p.of.is_some()),
            own: own.is_some_and(|(t, p)| p != half(&t)),
            offered,
            typed: tr(lang, "ana_piece_typed").to_owned(),
            ..Pieces::default()
        }
    }

    fn how(&self, thrown: &Thrown) -> usize {
        match (thrown.piece, self.by_faces) {
            (None, _) => WHOLE,
            (Some(_), false) => BY_PLANE,
            (Some(_), true) => BY_FACES,
        }
    }

    /// Puts its rows behind those of the axis.
    pub(super) fn put_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        let StudyKind::Impact(Hit {
            thrown: Some(thrown),
            ..
        }) = kind
        else {
            return;
        };
        let last = out.iter().rposition(|f| {
            f.key == THROWN || super::thrown::is_of_axis(f.key) || f.key == "f_ana_thrown_turns"
        });
        let Some(last) = last else { return };
        let row = |key, value| Field { key, value };
        let selected = self.how(&thrown);
        let options = HOWS;
        let mut own = vec![row(PIECE, FieldValue::Choice { options, selected })];
        if let Some(piece) = thrown.piece {
            let active = self.active;
            let filled = match (&self.faces, self.by_faces) {
                (Some((of, faces)), true) => match faces.as_slice() {
                    [] => None,
                    [one] => Some(Pick::Sub(*of, SubRef::Face(*one))),
                    several => Some(Pick::Several(several.len())),
                },
                (None, true) => None,
                (_, false) => self.clicked,
            };
            let key = if self.by_faces { FACES } else { ON };
            own.push(row(key, FieldValue::Slot { filled, active }));
            if !self.by_faces && !self.offered.is_empty() {
                let rows = self.offered.len() + 1;
                let selected = Some(self.chosen);
                own.push(row(DATUM, FieldValue::List { rows, selected }));
            }
            push_plane(&piece, &mut own);
        }
        out.splice(last + 1..last + 1, own);
    }

    pub(super) fn list(&self, key: &str) -> Option<Vec<String>> {
        let names = self.offered.iter().map(|o| o.0.clone());
        (key == DATUM).then(|| std::iter::once(self.typed.clone()).chain(names).collect())
    }

    pub(super) fn select(&mut self, kind: &mut StudyKind, key: &str, row: Option<usize>) {
        let (DATUM, Some(thrown)) = (key, thrown_of(kind)) else {
            return;
        };
        self.chosen = row.filter(|r| *r <= self.offered.len()).unwrap_or(0);
        self.clicked = None;
        if let Some(i) = self.chosen.checked_sub(1) {
            self.lie(thrown, self.offered[i].1);
        }
    }

    /// The plane of the piece is `flat` now.
    fn lie(&mut self, thrown: &mut Thrown, (at, toward): Flat) {
        thrown.piece = Some(Piece {
            at: clean(at),
            toward: clean(toward),
            of: None,
        });
        self.own = true;
    }

    /// The axis changed: what was not chosen follows it.
    pub(super) fn follow(&self, kind: &mut StudyKind) {
        let Some(thrown) = thrown_of(kind).filter(|t| t.piece.is_some()) else {
            return;
        };
        if self.by_faces {
            let [through, axis] = [thrown.through, thrown.direction()].map(DVec3::from_array);
            if let Some(found) = self.rims.piece(through, axis) {
                thrown.piece = Some(Piece {
                    toward: clean(DVec3::from_array(found.toward)),
                    ..found
                });
            }
        } else if !self.own {
            thrown.piece = Some(half(thrown));
        }
    }

    /// `item` was clicked for the piece. The body it is of.
    pub(super) fn pick(&mut self, cx: &Cx, kind: &mut StudyKind, item: &SelItem) -> Option<ItemId> {
        let SelItem::Sub { name, .. } = item else {
            return None;
        };
        let thrown = thrown_of(kind)?;
        let source = cx.analysis.source.as_ref()?;
        let (solid, sub) = (source.solids()).find_map(|s| Some((s, s.resolve(name).ok()?)))?;
        if self.by_faces {
            let SubRef::Face(face) = sub else { return None };
            // Another body begins a new piece.
            let mut faces = match self.faces.take() {
                Some((of, faces)) if of == solid.feature => faces,
                _ => Vec::new(),
            };
            match faces.iter().position(|f| *f == face) {
                Some(at) => drop(faces.remove(at)),
                None => faces.push(face),
            }
            self.rims = Rims::of(&solid.solid, &faces);
            self.faces = Some((solid.feature, faces));
            self.follow(kind);
        } else {
            let flat = flat_of(solid, sub)?;
            self.lie(thrown, flat);
            self.clicked = Some(Pick::Sub(solid.feature, sub));
            self.chosen = 0;
        }
        let a = cx.doc.analysis()?;
        a.body_shown(solid.feature).map(|b| b.id)
    }

    /// Row `key` changed; was it one of the piece?
    pub(super) fn set(&mut self, kind: &mut StudyKind, key: &str, value: &FieldValue) -> bool {
        if key == THROWN {
            (self.active, self.own, self.by_faces) = (false, false, false);
            return false;
        }
        let Some(thrown) = thrown_of(kind) else {
            return false;
        };
        match (key, value) {
            (PIECE, FieldValue::Choice { selected, .. }) => {
                if *selected == self.how(thrown) {
                    return true;
                }
                (self.by_faces, self.own) = (*selected == BY_FACES, false);
                (self.clicked, self.chosen) = (None, 0);
                self.active = *selected != WHOLE;
                thrown.piece = (*selected != WHOLE).then(|| half(thrown));
                self.follow(kind);
            }
            (ON | FACES, FieldValue::Slot { filled, active }) => {
                self.active = *active;
                if filled.is_none() && !*active {
                    self.clicked = None;
                    self.faces = None;
                    self.rims = Rims::default();
                }
            }
            (key, value) => {
                let Some(piece) = &mut thrown.piece else {
                    return false;
                };
                if !set_plane(piece, key, value) {
                    return false;
                }
                // Typed over: the plane is not what was clicked any more.
                (self.clicked, self.chosen, self.own) = (None, 0, true);
            }
        }
        true
    }

    /// The piece on the other side of the plane.
    pub(super) fn turn_round(&mut self, kind: &mut StudyKind) {
        if let Some(piece) = thrown_of(kind).and_then(|t| t.piece.as_mut()) {
            piece.toward = piece.toward.map(|v| if v == 0.0 { 0.0 } else { -v });
            piece.of = None;
            self.own = true;
            self.by_faces = false;
        }
    }

    /// Why the piece cannot be taken as it is.
    pub(super) fn lacks(&self, kind: StudyKind) -> Option<&'static str> {
        let StudyKind::Impact(hit) = kind else {
            return None;
        };
        let piece = hit.thrown?.piece?;
        if hit.shields.is_empty() {
            return Some("err_ana_piece_unheld");
        }
        (self.by_faces && piece.of.is_none()).then_some("err_ana_piece_faces")
    }
}

/// The rows of the plane.
fn push_plane(piece: &Piece, out: &mut Vec<Field>) {
    let mut push = |key, value| out.push(Field { key, value });
    let all = Toward::ALL;
    let axis = all.iter().position(|t| t.direction() == piece.toward);
    let options = WAYS;
    let selected = axis.unwrap_or(WAYS.len() - 1);
    push(TOWARD, FieldValue::Choice { options, selected });
    if axis.is_none() {
        for (key, v) in ALONG.into_iter().zip(piece.toward) {
            push(key, FieldValue::Number(v));
        }
    }
    for (key, v) in AT.into_iter().zip(piece.at) {
        push(key, FieldValue::Length(v));
    }
    push(TURN_ROUND, FieldValue::Button { enabled: true });
}

fn set_plane(piece: &mut Piece, key: &str, value: &FieldValue) -> bool {
    match (key, *value) {
        (TOWARD, FieldValue::Choice { selected, .. }) => match Toward::ALL.get(selected) {
            Some(axis) => piece.toward = axis.direction(),
            // Of no axis, so that its numbers can be typed.
            None if Toward::ALL.iter().any(|t| t.direction() == piece.toward) => {
                piece.toward = piece.toward.map(|v| v + 1.0);
            }
            None => {}
        },
        (key, FieldValue::Number(v)) if v.is_finite() => {
            let Some(i) = ALONG.iter().position(|k| *k == key) else {
                return false;
            };
            let mut next = piece.toward;
            next[i] = v;
            if next != [0.0; 3] {
                piece.toward = next;
            }
        }
        (key, FieldValue::Length(v)) if v.is_finite() => {
            let Some(i) = AT.iter().position(|k| *k == key) else {
                return false;
            };
            piece.at[i] = v;
        }
        _ => return false,
    }
    true
}

/// The piece in words: the text key of each row, and its value.
pub(super) fn said(piece: Piece, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let how = HOWS[if piece.of.is_some() {
        BY_FACES
    } else {
        BY_PLANE
    }];
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = vec![
        (PIECE, tr(lang, how).to_owned()),
        (TOWARD, piece.direction().map(number).join(", ")),
    ];
    let at = AT.into_iter().zip(piece.at);
    out.extend(at.map(|(key, v)| (key, f.result(Quantity::Length, v))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Shields;

    fn kind() -> StudyKind {
        StudyKind::Impact(Hit {
            thrown: Some(Thrown::USUAL),
            ..Hit::USUAL
        })
    }

    fn choose(own: &mut Pieces, kind: &mut StudyKind, selected: usize) {
        let options = HOWS;
        assert!(own.set(kind, PIECE, &FieldValue::Choice { options, selected }));
    }

    fn piece(kind: &mut StudyKind) -> Option<Piece> {
        thrown_of(kind).unwrap().piece
    }

    #[test]
    fn half_the_body_follows_the_axis_until_a_plane_is_chosen() {
        let (mut own, mut kind) = (Pieces::default(), kind());
        choose(&mut own, &mut kind, BY_PLANE);
        assert!(own.active);
        thrown_of(&mut kind).unwrap().through = [5.0, 0.0, 0.0];
        own.follow(&mut kind);
        assert_eq!(piece(&mut kind).unwrap().at, [5.0, 0.0, 0.0]);
        assert!(own.set(&mut kind, AT[1], &FieldValue::Length(7.0)));
        thrown_of(&mut kind).unwrap().through = [9.0, 0.0, 0.0];
        own.follow(&mut kind);
        assert_eq!(piece(&mut kind).unwrap().at, [5.0, 7.0, 0.0]);
        own.turn_round(&mut kind);
        assert_eq!(piece(&mut kind).unwrap().toward, [-1.0, 0.0, 0.0]);
        choose(&mut own, &mut kind, WHOLE);
        assert!(piece(&mut kind).is_none() && !own.active);
    }

    #[test]
    fn its_rows_stand_behind_the_axis_and_take_what_they_show() {
        let (mut own, mut kind) = (Pieces::default(), kind());
        choose(&mut own, &mut kind, BY_PLANE);
        let mut rows = Vec::new();
        super::super::thrown::push_rows(thrown_of(&mut kind).copied(), &mut rows);
        let before = rows.len();
        rows.push(Field {
            key: "f_ana_breaks_at",
            value: FieldValue::Number(0.0),
        });
        own.put_rows(kind, &mut rows);
        assert_eq!(rows[before].key, PIECE);
        assert_eq!(rows.last().unwrap().key, "f_ana_breaks_at");
        let options = WAYS;
        let selected = WAYS.len() - 1;
        let typed = FieldValue::Choice { options, selected };
        assert!(own.set(&mut kind, TOWARD, &typed));
        assert!(own.set(&mut kind, ALONG[2], &FieldValue::Number(3.0)));
        assert_eq!(piece(&mut kind).unwrap().toward[2], 3.0);
        assert!(!own.set(&mut kind, "f_ana_breaks_at", &FieldValue::Number(1.0)));
    }

    #[test]
    fn what_lacks_is_said() {
        let (mut own, mut kind) = (Pieces::default(), kind());
        assert!(own.lacks(kind).is_none());
        choose(&mut own, &mut kind, BY_FACES);
        assert_eq!(own.lacks(kind), Some("err_ana_piece_unheld"));
        if let StudyKind::Impact(hit) = &mut kind {
            hit.shields = Shields::try_from(vec![5]).unwrap();
        }
        assert_eq!(own.lacks(kind), Some("err_ana_piece_faces"));
        choose(&mut own, &mut kind, BY_PLANE);
        assert!(own.lacks(kind).is_none());
    }
}
