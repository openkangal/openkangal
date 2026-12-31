// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Exploded View in Steps (docs/design/taking-apart.md).

use super::{en, Dev, Text, ToolHelp, NONE};

/// Said with the inputs of Sectioning.
pub(super) const HELD_SECTIONS: Text = en("More: Picture of the cut says whether the outlines follow the plane and the parts, are made anew on a click, or are held. The last two are hatched, and the view says held, up to date or out of date beside them; the areas and the DXF are those shown. Make Anew takes the cut as it is now; Keep This Section takes the picture into the file. The view cut open always follows the plane.");

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_taking_apart",
    summary: en("Takes a product apart step by step and puts it together again, as a film with a slider. The steps are kept with the product by name; the components stay where they are."),
    when: en("To show in which order something is put together, or to look at its parts one by one without moving them for good."),
    steps: &[
        en("Click Exploded View in Steps, then Find the Order: the parts go off one after the other, the one first that is free and soonest out of its neighbours."),
        en("Or press Add a Step, select the parts that go together, and give the direction and the distance."),
        en("For a part that has to be moved and turned to come out: Add a Step, select the part, and press Find a Way Out. The steps found take the place of that step."),
        en("Move the slider, or press Take Apart and Put Together."),
        en("OK keeps the steps. The row in the tree opens them again."),
    ],
    inputs: &[
        en("Steps: a chosen step can be changed, moved up or removed; the parts are shown where it leaves them."),
        en("Parts: components, or a sub-product of the product's own with all below it. A sub-product that is a file of its own goes as one part."),
        en("Direction: an axis of the product, or an axis, edge or face of a part. Other Way turns it round."),
        en("Distance and Seconds of the step."),
        en("Show the paths: a line from each part's place to where it ends."),
        en("Turn: how far the parts turn in a step of a way out."),
        en("Gap: how far a found order or way leaves parts from each other; 0 takes a tenth of the product."),
        en("Overlap a way out lets through: parts that touch, or are in each other by no more than this, are not in each other's way; 0 takes 0.1 mm, less for a thin part."),
    ],
    creates: en("A named exploded view in the product. It moves nothing: placements, constraints, lists and drawings stay as they are."),
    shortcuts: NONE,
    tips: en("Find the Order tries straight ways only, along the axes of the product and of threads. Parts that must be tilted to come out are named as locking each other. Find a Way Out tries moves and turns for up to 30 s; between its steps nothing is jumped over, but when it finds none that is no proof that there is none. It starts from where the steps before leave the parts, and takes parts as stiff. A screw in its thread overlaps it: draw it out along its axis, or let that much overlap through. A screw in its thread does not count as in the way along its axis. Fixed components stay. Explode, on the other hand, moves the components themselves."),
    dev: Dev {
        code: "commands::taking_apart::TakingApart; taking_apart::{Explosion, order::find, blocks::blocks, way::way_out}",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/taking_apart.rs",
            "crates/kangal-model/src/taking_apart/mod.rs",
            "crates/kangal-model/src/taking_apart/order.rs",
            "crates/kangal-model/src/taking_apart/blocks.rs",
            "crates/kangal-cmd-assembly/src/commands/way_out.rs",
            "crates/kangal-model/src/taking_apart/way/mod.rs",
            "crates/kangal-model/src/taking_apart/way/search.rs",
        ],
        events: "run; press (f_apart_find, f_apart_way, f_apart_add, f_apart_play, f_apart_together, f_apart_pause, f_apart_turn, f_apart_up, f_apart_drop, f_apart_new, f_apart_delete); select row (f_apart_kept, f_apart_steps); click (parts, element); set_field (f_apart_time Slider, f_apart_axis, f_apart_by, f_apart_seconds, f_apart_angle, f_apart_paths, f_apart_gap, f_apart_contact); set_text (f_apart_name); ok / cancel",
        data: "product::Product::explosions (Explosion { id, name, steps: Step { parts, along, by, seconds, turn }, with })",
        kernel: "parallel::map",
        tests: &[
            "crates/kangal-model/src/taking_apart/tests.rs::a_stack_comes_off_from_the_top_and_goes_together_backwards",
            "crates/kangal-commands/tests/assembly/session_looks_tests.rs::a_product_taken_apart_stays_as_it_is",
            "crates/kangal-model/src/taking_apart/way/tests.rs::a_bar_gets_through_an_opening_it_passes_only_turned",
            "crates/kangal-commands/tests/assembly/session_way_out_tests.rs::a_part_finds_its_way_out_and_it_is_kept",
        ],
        notes: &["docs/design/taking-apart.md", "docs/design/way-out.md", "docs/format/kproduct.md"],
    },
}];
