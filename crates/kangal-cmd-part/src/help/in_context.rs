// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `in_context`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "external_links",
        summary: en("Lists what the part took from other parts of a product, how each copy stands to its source, and lets it follow, keep its place or forget the source."),
        when: en("When a part was made inside a product and you want to know whether it is up to date, or to hold it while the other part still changes."),
        steps: &[
            en("Click External References in the part."),
            en("Click a row; the copy is marked in the view. Choose what becomes of it."),
            en("Click OK."),
        ],
        inputs: &[
            en("State: the worst there is among the rows, in one sentence."),
            en("Taken from other parts: each copy with what it does, how it stands to its source, the day it was taken and the name it is offered by."),
            en("This one: Follows its source; Keeps its place, also when the source moves; or Forget the source, which leaves an ordinary element under Isolated External References."),
            en("The Same for All: every row does what this one does."),
            en("The ring: the way by which following the source would come back to this part."),
        ],
        creates: en("Nothing new. The choice is kept with the copy in the part. One undo step."),
        shortcuts: en("A failed copy can also be isolated in the update window."),
        tips: en("Sources are looked at only while the product and the other part are open; otherwise the row says so and gives the day of the last copy. A copy that follows again moves at once, and so does all that stands on it. A copy that keeps its place never fails, also when its source is gone."),
        dev: Dev {
            code: "commands::external_links (ExternalLinksCommand); in_context (LinkState, cut); workspace_in_context (sync_externals); workspace_link_rings (link_rings)",
            files: &[
                "crates/kangal-cmd-part/src/commands/external_links.rs",
                "crates/kangal-model/src/in_context.rs",
                "crates/kangal-model/src/in_context/copied.rs",
                "crates/kangal-core/src/workspace_in_context.rs",
                "crates/kangal-core/src/workspace_link_rings.rs",
            ],
            events: "run; select_row f_links_list; set_field f_links_way (Choice: 0 follow, 1 keep, 2 cut); press f_links_all; ok / cancel",
            data: "in_context::Link { frozen, taken, offer, .. } of explicit points, lines, planes and of DatumShape",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/assembly/session_links_tests.rs::a_copy_that_keeps_its_place_says_that_the_source_moved",
                "crates/kangal-commands/tests/assembly/session_links_tests.rs::a_ring_through_a_place_is_not_followed",
            ],
            notes: &["docs/design/in-context.md"],
        },
    },
    ToolHelp {
        id: "offered_elements",
        summary: en("Gives faces, edges, vertices and reference elements of the part a name for others. What another part takes by that name is found again also when this part is replaced by another one."),
        when: en("For a part others are built on, or one that will be swapped: a motor, a bearing, a purchased part. Also for a part that holds nothing but planes and sketches for the others."),
        steps: &[
            en("Click Offered Elements and select a face, an edge, a vertex, or a plane, line, point or sketch in the tree."),
            en("Type a name and click Offer It. Go on with the next."),
            en("Click OK."),
        ],
        inputs: &[
            en("Element: what gets the name. A click on the box empties it."),
            en("Name: no two of a part are the same. A reference element proposes its own."),
            en("Offered: the names, with what they are for. One whose element is gone is marked."),
            en("What It Is For: a few words for whoever takes it."),
            en("Others May Take Only These: nothing else of the part can be picked from another part of a product."),
        ],
        creates: en("A list kept in the part; no geometry. One undo step."),
        shortcuts: en("OK also offers the element in the box when it has a name."),
        tips: en("After Replace Component a copy looks for the same name in the new part. When the name stands for another kind of element there, the copy fails and says so; it never takes something else in silence. Only copies made while the element was offered know its name."),
        dev: Dev {
            code: "commands::offered_elements (OfferedElementsCommand); in_context (Offers); workspace_in_context (link_copy)",
            files: &[
                "crates/kangal-cmd-part/src/commands/offered_elements.rs",
                "crates/kangal-model/src/in_context/offers.rs",
                "crates/kangal-core/src/workspace_in_context.rs",
            ],
            events: "run; click_sub or click (fills f_offers_element); set_field_text f_offers_name, f_offers_note; press f_offers_add, f_offers_remove; select_row f_offers_list; set_field f_offers_only (Bool); ok / cancel",
            data: "DocState::offers (in_context::Offers { list, only, next })",
            kernel: "",
            tests: &[
                "crates/kangal-model/src/in_context/offers.rs::a_name_is_found_in_another_part_and_a_number_in_the_same",
                "crates/kangal-commands/tests/assembly/session_links_tests.rs::a_part_that_offers_only_some_elements_gives_no_others",
            ],
            notes: &["docs/design/in-context.md"],
        },
    },
];
