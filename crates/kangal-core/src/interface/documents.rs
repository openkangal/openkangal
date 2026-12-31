// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the panes of several open documents are when they are shown side by
//! side (docs/design/interface-customize.md, "Documents").

/// A rectangle: left, top, width, height.
pub type Pane = [f32; 4];

/// How far each cascaded pane is moved from the one before, in points.
const STEP: f32 = 26.0;
/// No pane is made smaller than this.
const SMALLEST: f32 = 120.0;

/// The panes of `count` documents in an area of `width` by `height`, for
/// the arrangement `how` (a word of the row `arrange`). One pane when there
/// is one document, when documents are shown one at a time, or when the area
/// has no room for them.
pub fn panes(how: &str, count: usize, width: f32, height: f32) -> Vec<Pane> {
    let whole = vec![[0.0, 0.0, width, height]];
    if count < 2 {
        return whole;
    }
    let n = count as f32;
    match how {
        // One above the other, each as wide as the area.
        "horizontal" if height / n >= SMALLEST => (0..count)
            .map(|i| [0.0, i as f32 * height / n, width, height / n])
            .collect(),
        "vertical" if width / n >= SMALLEST => (0..count)
            .map(|i| [i as f32 * width / n, 0.0, width / n, height])
            .collect(),
        "cascade" => {
            let room = (width.min(height) - SMALLEST).max(0.0) / n;
            let step = STEP.min(room);
            let left = step * (n - 1.0);
            (0..count)
                .map(|i| {
                    let at = i as f32 * step;
                    [at, at, width - left, height - left]
                })
                .collect()
        }
        _ => whole,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_fill_the_area_and_stay_in_it() {
        for how in ["horizontal", "vertical", "cascade"] {
            let all = panes(how, 3, 900.0, 600.0);
            assert_eq!(all.len(), 3, "{how}");
            for p in &all {
                assert!(p[2] >= SMALLEST && p[3] >= SMALLEST, "{how}: {p:?}");
                assert!(p[0] + p[2] <= 900.01 && p[1] + p[3] <= 600.01, "{how}");
            }
        }
        let rows = panes("horizontal", 3, 900.0, 600.0);
        assert_eq!(rows[1], [0.0, 200.0, 900.0, 200.0]);
        let columns = panes("vertical", 3, 900.0, 600.0);
        assert_eq!(columns[2], [600.0, 0.0, 300.0, 600.0]);
    }

    #[test]
    fn one_document_or_no_room_is_one_pane() {
        assert_eq!(panes("vertical", 1, 900.0, 600.0).len(), 1);
        assert_eq!(panes("single", 4, 900.0, 600.0).len(), 1);
        assert_eq!(panes("vertical", 10, 900.0, 600.0).len(), 1);
    }
}
