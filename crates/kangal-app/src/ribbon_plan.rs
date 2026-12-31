// SPDX-License-Identifier: AGPL-3.0-or-later
//! How toolbars are laid out in the room a dock has: pure functions, tested
//! for any number of toolbars, pins and sizes.
//!
//! **The ribbon** ([`plan_ribbon`]) degrades step by step, so a narrower
//! window loses as little as possible: first the columns of small buttons go
//! (the group with the most columns loses one, the right-most of equals
//! first, down to none); then its groups show fewer large
//! buttons (the group with the most loses one, the right-most of equals
//! first, down to [`MIN_LARGE`]); then they go down to one large button; then
//! a group shows its name alone where that is narrower than its name under
//! one button (so a narrow window keeps its icons); then the groups that
//! still do not fit move into an overflow menu, right-most first. Every
//! command stays in its group's menu. The workbench button and the finish
//! button always stay. The ribbon holds whatever toolbars the user docked
//! there, in their order, none included.
//!
//! **A row or column of toolbars** (the bottom bar, the side docks, a
//! floating toolbar; [`plan_strip`]) shows whole toolbars from the start
//! while they fit; the last ones go into an overflow menu ("..."). Nothing
//! is clipped and nothing overlaps.

/// Large buttons a group keeps before groups go down to one.
pub const MIN_LARGE: usize = 2;

/// One group: how wide its parts are and how many commands are pinned.
#[derive(Clone, Copy, Debug)]
pub struct GroupWidths {
    /// The name under the icons (small text, with arrow and padding).
    pub name: f32,
    /// The name alone, when the group shows no icons (normal text).
    pub compact: f32,
    /// Items pinned as large buttons (a family counts as one).
    pub pinned: usize,
    /// Items shown as small buttons beside the large ones.
    pub small: usize,
    /// A compact group (a palette): the width of its small toggles,
    /// whatever `pinned` says; it shows them all or its name only.
    pub fixed: Option<f32>,
}

/// Everything that decides the ribbon's layout.
#[derive(Clone, Debug)]
pub struct RibbonWidths {
    pub chip: f32,
    pub separator: f32,
    pub finish: f32,
    pub overflow: f32,
    /// Size of a large button and the gap between two.
    pub tool: f32,
    pub gap: f32,
    /// Size of a small button, and how many are stacked in a column.
    pub small_tool: f32,
    pub small_rows: usize,
    /// The toolbars docked in the ribbon, in order.
    pub groups: Vec<GroupWidths>,
    /// The overflow menu is there anyway: it holds groups set aside.
    pub always_more: bool,
    pub available: f32,
}

/// The chosen ribbon layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonPlan {
    /// Large buttons shown per group; 0 (and no small ones) means its name
    /// only.
    pub large: Vec<usize>,
    /// Small buttons shown per group.
    pub small: Vec<usize>,
    /// How many of the groups are shown; the rest are in the overflow menu.
    pub shown: usize,
}

impl RibbonWidths {
    /// The width of a group showing `large` buttons and no small ones (0:
    /// its name only).
    pub fn group(&self, g: &GroupWidths, large: usize) -> f32 {
        self.group_with(g, large, 0)
    }

    /// Columns `small` buttons take.
    pub fn columns(&self, small: usize) -> usize {
        small.div_ceil(self.small_rows.max(1))
    }

    /// The width of `large` large buttons and `small` small ones side by
    /// side (the small ones in columns), without the name.
    pub fn icons(&self, large: usize, small: usize) -> f32 {
        let n = large as f32;
        let big = if large > 0 {
            n * self.tool + (n - 1.0) * self.gap
        } else {
            0.0
        };
        let cols = self.columns(small) as f32;
        let little = if small > 0 {
            cols * self.small_tool + (cols - 1.0) * self.gap
        } else {
            0.0
        };
        let between = if large > 0 && small > 0 {
            self.gap
        } else {
            0.0
        };
        big + between + little
    }

    /// The width of a group showing `large` and `small` buttons (none of
    /// either: its name only).
    pub fn group_with(&self, g: &GroupWidths, large: usize, small: usize) -> f32 {
        if large == 0 && small == 0 {
            return g.compact;
        }
        g.name.max(g.fixed.unwrap_or(self.icons(large, small)))
    }

    /// The width `plan` needs.
    pub fn used(&self, plan: &RibbonPlan) -> f32 {
        let sep = self.separator;
        let groups: f32 = self.groups[..plan.shown]
            .iter()
            .zip(plan.large.iter().zip(&plan.small))
            .map(|(g, (&k, &m))| self.group_with(g, k, m) + sep)
            .sum();
        let overflow = if plan.shown < self.groups.len() || self.always_more {
            self.overflow + sep
        } else {
            0.0
        };
        self.chip + sep + self.finish + groups + overflow
    }

    fn fits(&self, plan: &RibbonPlan) -> bool {
        self.used(plan) <= self.available
    }
}

/// Takes one large button from the group with the most above `floor` (the
/// right-most of equals); false when none has more than `floor`.
fn drop_one(large: &mut [usize], floor: usize) -> bool {
    let most = large.iter().copied().max().unwrap_or(0);
    if most <= floor {
        return false;
    }
    let i = large.iter().rposition(|&k| k == most).expect("a maximum");
    large[i] -= 1;
    true
}

/// Takes one column of small buttons from the group with the most columns
/// (the right-most of equals); false when none has any.
fn drop_column(w: &RibbonWidths, small: &mut [usize]) -> bool {
    let cols: Vec<usize> = small.iter().map(|&m| w.columns(m)).collect();
    let most = cols.iter().copied().max().unwrap_or(0);
    if most == 0 {
        return false;
    }
    let i = cols.iter().rposition(|&c| c == most).expect("a maximum");
    small[i] = (most - 1) * w.small_rows.max(1);
    small[i] = small[i].min(w.groups[i].small);
    true
}

/// The first ribbon layout that fits, degrading as the module documentation
/// says. Below the last step nothing fits and the ribbon is clipped.
pub fn plan_ribbon(w: &RibbonWidths) -> RibbonPlan {
    let n = w.groups.len();
    let mut plan = RibbonPlan {
        large: w.groups.iter().map(|g| g.pinned).collect(),
        small: w
            .groups
            .iter()
            .map(|g| if g.fixed.is_some() { 0 } else { g.small })
            .collect(),
        shown: n,
    };
    loop {
        if w.fits(&plan) {
            return plan;
        }
        if !drop_column(w, &mut plan.small) {
            break;
        }
    }
    for floor in [MIN_LARGE, 1] {
        loop {
            if w.fits(&plan) {
                return plan;
            }
            if !drop_one(&mut plan.large, floor) {
                break;
            }
        }
    }
    // Each group as narrow as it gets: one button, or its name alone where
    // that is narrower (a group with nothing pinned has only its name).
    for (k, g) in plan.large.iter_mut().zip(&w.groups) {
        if g.pinned == 0 || g.compact < w.group(g, 1) {
            *k = 0;
        }
    }
    if w.fits(&plan) {
        return plan;
    }
    // As many of them as fit, the rest in the overflow menu.
    while plan.shown > 0 {
        plan.shown -= 1;
        if w.fits(&plan) {
            break;
        }
    }
    plan
}

/// A row or column of toolbars: each toolbar's length along the dock (grip,
/// icons and menu arrow), the separator between two, the overflow button.
#[derive(Clone, Debug)]
pub struct StripWidths {
    pub lengths: Vec<f32>,
    pub separator: f32,
    pub overflow: f32,
    pub available: f32,
}

impl StripWidths {
    /// The length the first `shown` toolbars need, with the overflow button
    /// (and its separator) when some are left over.
    pub fn used(&self, shown: usize) -> f32 {
        let shown = shown.min(self.lengths.len());
        let bars: f32 = self.lengths[..shown].iter().sum();
        let gaps = shown.saturating_sub(1) as f32 * self.separator;
        let overflow = if shown < self.lengths.len() {
            self.overflow + if shown > 0 { self.separator } else { 0.0 }
        } else {
            0.0
        };
        bars + gaps + overflow
    }
}

/// How many toolbars of a row or column are shown, from the start; the rest
/// go into the overflow menu. As many as fit; all of them when they do.
pub fn plan_strip(w: &StripWidths) -> usize {
    let n = w.lengths.len();
    (0..=n)
        .rev()
        .find(|&k| w.used(k) <= w.available)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(name: f32, pinned: usize) -> GroupWidths {
        GroupWidths {
            name,
            compact: name + 10.0,
            pinned,
            small: 0,
            fixed: None,
        }
    }

    /// Widths close to the real ribbon's (Sketcher, 1280 points).
    fn ribbon(groups: Vec<GroupWidths>, available: f32) -> RibbonWidths {
        RibbonWidths {
            chip: 78.0,
            separator: 17.0,
            finish: 130.0,
            overflow: 30.0,
            tool: 40.0,
            gap: 2.0,
            small_tool: 19.0,
            small_rows: 2,
            groups,
            always_more: false,
            available,
        }
    }

    /// The Sketcher: CREATE, MODIFY (simulated, 11 commands, 6 pinned),
    /// CONSTRAINTS, SKETCH PALETTE, INSPECT, with the default pins.
    fn sketcher_with_modify(available: f32) -> RibbonWidths {
        ribbon(
            vec![
                group(62.0, 5),
                group(60.0, 6),
                group(95.0, 3),
                group(105.0, 4),
                group(58.0, 1),
            ],
            available,
        )
    }

    #[test]
    fn the_sketcher_with_five_groups_shows_icons_in_every_group_at_1280() {
        // The ribbon gets the window's width less the panel margins.
        let w = sketcher_with_modify(1280.0 - 16.0);
        let plan = plan_ribbon(&w);
        assert_eq!(plan.shown, 5, "{plan:?}");
        assert!(plan.large.iter().all(|&k| k >= 1), "{plan:?}");
        // Five groups of six or more pinned: still icons everywhere.
        let six = ribbon(vec![group(80.0, 6); 5], 1280.0 - 16.0);
        let plan = plan_ribbon(&six);
        assert_eq!(plan.shown, 5, "{plan:?}");
        assert!(plan.large.iter().all(|&k| k >= 1), "{plan:?}");
        assert!(six.used(&plan) <= six.available);
    }

    #[test]
    fn groups_set_aside_keep_room_for_the_overflow_menu() {
        let mut w = ribbon(vec![group(80.0, 3); 3], 3000.0);
        let plan = plan_ribbon(&w);
        let needs = w.used(&plan);
        w.available = needs;
        assert_eq!(plan_ribbon(&w), plan);
        w.always_more = true;
        assert_eq!(w.used(&plan), needs + w.overflow + w.separator);
        let narrower = plan_ribbon(&w);
        // The menu takes 47 points and a button gives back 42: two go.
        assert_eq!((narrower.shown, &narrower.large), (3, &vec![3, 2, 2]));
        assert!(w.used(&narrower) <= w.available);
        let mut one_more = narrower.clone();
        one_more.large[1] += 1;
        assert!(w.used(&one_more) > w.available, "no button goes in vain");
        // With room for all of it nothing goes.
        w.available = needs + w.overflow + w.separator;
        assert_eq!(plan_ribbon(&w), plan);
    }

    #[test]
    fn the_plan_degrades_one_step_at_a_time() {
        let w = |available| sketcher_with_modify(available);
        // Everything fits.
        let full = plan_ribbon(&w(3000.0));
        assert_eq!(full.large, vec![5, 6, 3, 4, 1]);
        // A little narrower: the largest group, right-most first, loses one.
        let need = w(0.0).used(&full);
        let one_less = plan_ribbon(&w(need - 1.0));
        assert_eq!(one_less.large, vec![5, 5, 3, 4, 1]);
        let two_less = plan_ribbon(&w(need - 50.0));
        assert_eq!(two_less.large, vec![5, 4, 3, 4, 1]);
        // The order of steps, as the width shrinks: fewer icons down to the
        // minimum, then one icon, then overflow; the groups that stay keep an
        // icon.
        let mut last_shown = usize::MAX;
        let mut last_icons = usize::MAX;
        let mut seen_overflow = false;
        for available in (300..=3000).rev().step_by(5) {
            let p = plan_ribbon(&w(available as f32));
            let icons: usize = p.large.iter().sum();
            assert!(p.shown <= last_shown, "{available}: {p:?}");
            if p.shown == last_shown {
                assert!(icons <= last_icons, "{available}: {p:?}");
            }
            // A group goes below the minimum only when every group is at it.
            if p.large
                .iter()
                .zip(&full.large)
                .any(|(&k, &n)| k < n.min(MIN_LARGE))
            {
                assert!(
                    p.large
                        .iter()
                        .zip(&full.large)
                        .all(|(&k, &n)| k <= n.min(MIN_LARGE)),
                    "{available}: {p:?}"
                );
            }
            assert!(p.large.iter().all(|&k| k >= 1), "{available}: {p:?}");
            if p.shown < 5 {
                seen_overflow = true;
                assert!(p.large.iter().all(|&k| k == 1), "{available}: {p:?}");
            }
            last_shown = p.shown;
            last_icons = icons;
        }
        assert!(seen_overflow);
    }

    /// The regrouped Sketcher: items instead of commands (a family counts as
    /// one large button), four, three and three of them, a compact palette of
    /// fixed width and one inspect button.
    fn regrouped(available: f32) -> RibbonWidths {
        let palette = GroupWidths {
            fixed: Some(64.0),
            ..group(105.0, 1)
        };
        ribbon(
            vec![
                group(62.0, 4),
                group(60.0, 3),
                group(95.0, 3),
                palette,
                group(58.0, 1),
            ],
            available,
        )
    }

    #[test]
    fn the_regrouped_sketcher_shows_every_item_at_1280_and_degrades_calmly() {
        let w = regrouped(1280.0 - 16.0);
        let plan = plan_ribbon(&w);
        assert_eq!(plan.shown, 5, "{plan:?}");
        assert_eq!(
            plan.large,
            vec![4, 3, 3, 1, 1],
            "nothing is dropped at 1280"
        );
        // The palette is one slot of its fixed width: never narrower than it,
        // and it never counts as several buttons.
        let palette = &w.groups[3];
        assert!(w.group(palette, 1) >= 64.0 && w.group(palette, 1) <= 105.0);
        // At 1024 nothing is dropped either now that SELECT and FILTER are in
        // the bottom bar; at 800 every group still shows icons.
        let at_1024 = plan_ribbon(&regrouped(1024.0 - 16.0));
        assert_eq!(at_1024.large, vec![4, 3, 3, 1, 1], "{at_1024:?}");
        let at_800 = plan_ribbon(&regrouped(800.0 - 16.0));
        assert_eq!(at_800.shown, 5);
        assert!(at_800.large.iter().all(|&k| k >= 1), "{at_800:?}");
    }

    #[test]
    fn an_empty_ribbon_and_a_ribbon_with_docked_selection_groups_plan_too() {
        // No toolbar in the ribbon: the workbench and finish buttons only.
        let none = ribbon(vec![], 300.0);
        let plan = plan_ribbon(&none);
        assert_eq!(
            plan,
            RibbonPlan {
                large: vec![],
                small: vec![],
                shown: 0
            }
        );
        assert!(none.used(&plan) <= none.available);
        // SELECT and FILTER docked into the ribbon are groups like the others.
        let mut groups = regrouped(0.0).groups;
        groups.extend([group(60.0, 2), group(55.0, 4)]);
        let w = ribbon(groups, 1280.0 - 16.0);
        let plan = plan_ribbon(&w);
        assert_eq!(plan.shown, 7);
        assert!(w.used(&plan) <= w.available);
    }

    #[test]
    fn items_and_a_fixed_group_never_overlap_or_clip_between_520_and_2400() {
        for available in (520..=2400).rev().step_by(8) {
            let w = regrouped(available as f32);
            let plan = plan_ribbon(&w);
            let floor = w.chip + w.separator + w.finish + w.overflow + w.separator;
            if floor <= w.available {
                assert!(w.used(&plan) <= w.available, "{available}: {plan:?}");
            }
            // The palette is shown whole or by its name, never in between.
            if plan.shown > 3 {
                assert!(plan.large[3] <= 1, "{available}: {plan:?}");
            }
        }
    }

    /// Never more than the width, for any number of groups, pins and widths,
    /// as long as the fixed parts fit; and no room is left unused.
    #[test]
    fn the_plan_never_overflows_and_uses_the_room_it_has() {
        for groups in [0, 1, 3, 5, 8, 20] {
            for pinned in [0, 1, 3, 6, 14] {
                let list: Vec<_> = (0..groups)
                    .map(|i| group(50.0 + 13.0 * (i % 4) as f32, (pinned + i) % 15))
                    .collect();
                for available in (300..=2400).step_by(10) {
                    let w = ribbon(list.clone(), available as f32);
                    let plan = plan_ribbon(&w);
                    let context = format!("{groups} groups, {pinned} pins, {available}: {plan:?}");
                    let floor = w.chip + w.separator + w.finish + w.overflow + w.separator;
                    if floor <= w.available {
                        assert!(w.used(&plan) <= w.available, "{context}");
                    }
                    assert_eq!(plan.large.len(), groups);
                    for (k, g) in plan.large.iter().zip(&w.groups) {
                        assert!(*k <= g.pinned, "{context}");
                    }
                    // Room for one more group from the overflow menu means
                    // it would have been shown.
                    if plan.shown < groups {
                        let mut more = plan.clone();
                        more.shown += 1;
                        assert!(!w.fits(&more), "{context}");
                    }
                }
            }
        }
    }

    /// Part Design: SKETCHER, REFERENCE, CREATE (four large, six small), MODIFY
    /// (four large, two small), TRANSFORMATION, BODIES, INSPECT; widths near
    /// the real ones.
    fn part_design(available: f32) -> RibbonWidths {
        let small = |name, pinned, small| GroupWidths {
            small,
            ..group(name, pinned)
        };
        ribbon(
            vec![
                group(80.0, 1),
                group(85.0, 4),
                small(62.0, 4, 6),
                small(62.0, 4, 2),
                group(120.0, 3),
                group(62.0, 3),
                group(62.0, 2),
            ],
            available,
        )
    }

    #[test]
    fn small_buttons_go_first_one_column_at_a_time_and_never_more_than_pinned() {
        let full = plan_ribbon(&part_design(3000.0));
        assert_eq!(full.small, vec![0, 0, 6, 2, 0, 0, 0]);
        assert_eq!(full.large, vec![1, 4, 4, 4, 3, 3, 2]);
        let need = part_design(0.0).used(&full);
        // A little narrower: CREATE (three columns) loses its last column.
        let p = plan_ribbon(&part_design(need - 1.0));
        assert_eq!(p.small, vec![0, 0, 4, 2, 0, 0, 0]);
        assert_eq!(p.large, full.large);
        // Columns go until none is left before any large button goes.
        let mut seen_large_drop = false;
        for available in (300..=need as usize).rev().step_by(3) {
            let w = part_design(available as f32);
            let p = plan_ribbon(&w);
            if p.large.iter().zip(&full.large).any(|(k, n)| k < n) {
                seen_large_drop = true;
                assert!(p.small.iter().all(|&m| m == 0), "{available}: {p:?}");
            }
            for (m, g) in p.small.iter().zip(&w.groups) {
                assert!(*m <= g.small, "{available}: {p:?}");
            }
            let floor = w.chip + w.separator + w.finish + w.overflow + w.separator;
            if floor <= w.available {
                assert!(w.used(&p) <= w.available, "{available}: {p:?}");
            }
        }
        assert!(seen_large_drop);
        // Two small buttons are one column; an odd count rounds up.
        let w = part_design(0.0);
        assert_eq!(w.columns(2), 1);
        assert_eq!(w.columns(5), 3);
        assert_eq!(
            w.icons(4, 6),
            4.0 * 40.0 + 3.0 * 2.0 + 2.0 + 3.0 * 19.0 + 2.0 * 2.0
        );
        assert_eq!(w.icons(0, 1), 19.0);
        // A group with only small buttons is not its name alone.
        let only_small = GroupWidths {
            small: 3,
            ..group(40.0, 0)
        };
        assert!(w.group_with(&only_small, 0, 3) >= 40.0);
        assert_eq!(w.group_with(&only_small, 0, 0), only_small.compact);
    }

    fn strip(lengths: Vec<f32>, available: f32) -> StripWidths {
        StripWidths {
            lengths,
            separator: 9.0,
            overflow: 24.0,
            available,
        }
    }

    #[test]
    fn a_strip_shows_everything_that_fits_and_overflows_the_last_ones() {
        // The default bottom bar: SELECT, FILTER, VIEW.
        let bar = vec![94.0, 158.0, 510.0];
        assert_eq!(plan_strip(&strip(bar.clone(), 1260.0)), 3);
        let all = strip(bar.clone(), 0.0).used(3);
        assert_eq!(plan_strip(&strip(bar.clone(), all)), 3, "exactly enough");
        // One point less: VIEW goes into the overflow menu, SELECT and FILTER
        // stay.
        assert_eq!(plan_strip(&strip(bar.clone(), all - 1.0)), 2);
        // Not even the first one: only the overflow button.
        assert_eq!(plan_strip(&strip(bar.clone(), 60.0)), 0);
        // Empty: nothing, no overflow.
        assert_eq!(plan_strip(&strip(vec![], 10.0)), 0);
        assert_eq!(strip(vec![], 10.0).used(0), 0.0);
    }

    /// For any number of toolbars and any room: the shown ones and the
    /// overflow button fit (never clipped, never overlapping the next
    /// thing), one more would not, and the shown ones are a prefix.
    #[test]
    fn a_strip_never_overflows_and_uses_the_room_it_has() {
        for count in [0usize, 1, 2, 3, 5, 9, 20] {
            for base in [20.0f32, 64.0, 150.0, 480.0] {
                let lengths: Vec<f32> = (0..count).map(|i| base + 17.0 * (i % 5) as f32).collect();
                for available in (0..=1600).step_by(7) {
                    let w = strip(lengths.clone(), available as f32);
                    let shown = plan_strip(&w);
                    let context = format!("{count} x {base}, {available}: {shown}");
                    assert!(shown <= count, "{context}");
                    if w.overflow <= w.available || count == 0 {
                        assert!(w.used(shown) <= w.available, "{context}");
                    }
                    if shown < count {
                        assert!(w.used(shown + 1) > w.available, "{context}");
                    }
                }
            }
        }
    }
}
