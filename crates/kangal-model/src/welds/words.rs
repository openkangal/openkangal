// SPDX-License-Identifier: AGPL-3.0-or-later
//! A seam in the signs of a drawing: its size with the letter that says which
//! size it is, and its pieces as count x length (clear gap).

use super::{Bead, Now, Seam, Size};
use kangal_drafting::drawing_annot::{StoredFinish, StoredWeld};
use kangal_drafting::drawing_weld::WeldSign;
use kangal_standard::weld::Groove;

/// A length as short as it is exact enough for a sign.
fn mm(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `a5`: the throat; `z5`: the leg; `s5`: how deep a butt weld holds, nothing
/// when it goes through.
pub fn size_text(bead: &Bead) -> String {
    match *bead {
        Bead::Fillet { size, .. } => match size {
            Size::Throat(a) => format!("a{}", mm(a)),
            Size::Leg(z) => format!("z{}", mm(z)),
            Size::Legs(a, b) => format!("z{}x{}", mm(a), mm(b)),
        },
        Bead::Butt { depth, .. } => depth.map_or(String::new(), |s| format!("s{}", mm(s))),
    }
}

/// `4 x 50 (50)`; nothing for a seam all along.
pub fn length_text(seam: &Seam, now: &Now) -> String {
    let row = now.runs.iter().find_map(|r| r.row);
    let pieces = seam.pieces.zip(row);
    pieces.map_or(String::new(), |(p, row)| {
        format!("{} x {} ({})", row.count, mm(p.length), mm(row.gap))
    })
}

/// What the sign of the seam says; its side is the drawing's business.
pub fn sign(seam: &Seam, now: &Now) -> WeldSign {
    let (weld, raised) = match seam.bead {
        Bead::Fillet { raised, .. } => (Some(StoredWeld::Fillet), raised > 0.0),
        Bead::Butt { groove, .. } => {
            let weld = match groove {
                Groove::Square => Some(StoredWeld::SquareButt),
                Groove::V | Groove::DoubleV => Some(StoredWeld::VButt),
                Groove::HalfV => Some(StoredWeld::BevelButt),
                // The drawings have no sign for them.
                Groove::J | Groove::U => None,
            };
            (weld, false)
        }
    };
    let tail = [&seam.process, &seam.quality]
        .into_iter()
        .filter(|t| !t.is_empty());
    WeldSign {
        number: seam.number,
        weld,
        size: size_text(&seam.bead),
        length: length_text(seam, now),
        finish: match raised {
            true => StoredFinish::Convex,
            false => StoredFinish::None,
        },
        all_around: matches!(now.runs.as_slice(), [one] if one.closed),
        field: seam.on_site,
        tail: tail.cloned().collect::<Vec<_>>().join(" / "),
    }
}
