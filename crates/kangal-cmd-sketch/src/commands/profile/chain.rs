// SPDX-License-Identifier: AGPL-3.0-or-later
//! A profile typed as one line of text (docs/design/sketch-options.md,
//! "Typed chain"). The entries are parted by semicolons:
//!
//! - `10 20`: to the point H 10, V 20 (the first one starts the profile);
//! - `@5 0`: 5 further along H, 0 along V;
//! - `40<90`: 40 long, at 90 degrees from H;
//! - `40<<30`: 40 long, turned by 30 degrees from the segment before;
//! - `~` before any of these: a tangent arc to that place;
//! - `c`: back to the first point.
//!
//! Values take units and formulas like any value field. They make what the
//! same values make when typed one by one.

use super::{arc_segment, tangent_arc, Mode, Profile, ANGLE, H, LENGTH, V};
use crate::command::{Cx, Flow};
use crate::params::ParamKind;
use glam::DVec2;

/// Where an entry goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Point(DVec2),
    By(DVec2),
    Along(f64, f64),
    Turned(f64, f64),
    First,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Entry {
    to: To,
    arc: bool,
}

/// One entry ready to be drawn: the kind of segment, the values as if typed,
/// and the place they give.
struct Move {
    mode: Mode,
    locks: Vec<(&'static str, f64)>,
    at: DVec2,
}

/// Reads one value of `kind`.
type Read<'a> = &'a dyn Fn(ParamKind, &str) -> Option<f64>;

fn entry(text: &str, read: Read) -> Option<Entry> {
    let (arc, text) = match text.strip_prefix('~') {
        Some(rest) => (true, rest.trim()),
        None => (false, text),
    };
    if text.eq_ignore_ascii_case("c") {
        return Some(Entry { to: To::First, arc });
    }
    let length = |t: &str| read(ParamKind::Length, t.trim());
    let angle = |t: &str| read(ParamKind::Angle, t.trim());
    let to = if let Some((l, a)) = text.split_once("<<") {
        To::Turned(length(l)?, angle(a)?)
    } else if let Some((l, a)) = text.split_once('<') {
        To::Along(length(l)?, angle(a)?)
    } else {
        let (by, text) = match text.strip_prefix('@') {
            Some(rest) => (true, rest.trim()),
            None => (false, text),
        };
        let (x, y) = text.split_once(char::is_whitespace)?;
        let p = DVec2::new(length(x)?, length(y)?);
        if by {
            To::By(p)
        } else {
            To::Point(p)
        }
    };
    if matches!(to, To::Along(l, _) | To::Turned(l, _) if l <= 0.0) {
        return None;
    }
    Some(Entry { to, arc })
}

/// The entries of a typed chain; `None` when one cannot be read.
fn entries(text: &str, read: Read) -> Option<Vec<Entry>> {
    let parts = text.split(';').map(str::trim).filter(|t| !t.is_empty());
    parts.map(|t| entry(t, read)).collect()
}

fn read_with(cx: &Cx, text: &str) -> Option<Vec<Entry>> {
    let format = cx.options.number_format();
    let one = |kind: ParamKind, t: &str| {
        let value = |t: &str| {
            let plain = format.parse(kind, t).ok();
            plain.or_else(|| cx.doc.typed_value(kind, t, format.bare()).ok())
        };
        // A decimal comma, where the text is no formula with one.
        value(t).or_else(|| value(&t.replace(',', ".")))
    };
    entries(text, &one)
}

impl Profile {
    /// Keeps a typed chain, one that cannot be read as well: it is there to
    /// be put right.
    pub(super) fn type_chain(&mut self, cx: &Cx, text: &str) -> Result<(), &'static str> {
        text.trim().clone_into(&mut self.typed_chain);
        read_with(cx, text).map(drop).ok_or("err_profile_chain")
    }

    /// What the entries draw from where the chain stands. Nothing is drawn
    /// when one of them leads nowhere.
    fn moves(&self, entries: &[Entry]) -> Result<Vec<Move>, &'static str> {
        const NOWHERE: Result<Vec<Move>, &str> = Err("err_profile_chain_step");
        let mut at = self.from();
        let mut first = self.first.map(|f| f.0);
        let mut dir = self.last.map(|e| e.dir);
        let mut segments = usize::from(self.last.is_some());
        let mut out: Vec<Move> = Vec::new();
        for (k, e) in entries.iter().enumerate() {
            let by_point = |p: DVec2| (p, vec![(H, p.x), (V, p.y)]);
            let (to, mut locks) = match (e.to, at) {
                (To::Point(p), _) => by_point(p),
                (To::By(d), from) => by_point(from.unwrap_or(DVec2::ZERO) + d),
                (To::Along(l, a), Some(from)) => (
                    from + DVec2::from_angle(a) * l,
                    vec![(LENGTH, l), (ANGLE, a)],
                ),
                (To::Turned(l, turn), Some(from)) => {
                    let a = dir.unwrap_or(DVec2::X).to_angle() + turn;
                    (
                        from + DVec2::from_angle(a) * l,
                        vec![(LENGTH, l), (ANGLE, a)],
                    )
                }
                (To::First, Some(_)) if segments > 0 && k + 1 == entries.len() => {
                    by_point(first.unwrap_or(DVec2::ZERO))
                }
                _ => return NOWHERE,
            };
            let mode = if e.arc { Mode::TangentArc } else { Mode::Line };
            if let Some(from) = at {
                if from.distance(to) <= 1.0e-9 {
                    return NOWHERE;
                }
                let arc = match (e.arc, dir) {
                    // Nothing before it to be tangent to.
                    (true, None) => return NOWHERE,
                    (true, Some(t)) => tangent_arc(from, t, to),
                    _ => None,
                };
                dir = Some(match arc {
                    Some((curve, ccw)) => arc_segment(curve, ccw, to, true).dir,
                    None => (to - from).normalize_or(DVec2::X),
                });
                segments += 1;
            } else {
                first = Some(to);
            }
            if e.arc {
                // An arc takes the place it ends at.
                locks = by_point(to).1;
            }
            // On the first point again, the profile is closed.
            let closed = segments > 1 && first.is_some_and(|f| f.distance(to) <= 1.0e-9);
            if closed && k + 1 < entries.len() {
                return NOWHERE;
            }
            at = Some(to);
            out.push(Move {
                mode,
                locks,
                at: to,
            });
        }
        Ok(out)
    }

    /// Draws the typed chain from where the profile stands; it can go on by
    /// clicks unless the chain closed it.
    pub(super) fn draw_chain(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let entries = read_with(cx, &self.typed_chain).ok_or("err_profile_chain")?;
        if entries.is_empty() {
            return Err("err_profile_chain_empty");
        }
        let moves = self.moves(&entries)?;
        self.dragging = false;
        self.through = None;
        self.tol = cx.pick_tol;
        for m in moves {
            self.mode = m.mode;
            self.locks = m.locks;
            self.cursor = m.at;
            if matches!(self.commit(cx, m.at, None), Flow::Finish) {
                return Ok(Flow::Finish);
            }
        }
        self.typed_chain.clear();
        self.mode = Mode::Line;
        self.locks.clear();
        Ok(Flow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_is_read_entry_by_entry() {
        let read = |kind: ParamKind, t: &str| {
            let v: f64 = t.parse().ok()?;
            Some(match kind {
                ParamKind::Angle => v.to_radians(),
                _ => v,
            })
        };
        let got = entries("0 0; 40<0; ~@10 10; 5<<-90 ;c;", &read).unwrap();
        let to: Vec<To> = got.iter().map(|e| e.to).collect();
        assert_eq!(
            to,
            [
                To::Point(DVec2::ZERO),
                To::Along(40.0, 0.0),
                To::By(DVec2::new(10.0, 10.0)),
                To::Turned(5.0, (-90.0_f64).to_radians()),
                To::First,
            ]
        );
        assert!(got[2].arc && !got[1].arc);
        for wrong in ["10", "0 0; 40<", "-4<30", "0 0 0", "x y"] {
            assert!(entries(wrong, &read).is_none(), "{wrong}");
        }
        assert_eq!(entries(" ; ", &read), Some(Vec::new()));
    }
}
