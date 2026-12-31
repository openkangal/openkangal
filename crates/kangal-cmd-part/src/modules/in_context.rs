// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `in_context`: the links of a part to other parts and what it offers
//! to them (docs/design/in-context.md).

use crate::commands::external_links::ExternalLinksCommand;
use crate::commands::offered_elements::OfferedElementsCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("external_links")
            .on(PD)
            .create(|cx| Box::new(ExternalLinksCommand::new(cx)))
            .order(949),
    );
    r.command(
        Cmd::new("offered_elements")
            .on(PD)
            .create(|cx| Box::new(OfferedElementsCommand::new(cx)))
            .order(949),
    );
    r.item("tb_reference", 50, "external_links");
    r.item("tb_reference", 55, "offered_elements");
    r.strings(TEXT);
    r.icons(&[("external_links", LINKS), ("offered_elements", OFFERS)]);
    r.help(crate::help::in_context::ENTRIES);
}

/// Two blocks, a line from a corner of one to the other.
const LINKS: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.4),
            (0.42, 0.4),
            (0.42, 0.08),
            (0.06, 0.08),
            (0.06, 0.4),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.58, 0.92),
            (0.94, 0.92),
            (0.94, 0.6),
            (0.58, 0.6),
            (0.58, 0.92),
        ],
    ),
    Stroke::Line(Accent, &[(0.42, 0.4), (0.58, 0.6)]),
    Stroke::Line(Accent, &[(0.46, 0.56), (0.58, 0.6), (0.56, 0.48)]),
];

/// A block with a tag at its upper corner.
const OFFERS: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.92),
            (0.62, 0.92),
            (0.62, 0.44),
            (0.08, 0.44),
            (0.08, 0.92),
        ],
    ),
    Stroke::Line(Accent, &[(0.62, 0.44), (0.72, 0.3)]),
    Stroke::Line(
        Accent,
        &[
            (0.5, 0.3),
            (0.94, 0.3),
            (0.94, 0.08),
            (0.5, 0.08),
            (0.5, 0.3),
        ],
    ),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("external_links", "External References", ""),
    ("prompt_external_links", "Click a row and choose what becomes of it; then OK", ""),
    ("f_links_list", "Taken from other parts", ""),
    ("f_links_way", "This one", ""),
    ("f_links_all", "The Same for All", ""),
    ("f_links_why", "The ring", ""),
    ("f_links_state", "State", ""),
    ("links_follow", "Follows its source", ""),
    ("links_keep", "Keeps its place", ""),
    ("links_cut", "Forget the source", ""),
    ("links_current", "as the source is now", ""),
    ("links_closed", "source not open, not known whether it changed", ""),
    ("links_newer", "the source is another now", ""),
    ("links_lost", "source not found", ""),
    ("links_other_kind", "the offered element of this name is of another kind now", ""),
    ("links_no_offer", "no longer offered", ""),
    ("links_ring", "not followed: it would come back to itself", ""),
    ("links_taken", "taken {}", ""),
    ("links_offer", "offered as {}", ""),
    ("links_worst", "{} of {}: {}", ""),
    ("err_links_none", "This part has taken nothing from other parts. Edit it inside a product and pick there", ""),
    ("offered_elements", "Offered Elements", ""),
    ("prompt_offered_elements", "Select a face, an edge, a vertex or a reference element, and give it a name", ""),
    ("f_offers_element", "Element", ""),
    ("f_offers_name", "Name", ""),
    ("f_offers_add", "Offer It", ""),
    ("f_offers_list", "Offered", ""),
    ("f_offers_note", "What It Is For", ""),
    ("f_offers_remove", "No Longer Offer It", ""),
    ("f_offers_only", "Others May Take Only These", ""),
    ("offers_lost", "no longer in the part", ""),
    ("err_offers_no_element", "Select the element to offer", ""),
    ("err_offers_no_name", "Give the element a name", ""),
    ("err_offers_twice", "This element is offered already", ""),
    ("err_offers_name_taken", "Another element is offered by this name", ""),
    ("err_ref_external_only", "The other part lets only its offered elements be taken, and this is none of them. Offer it there, or switch that off in Offered Elements", ""),
    ("err_ref_external_offer", "Its source no longer offers an element of this name. Offer one again, or forget the source in External References", ""),
    ("err_ref_external_other_kind", "The source is an element of another kind now, a point where a plane is needed, say. Offer the right one by this name, or forget the source in External References", ""),
    ("err_ref_external_ring", "Following this source would come back to this part and never come to rest. External References shows the way: free the constraint or the link that closes it, or let this one keep its place", ""),
];
