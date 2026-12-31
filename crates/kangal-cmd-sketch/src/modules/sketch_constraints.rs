// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_constraints`: Sketch constraints and Sketch Solving Status.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Place};
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("constraint_dialog")
            .on(SK)
            .create(|_| Box::new(constraint_dialog::ConstraintDialog::default()))
            .order(770),
    );
    r.command(
        Cmd::new("constraint")
            .on(SK)
            .create(|_| Box::new(constraint::PickConstraint::quick()))
            .order(780),
    );
    r.command(
        Cmd::new("contact")
            .on(SK)
            .create(|_| Box::new(constraint::PickConstraint::contact()))
            .order(790),
    );
    r.command(
        Cmd::new("auto_constraint")
            .on(SK)
            .create(|_| Box::new(auto_constrain::AutoConstrain::default()))
            .order(795),
    );
    r.command(
        Cmd::new("fix_together")
            .on(SK)
            .create(|_| Box::new(fix_together::FixTogether::default()))
            .order(797),
    );
    r.command(
        Cmd::new("edit_multi_constraint")
            .on(SK)
            .create(|_| Box::new(edit_dimensions::EditDimensions::default()))
            .order(798),
    );
    r.command(
        Cmd::new("animate_constraint")
            .on(SK)
            .create(|_| Box::new(animate::Animate::default()))
            .order(799),
    );
    r.command(
        Cmd::new("tidy_dimensions")
            .on(SK)
            .create(|cx| Box::new(tidy_sizes::TidySizes::new(cx)))
            .order(801),
    );
    r.command(
        Cmd::new("sketch_other_solutions")
            .on(SK)
            .create(|_| Box::new(other_solutions::OtherSolutions::default()))
            .order(802),
    );
    r.command(
        Cmd::new("sketch_status")
            .on(SK)
            .create(|_| Box::new(sketch_status::SketchStatus::default()))
            .order(840),
    );
    r.group(Group {
        name: "tb_constraint",
        place: Place::Ribbon(SK, "tab_tools"),
        order: 30,
        // Auto Constraint stays in the group's menu: the Sketcher ribbon
        // keeps its calm default (three here).
        large: &["constraint_dialog", "constraint", "contact"],
        small: &[],
    });
    r.item("tb_constraint", 10, "constraint_dialog");
    r.item("tb_constraint", 20, "constraint");
    r.item("tb_constraint", 30, "contact");
    r.item("tb_constraint", 40, "auto_constraint");
    r.item("tb_constraint", 45, "fix_together");
    r.item("tb_constraint", 50, "edit_multi_constraint");
    r.item("tb_constraint", 55, "animate_constraint");
    r.item("tb_constraint", 60, "tidy_dimensions");
    r.item("tb_constraint", 65, "sketch_other_solutions");
    r.item("tb_tools_2d", 10, "sketch_status");
    r.help(crate::help::sketch_constraints::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("f_element_more", "Further elements", ""),
    ("f_element_more_count", "Further elements selected", ""),
    // Reconnect in the Constraint Definition (reconnect.rs).
    (
        "prompt_constraint_definition",
        "Click an element box to put the constraint on another element",
        "Kısıtı başka bir elemana bağlamak için bir eleman kutusuna tıklayın",
    ),
    (
        "prompt_reconnect",
        "Select the element the constraint goes to",
        "Kısıtın bağlanacağı elemanı seçin",
    ),
    ("f_reconnect_state", "Note", "Not"),
    (
        "reconnect_select",
        "Select another element in the sketch",
        "Çizimde başka bir eleman seçin",
    ),
    (
        "err_reconnect",
        "This constraint does not go on that element",
        "Bu kısıt o elemana uygulanamaz",
    ),
    (
        "animate_constraint",
        "Animate Constraint",
        "Kısıtı Canlandır",
    ),
    (
        "animate_constraint_title",
        "Animate Constraint",
        "Kısıtı Canlandır",
    ),
    (
        "prompt_animate_constraint",
        "Choose a dimension, set its first and last value and press Play",
        "Bir ölçü seçin, ilk ve son değerini girin ve Oynat'a basın",
    ),
    ("f_anim_dimensions", "Dimensions", "Ölçüler"),
    ("f_anim_from", "First value", "İlk değer"),
    ("f_anim_to", "Last value", "Son değer"),
    ("f_anim_value", "Value", "Değer"),
    ("f_anim_state", "Note", "Not"),
    ("f_anim_play", "Play", "Oynat"),
    ("f_anim_pause", "Pause", "Duraklat"),
    (
        "f_anim_seconds",
        "Seconds for the range",
        "Aralığın süresi (sn)",
    ),
    ("f_anim_way", "At the end", "Sonunda"),
    ("anim_once", "Stop", "Dur"),
    ("anim_again", "Start again", "Baştan başla"),
    ("anim_to_and_fro", "Go back and forth", "Gidip gel"),
    ("f_anim_back", "Step back", "Bir adım geri"),
    ("f_anim_forward", "Step forward", "Bir adım ileri"),
    (
        "f_anim_steps",
        "Steps in the range",
        "Aralıktaki adım sayısı",
    ),
    (
        "f_anim_reset",
        "Back to its own value",
        "Kendi değerine dön",
    ),
    ("f_anim_keep", "Keep this value", "Bu değeri tut"),
    (
        "anim_stuck",
        "The sketch cannot go further with this dimension",
        "Çizim bu ölçüyle daha ileri gidemiyor",
    ),
    ("edit_multi_constraint", "Edit Multi-Constraint", ""),
    ("edit_multi_constraint_title", "Edit Multi-Constraint", ""),
    (
        "prompt_edit_multi_constraint",
        "Choose a dimension and type its value; OK solves all new values together",
        "",
    ),
    ("f_dimensions", "Dimensions (value before)", ""),
    ("f_restore", "Restore this value", ""),
    ("f_restore_all", "Restore all values", ""),
    (
        "no_dimensions",
        "The sketch has no dimension to edit here.",
        "",
    ),
    (
        "err_dimensions_together",
        "The sketch cannot take these values together; nothing was changed",
        "",
    ),
    // A size the sketch has already by its others
    ("constraint_surplus", "A size too many becomes", ""),
    ("surplus_read_only", "Read-only", ""),
    ("surplus_size", "A size", ""),
    (
        "prompt_constraint_surplus",
        "The other sizes give this one already: it is read-only unless you choose A size. Click where its value goes",
        "",
    ),
    // Sides of circles a distance is measured from
    ("constraint_circles", "Circles measured from", ""),
    ("circle_centre", "Centre", ""),
    ("circle_near", "Nearest side", ""),
    ("circle_far", "Farthest side", ""),
    ("f_angle_sector", "Angle", ""),
    ("f_angle_between", "Between the lines as they run", ""),
    (
        "f_angle_beside",
        "The one beside it (180 degrees less it)",
        "",
    ),
    ("f_tolerance", "Tolerance", ""),
    ("f_tolerance_upper", "Upper deviation", ""),
    ("f_tolerance_lower", "Lower deviation", ""),
    (
        "err_tolerance_order",
        "The upper deviation is below the lower one",
        "",
    ),
    ("ac_symmetry", "Symmetry lines", ""),
    ("f_arc_measure", "Measured", ""),
    ("f_arc_along", "Along the arc", ""),
    ("f_arc_chord", "Straight between its ends", ""),
    ("f_circle_side_1", "First circle from", ""),
    ("f_circle_side_2", "Second circle from", ""),
    ("tb_constraint", "CONSTRAINTS", "KISITLAR"),
    (
        "constraint_dialog",
        "Constraints Defined in Dialog Box",
        "İletişim Kutusunda Tanımlı Kısıtlar",
    ),
    (
        "constraint_dialog_title",
        "Constraint Definition",
        "Kısıt Tanımı",
    ),
    ("constraint", "Constraint", "Kısıt"),
    ("contact", "Contact Constraint", "Temas Kısıtı"),
    ("auto_constraint", "Auto Constraint", ""),
    ("auto_constraint_title", "Auto Constraint", ""),
    ("fix_together", "Fix Together", "Fix Together"),
    (
        "fix_together_title",
        "Fix Together Definition",
        "Fix Together Definition",
    ),
    ("ft_elements", "Elements", "Elements"),
    ("ft_count", "Elements", "Elements"),
    (
        "prompt_fix_together",
        "Select the elements to fix together, then press OK",
        "Select the elements to fix together, then press OK",
    ),
    ("ac_elements", "Elements to be constrained", ""),
    ("ac_count", "Elements", ""),
    ("ac_tolerance", "Tolerance", ""),
    ("ac_references", "Reference elements", "Reference elements"),
    ("ac_mode", "Constraint mode", "Constraint mode"),
    ("ac_chained", "Chained", "Chained"),
    ("ac_stacked", "Stacked", "Stacked"),
    (
        "prompt_auto_constraint",
        "Select the elements to constrain, then press OK",
        "",
    ),
    (
        "prompt_constraint_dialog",
        "Choose the constraints to apply",
        "Uygulanacak kısıtları seçin",
    ),
    (
        "sketch_status",
        "Sketch Solving Status",
        "Sketch Çözüm Durumu",
    ),
    (
        "sketch_status_title",
        "Sketch Solving Status",
        "Sketch Çözüm Durumu",
    ),
    (
        "prompt_sketch_status",
        "The status of the sketch; choose a clash or a motion to deal with it",
        "",
    ),
    ("f_clash", "Clashing constraints", ""),
    ("f_clash_state", "Clashes", ""),
    (
        "clash_not_found",
        "No solution was found from this drawing, but no set of constraints was found that clashes. Undo the last change, or move the elements nearer to where they belong.",
        "",
    ),
    ("f_clash_fit", "Set to the Value that Fits", ""),
    ("f_clash_read_only", "Make It Read-only", ""),
    ("f_clash_take_out", "Take It Out", ""),
    ("err_clash_choose", "Choose a constraint in the list first.", ""),
    (
        "err_clash_formula",
        "A formula gives this dimension: change the formula, or make the dimension read-only.",
        "",
    ),
    ("f_motions", "What is still free", ""),
    ("f_motion_place", "Place in the swing", ""),
    ("f_motion_play", "Show It Move", ""),
    ("f_motion_pause", "Pause", ""),
    ("f_motion_hold", "Add the Dimension that Holds It", ""),
    ("err_motion_choose", "Choose a motion in the list first.", ""),
    ("motion_along_h", "Moves along H", ""),
    ("motion_along_v", "Moves along V", ""),
    ("motion_shift", "Moves in one direction", ""),
    ("motion_turn", "Turns", ""),
    ("motion_length", "Changes its length", ""),
    ("motion_radius", "Changes its radius", ""),
    ("motion_angle", "Changes its angle", ""),
    ("motion_shape", "Changes its shape", ""),
    ("tidy_dimensions", "Tidy Dimensions", ""),
    ("tidy_dimensions_title", "Tidy Dimensions", ""),
    (
        "prompt_tidy_dimensions",
        "Click OK to put the dimensions in rows around the sketch",
        "",
    ),
    ("td_spacing", "Distance between rows", ""),
    ("td_all", "Also those placed by hand", ""),
    ("err_tidy_nothing", "There is no dimension to place.", ""),
    ("sketch_other_solutions", "Other Solutions", ""),
    ("sketch_other_solutions_title", "Other Solutions", ""),
    (
        "prompt_other_solutions",
        "Select the element that should lie on another side",
        "",
    ),
    (
        "prompt_other_solutions_page",
        "Page through the solutions; OK takes the one shown",
        "",
    ),
    ("os_element", "Element", ""),
    ("os_place", "Solution", ""),
    ("os_next", "Next", ""),
    ("os_back", "Previous", ""),
    ("err_other_choose", "Select an element first.", ""),
    (
        "err_other_none",
        "The constraints of this element allow no other place.",
        "",
    ),
    ("f_status", "Status", "Durum"),
    ("f_dof", "Degrees of freedom", "Serbestlik derecesi"),
    ("f_redundant", "Redundant constraints", "Fazlalık kısıtlar"),
    (
        "f_conflicting",
        "Conflicting constraints",
        "Çelişen kısıtlar",
    ),
    ("f_closed_profiles", "Closed profiles", "Kapalı profiller"),
    ("f_open_ends", "Open ends", "Açık uçlar"),
    ("status_under", "Under-Constrained", "Eksik Kısıtlı"),
    ("status_iso", "Iso-Constrained", "Tam Kısıtlı"),
    ("status_over", "Over-Constrained", "Fazla Kısıtlı"),
    ("status_inconsistent", "Inconsistent", "Tutarsız"),
    (
        "err_no_sketch",
        "There is no sketch being edited.",
        "Düzenlenen bir sketch yok.",
    ),
];
