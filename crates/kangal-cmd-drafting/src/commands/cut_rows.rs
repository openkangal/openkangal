// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of View Properties that change where a section is cut and what a
//! detail shows (docs/design/drawing-parts.md, "Changed later"): the view
//! keeps its name in the tree, its place and its dimensions.

use super::dim_rows::flag;
use crate::command::{Field, FieldValue};
use crate::drawing::{Drawing, Frame, ItemId, View, ViewKind};
use crate::drawing_cut::{self, CutLine};
use crate::drawing_view as dv;
use glam::DVec2;

const LETTER: &str = "f_drw_letter";
const LINE: &str = "f_drw_cut_points";
const FLIP: &str = "f_drw_flip";
const CENTRE: [&str; 2] = ["f_drw_center_x", "f_drw_center_y"];
const RADIUS: &str = "f_drw_radius";
/// The rows that are typed.
pub(super) const TYPED: [&str; 2] = [LETTER, LINE];

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct CutRows {
    letter: Option<String>,
    /// The points of the cut line, and does it look the other way?
    line: Option<(String, bool)>,
    circle: Option<([f64; 2], f64)>,
}

fn number(v: f64) -> String {
    let v = (v * 1e6).round() / 1e6;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

fn written(points: &[DVec2]) -> String {
    let one = |p: &DVec2| format!("{}, {}", number(p.x), number(p.y));
    points.iter().map(one).collect::<Vec<_>>().join("; ")
}

/// `0, 10; 40, 10`: two points or more.
fn read(text: &str) -> Option<Vec<DVec2>> {
    let point = |t: &str| {
        let (x, y) = t.split_once(',')?;
        let v = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        Some(DVec2::new(v(x)?, v(y)?))
    };
    let parts = text.split(';').filter(|t| !t.trim().is_empty());
    let points: Vec<DVec2> = parts.map(point).collect::<Option<_>>()?;
    (points.len() >= 2).then_some(points)
}

impl CutRows {
    pub fn of(v: &View) -> CutRows {
        let line = CutLine::of(&v.kind);
        let circle = match &v.kind {
            ViewKind::Detail {
                center,
                radius,
                half: None,
                outline,
                ..
            } if outline.is_empty() => Some((*center, *radius)),
            _ => None,
        };
        CutRows {
            letter: (!v.ident.is_empty()).then(|| v.ident.clone()),
            line: line.map(|l| (written(&l.points), l.flip)),
            circle,
        }
    }

    pub fn fields(&self, out: &mut Vec<Field>) {
        let edit = |key| Field {
            key,
            value: FieldValue::Edit,
        };
        if self.letter.is_some() {
            out.push(edit(LETTER));
        }
        if let Some((_, flip)) = &self.line {
            out.push(edit(LINE));
            out.push(flag(FLIP, *flip));
        }
        if let Some((at, r)) = &self.circle {
            let rows = CENTRE.into_iter().chain([RADIUS]);
            out.extend(rows.zip([at[0], at[1], *r]).map(|(key, v)| Field {
                key,
                value: FieldValue::Length(v),
            }));
        }
    }

    /// Takes a row that is one of these; false: it is not.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value, &mut self.line, &mut self.circle) {
            (FLIP, FieldValue::Bool(b), Some(line), _) => line.1 = *b,
            (_, FieldValue::Length(v), _, Some((at, r))) => {
                if let Some(i) = CENTRE.iter().position(|k| *k == key) {
                    at[i] = *v;
                } else if key == RADIUS {
                    *r = *v;
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }

    pub fn text(&self, key: &str) -> Option<String> {
        match key {
            LETTER => self.letter.clone(),
            LINE => self.line.as_ref().map(|l| l.0.clone()),
            _ => None,
        }
    }

    pub fn set_text(&mut self, key: &str, text: &str) -> Result<(), &'static str> {
        match (key, &mut self.letter, &mut self.line) {
            (LETTER, Some(letter), _) => *letter = text.trim().to_owned(),
            (LINE, _, Some(line)) => {
                read(text).ok_or("err_drw_cut_points")?;
                line.0 = text.to_owned();
            }
            _ => {}
        }
        Ok(())
    }

    /// Changes view `id` of `d` to what the rows say, where that is not what
    /// it is; does it show something else then?
    pub fn put_on(&self, d: &mut Drawing, id: ItemId) -> Result<bool, &'static str> {
        let v = d.view(id).ok_or("err_drw_no_view")?.1;
        let old = CutRows::of(v);
        let parent = v.kind.parent().and_then(|p| d.view(p)).map(|p| p.1.clone());
        let mut kind = v.kind.clone();
        let mut frame = v.frame;
        let mut moved = false;
        if let (Some((text, flip)), true) = (&self.line, self.line != old.line) {
            let parent = parent.as_ref().ok_or("err_drw_no_parent")?;
            let mut points = read(text).ok_or("err_drw_cut_points")?;
            if let ViewKind::Section {
                from,
                to,
                flip: side,
                steps,
                aligned,
                pins,
                ..
            } = &mut kind
            {
                *aligned &= points.len() > 2;
                // Each further cut goes on from the one before.
                for k in 2..points.len() {
                    let so_far = CutLine {
                        points: points[..k].to_vec(),
                        flip: *flip,
                        aligned: *aligned,
                    };
                    if !so_far.takes(points[k]) {
                        return Err("err_drw_cut_points");
                    }
                }
                *pins = drawing_cut::pin(parent, &mut points, *aligned, 1e-6);
                let f = dv::section_frame(&parent.frame.view_frame(), points[0], points[1], *flip);
                frame = Frame::of(&f.ok_or("err_drw_line")?);
                *from = points[0].to_array();
                *to = points[1].to_array();
                *steps = points[2..].iter().map(|p| p.to_array()).collect();
                *side = *flip;
                moved = true;
            }
        }
        if let (Some((at, r)), true) = (&self.circle, self.circle != old.circle) {
            if *r <= 0.0 {
                return Err("err_drw_radius");
            }
            let parent = parent.as_ref().ok_or("err_drw_no_parent")?;
            if let ViewKind::Detail {
                center,
                radius,
                pin,
                ..
            } = &mut kind
            {
                *center = *at;
                *radius = *r;
                *pin = drawing_cut::centre_at(parent, DVec2::from_array(*at), 1e-6);
                moved = true;
            }
        }
        let letter = self.letter.as_ref().filter(|_| self.letter != old.letter);
        if let Some(letter) = letter {
            let taken = |o: &View| o.id != id && o.ident == *letter;
            if letter.is_empty() || letter.chars().count() > 3 || d.views().any(taken) {
                return Err("err_drw_letter");
            }
        }
        let v = d.view_mut(id).ok_or("err_drw_no_view")?;
        (v.kind, v.frame) = (kind, frame);
        if let Some(letter) = letter {
            // The name that says the letter follows it.
            let (was, now) = match &v.kind {
                ViewKind::Section { .. } => {
                    (format!("{0}-{0}", v.ident), format!("{letter}-{letter}"))
                }
                _ => (v.ident.clone(), letter.clone()),
            };
            if let Some(head) = v.name.strip_suffix(&was).filter(|h| h.ends_with(' ')) {
                v.name = format!("{head}{now}");
            }
            v.ident = letter.clone();
        }
        Ok(moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_line_is_written_and_read() {
        let points = [DVec2::new(-0.0, 10.0), DVec2::new(40.5, 10.0)];
        assert_eq!(written(&points), "0, 10; 40.5, 10");
        assert_eq!(read(" 0,10 ; 40.5, 10;").unwrap(), points);
        assert!(read("0, 10").is_none());
        assert!(read("0, 10; 4").is_none());
    }
}
