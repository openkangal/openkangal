// SPDX-License-Identifier: AGPL-3.0-or-later
//! Words that have to fit a block: whole where there is room, smaller where a
//! block is seen from far, else with their middle left out. No word is broken at
//! the edge of its block; the whole of it is told on hover.

use crate::app::tree_room::cut;
use eframe::egui::{self, Color32, FontId, Painter, Rect};

/// The sizes of a name seen from far, in pixels, the first that fits.
const FAR: [f32; 3] = [super::view::FAR_TEXT, 9.0, 8.0];
/// The height of a line for the size of its text.
const LINE: f32 = 1.3;
/// Between the name and the edge of its block, in pixels.
const EDGE: f32 = 3.0;

/// How wide `text` is in `font`.
pub(super) fn width(painter: &Painter, font: &FontId, text: &str) -> f32 {
    let ctx = painter.ctx();
    ctx.fonts_mut(|f| text.chars().map(|c| f.glyph_width(font, c)).sum())
}

/// `text` no wider than `room`.
pub(super) fn one_line(painter: &Painter, font: &FontId, text: &str, room: f32) -> String {
    let ctx = painter.ctx();
    let cut = ctx.fonts_mut(|f| cut(text, room, |c| f.glyph_width(font, c)));
    cut.unwrap_or_else(|| text.to_owned())
}

/// The room of two texts at both ends of a row `room` wide: each what it needs,
/// and where that is too much, no less than half.
pub(super) fn shared(room: f32, needs: [f32; 2]) -> [f32; 2] {
    let [a, b] = needs;
    if a + b <= room {
        return needs;
    }
    let half = 0.5 * room;
    [half.max(room - b).min(a), half.max(room - a).min(b)]
}

/// The lines of `name` in a box, and whether all of it stands there. It is
/// broken between words and behind the `\` of a parameter's path; `width` is that
/// of a letter.
fn lines(
    name: &str,
    room: f32,
    most: usize,
    mut width: impl FnMut(char) -> f32,
) -> (Vec<String>, bool) {
    let mut is_whole = true;
    let mut out: Vec<String> = Vec::new();
    for word in name.split_whitespace() {
        for (n, piece) in word.split_inclusive('\\').enumerate() {
            let space = if n == 0 { " " } else { "" };
            let longer = out.last().map(|l| format!("{l}{space}{piece}"));
            let longer = longer.filter(|l| l.chars().map(&mut width).sum::<f32>() <= room);
            if let (Some(last), Some(longer)) = (out.last_mut(), longer) {
                *last = longer;
                continue;
            }
            let short = cut(piece, room, &mut width);
            is_whole &= short.is_none();
            out.push(short.unwrap_or_else(|| piece.to_owned()));
        }
    }
    let most = most.max(1);
    if out.len() > most {
        // What does not fit goes from the middle of the last line.
        let rest = out.split_off(most - 1).join(" ");
        out.push(cut(&rest, room, &mut width).unwrap_or(rest));
        is_whole = false;
    }
    (out, is_whole)
}

/// The name of a block seen from far, in the middle of the whole block.
pub(super) fn paint_far_name(painter: &Painter, block: Rect, name: &str) {
    let room = block.shrink2(egui::vec2(EDGE, 1.0));
    if !room.is_positive() {
        return;
    }
    let laid = |size: f32| {
        let font = FontId::proportional(size);
        let most = (room.height() / (LINE * size)) as usize;
        let ctx = painter.ctx();
        let (lines, is_whole) =
            ctx.fonts_mut(|f| lines(name, room.width(), most, |c| f.glyph_width(&font, c)));
        (lines.join("\n"), font, is_whole)
    };
    let mut found = laid(FAR[0]);
    for size in &FAR[1..] {
        if found.2 {
            break;
        }
        found = laid(*size);
    }
    let galley = painter.layout_no_wrap(found.0, found.1, Color32::WHITE);
    let at = (block.center() - 0.5 * galley.size()).max(room.min);
    painter
        .with_clip_rect(painter.clip_rect().intersect(block))
        .galley(at, galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, room: f32, most: usize) -> (Vec<String>, bool) {
        lines(name, room, most, |_| 1.0)
    }

    #[test]
    fn a_name_is_broken_between_its_words_only() {
        let (all, is_whole) = of("Largest von Mises Stress", 11.0, 3);
        assert_eq!(all, ["Largest von", "Mises", "Stress"].map(str::to_owned));
        assert!(is_whole);
        let (all, is_whole) = of("Requirement", 7.0, 3);
        assert_eq!(all.len(), 1, "a long word stays on its line");
        assert!(!is_whole && all[0].contains('\u{2026}'));
        assert!(all[0].chars().count() <= 7);
        let (all, _) = of("Pad.1\\First Limit\\Length", 12.0, 4);
        assert_eq!(all, ["Pad.1\\First", "Limit\\Length"].map(str::to_owned));
    }

    #[test]
    fn what_has_no_line_is_left_out_and_shown_so() {
        let (all, is_whole) = of("one two three four", 5.0, 2);
        assert_eq!(all.len(), 2);
        assert!(!is_whole && all[1].contains('\u{2026}'));
        assert_eq!(of("", 5.0, 2), (Vec::new(), true));
    }

    #[test]
    fn two_names_of_a_row_share_its_room() {
        assert_eq!(shared(100.0, [30.0, 60.0]), [30.0, 60.0]);
        assert_eq!(shared(100.0, [30.0, 90.0]), [30.0, 70.0]);
        assert_eq!(shared(100.0, [80.0, 90.0]), [50.0, 50.0]);
    }
}
