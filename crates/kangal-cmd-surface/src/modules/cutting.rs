// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `cutting`: the cutting-surface tools (docs/design/cutting-tools.md).
//! Split and Trim of Surface Design (OPERATIONS on the SURFACE tab, one
//! Trim-Split button), and Part Design's surface-based
//! features Split, Thick Surface and Close Surface (SURFACE-BASED on the SOLID
//! tab, the surface-based features).

use crate::registry::{Cmd, FeatureHooks, Group, Place, Registrar};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("pd_split")
            .on(PD)
            .create(|_| Box::new(crate::commands::SplitCommand::default()))
            .order(945),
    );
    r.command(
        Cmd::new("pd_thick_surface")
            .on(PD)
            .create(|_| Box::new(crate::commands::ThickSurfaceCommand::default()))
            .order(946),
    );
    r.command(
        Cmd::new("pd_close_surface")
            .on(PD)
            .create(|_| Box::new(crate::commands::CloseSurfaceCommand::default()))
            .order(947),
    );
    r.command(
        Cmd::new("gsd_split")
            .on(PD)
            .create(|_| Box::new(crate::commands::SurfaceSplitCommand::default()))
            .order(1246),
    );
    r.command(
        Cmd::new("gsd_trim")
            .on(PD)
            .create(|_| Box::new(crate::commands::TrimCommand::default()))
            .order(1248),
    );
    // SURFACE-BASED, between DRESS-UP and TRANSFORM: Split large, Thick
    // Surface and Close Surface small beside it (one click away, and room
    // for the small columns of CREATE and MODIFY at about 1300 points).
    r.group(Group {
        name: "tb_surface_based",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 45,
        large: &["pd_split"],
        small: &["pd_thick_surface", "pd_close_surface"],
    });
    r.item("tb_surface_based", 10, "pd_split");
    r.item("tb_surface_based", 20, "pd_thick_surface");
    r.item("tb_surface_based", 30, "pd_close_surface");
    // Trim-Split after Join-Healing and the extracts, in the
    // Operations group.
    r.item("tb_gsd_operations", 15, "gsd_split");
    r.item("tb_gsd_operations", 16, "gsd_trim");
    r.family(
        "tb_gsd_operations",
        Family {
            name: "fam_gsd_trim_split",
            commands: &["gsd_split", "gsd_trim", "gsd_untrim"],
        },
    );
    for (kind, command) in [
        ("Split", "pd_split"),
        ("Piece", "pd_split"),
        ("ThickSurface", "pd_thick_surface"),
        ("CloseSurface", "pd_close_surface"),
        ("SurfaceSplit", "gsd_split"),
        ("Trim", "gsd_trim"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    r.help(crate::help::cutting::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_surface_based", "SURFACE-BASED", "YÜZEY TABANLI"),
    ("fam_gsd_trim_split", "Trim-Split", "Kırp-Böl"),
    // Part Design's Split
    ("pd_split", "Split", "Böl"),
    ("pd_split_title", "Split Definition", "Bölme Tanımı"),
    (
        "prompt_pd_split_cutter",
        "Select the splitting element: a plane, a planar face or a surface",
        "Bölen elemanı seçin: bir düzlem, düzlemsel bir yüz ya da bir yüzey",
    ),
    ("f_pd_split_cutter", "Splitting element", "Bölen eleman"),
    ("f_pd_split_other", "Keep the other side", "Öbür tarafı tut"),
    ("f_pd_split_state", "Note", "Not"),
    (
        "prompt_pd_split_more",
        "Select more splitting elements; a second click takes one out",
        "",
    ),
    ("f_pd_split_more", "More splitting elements", ""),
    ("f_pd_split_other_1", "Other side of element 2", ""),
    ("f_pd_split_other_2", "Other side of element 3", ""),
    ("f_pd_split_other_3", "Other side of element 4", ""),
    ("f_pd_split_other_4", "Other side of element 5", ""),
    ("f_pd_split_all", "Keep all pieces, each in its own body", ""),
    ("f_pd_split_gap", "Width of the cut", ""),
    (
        "err_pd_split_many",
        "A split takes at most five splitting elements",
        "",
    ),
    (
        "err_pd_split_gap",
        "The width of the cut must be 0 or more",
        "",
    ),
    (
        "err_pd_split_gap_surface",
        "Only a plane can cut with a width: set the width to 0 or pick planes",
        "",
    ),
    (
        "err_pd_split_own_gone",
        "Nothing of the solid lies on the kept side of all splitting elements",
        "",
    ),
    (
        "err_pd_split_sum",
        "The pieces do not add up to the whole solid; nothing was split",
        "",
    ),
    (
        "warn_pd_split_loose",
        "Pieces that have no body yet; open the Split and press OK to give them one",
        "",
    ),
    ("err_piece_gone", "This piece is no longer made by", ""),
    (
        "err_piece_taken",
        "The body of the split keeps this piece itself now",
        "",
    ),
    (
        "err_pd_split_no_cutter",
        "Select the splitting element",
        "Bölen elemanı seçin",
    ),
    (
        "err_pd_split_no_body",
        "There is no solid to split: pad or shaft something first",
        "Bölünecek katı yok: önce bir pad ya da shaft yapın",
    ),
    // Thick Surface
    ("pd_thick_surface", "Thick Surface", "Kalın Yüzey"),
    (
        "pd_thick_surface_title",
        "ThickSurface Definition",
        "Kalın Yüzey Tanımı",
    ),
    (
        "prompt_pd_thick_surface_surface",
        "Select the surface to thicken",
        "Kalınlaştırılacak yüzeyi seçin",
    ),
    ("f_pd_thick_surface_first", "First Offset", "Birinci ofset"),
    ("f_pd_thick_surface_second", "Second Offset", "İkinci ofset"),
    ("f_pd_thick_surface_surface", "Object to offset", "Ofsetlenecek nesne"),
    ("f_pd_thick_surface_flip", "Reverse Direction", "Yönü ters çevir"),
    ("f_pd_thick_surface_state", "Note", "Not"),
    ("f_pd_thick_surface_corners", "Outer Corners", ""),
    ("w_thick_corners_open", "Open", ""),
    ("w_thick_corners_mitred", "Mitred", ""),
    ("w_thick_corners_round", "Round", ""),
    (
        "err_thick_surface_corner",
        "An outer corner cannot be closed; set Outer Corners to Open, or change the surface there",
        "",
    ),
    ("f_pd_thick_surface_others", "Faces with own offsets", "Faces with own offsets"),
    ("f_pd_thick_surface_other_first", "Their First Offset", "Their First Offset"),
    ("f_pd_thick_surface_other_second", "Their Second Offset", "Their Second Offset"),
    (
        "prompt_pd_thick_surface_others",
        "Select the faces of the surface that get offsets of their own",
        "Select the faces of the surface that get offsets of their own",
    ),
    (
        "err_thick_surface_other",
        "Select a face of the surface",
        "Select a face of the surface",
    ),
    (
        "err_thick_surface_face",
        "A face with offsets of its own is not a face of the surface",
        "A face with offsets of its own is not a face of the surface",
    ),
    (
        "err_pd_thick_surface_no_surface",
        "Select the surface to thicken",
        "Kalınlaştırılacak yüzeyi seçin",
    ),
    (
        "err_thick_surface_zero",
        "The two offsets give no thickness: their sum must be more than zero",
        "İki ofset kalınlık vermiyor: toplamları sıfırdan büyük olmalı",
    ),
    (
        "err_thick_surface_fit",
        "The wall runs into itself, or a face of it vanishes: take a smaller thickness on that side, or change the surface there",
        "",
    ),
    (
        "err_thick_surface_unsupported",
        "A face of this surface has no offset. Where its faces meet at sharp edges, Outer Corners set to Mitred takes more kinds of faces",
        "",
    ),
    (
        "err_thick_surface_too_thick",
        "The offset towards the axis of a curved face is larger than its radius",
        "Eğri bir yüzün eksenine doğru ofset yarıçapından büyük",
    ),
    // Close Surface
    ("pd_close_surface", "Close Surface", "Yüzeyi Kapat"),
    (
        "pd_close_surface_title",
        "CloseSurface Definition",
        "Yüzey Kapatma Tanımı",
    ),
    (
        "prompt_pd_close_surface_surface",
        "Select the surface to close",
        "Kapatılacak yüzeyi seçin",
    ),
    ("f_pd_close_surface_surface", "Object to close", "Kapatılacak nesne"),
    ("f_pd_close_surface_state", "Note", "Not"),
    (
        "err_pd_close_surface_no_surface",
        "Select the surface to close",
        "Kapatılacak yüzeyi seçin",
    ),
    (
        "err_close_surface_open",
        "An opening of the surface cannot be capped or filled",
        "Yüzeyin bir açıklığı kapatılamıyor ya da doldurulamıyor",
    ),
    // Surface Design's Split
    ("gsd_split", "Split", "Böl"),
    ("gsd_split_title", "Split Definition", "Bölme Tanımı"),
    (
        "prompt_gsd_split_element",
        "Select the surface or curve to cut",
        "Kesilecek yüzeyi ya da eğriyi seçin",
    ),
    (
        "prompt_gsd_split_cutter",
        "Select the cutting element: a plane, a planar face, a surface, or a curve on the surface",
        "Kesen elemanı seçin: bir düzlem, düzlemsel bir yüz ya da bir yüzey",
    ),
    ("f_gsd_split_element", "Element to cut", "Kesilecek eleman"),
    ("f_gsd_split_cutter", "Cutting elements", "Kesen elemanlar"),
    ("f_gsd_split_other", "Other side", "Öbür taraf"),
    (
        "f_gsd_split_current",
        "Current cutting element",
        "Geçerli kesen eleman",
    ),
    (
        "f_gsd_split_pieces",
        "Pieces to keep",
        "Pieces to keep",
    ),
    (
        "prompt_gsd_split_pieces",
        "Click the pieces to keep, or their rings (a second click lets one go)",
        "Click the pieces to keep, or their rings (a second click lets one go)",
    ),
    (
        "err_gsd_split_piece_click",
        "Click a piece of the element, or its ring",
        "Click a piece of the element, or its ring",
    ),
    ("f_gsd_split_both", "Keep both sides", "İki tarafı da tut"),
    ("f_gsd_split_state", "Note", "Not"),
    (
        "err_gsd_split_no_element",
        "Select the element to cut",
        "Kesilecek elemanı seçin",
    ),
    (
        "err_gsd_split_no_cutter",
        "Select the cutting element",
        "Kesen elemanı seçin",
    ),
    // Trim
    ("gsd_trim", "Trim", "Kırp"),
    ("gsd_trim_title", "Trim Definition", "Kırpma Tanımı"),
    (
        "prompt_gsd_trim_first",
        "Select the first surface",
        "Birinci yüzeyi seçin",
    ),
    (
        "prompt_gsd_trim_second",
        "Select the second surface",
        "İkinci yüzeyi seçin",
    ),
    ("f_gsd_trim_first", "First element", "Birinci eleman"),
    ("f_gsd_trim_second", "Second element", "İkinci eleman"),
    (
        "f_gsd_trim_other_first",
        "Other side of the first",
        "Birincinin öbür tarafı",
    ),
    (
        "f_gsd_trim_other_second",
        "Other side of the second",
        "İkincinin öbür tarafı",
    ),
    (
        "f_gsd_trim_pieces",
        "Pieces to keep",
        "Pieces to keep",
    ),
    (
        "f_gsd_trim_outline",
        "Outline of all",
        "Outline of all",
    ),
    (
        "prompt_gsd_trim_pieces",
        "Click the pieces of the curves to keep, or their rings (a second click lets one go)",
        "Click the pieces of the curves to keep, or their rings (a second click lets one go)",
    ),
    (
        "err_gsd_trim_piece_click",
        "Click a piece of a curve, or its ring",
        "Click a piece of a curve, or its ring",
    ),
    (
        "err_gsd_trim_pieces_kind",
        "Pieces are chosen of curves only: surfaces are trimmed by their sides",
        "Pieces are chosen of curves only: surfaces are trimmed by their sides",
    ),
    (
        "err_gsd_trim_overlap",
        "Two of the curves run on top of each other for a while",
        "Two of the curves run on top of each other for a while",
    ),
    (
        "err_gsd_trim_branch",
        "Three kept pieces meet at one point: let one of them go",
        "Three kept pieces meet at one point: let one of them go",
    ),
    (
        "err_gsd_trim_not_flat",
        "The curves do not lie in one plane: they have no outline",
        "The curves do not lie in one plane: they have no outline",
    ),
    (
        "err_gsd_trim_no_outline",
        "The curves enclose nothing",
        "The curves enclose nothing",
    ),
    ("f_gsd_trim_state", "Note", "Not"),
    (
        "err_gsd_trim_no_first",
        "Select the first surface",
        "Birinci yüzeyi seçin",
    ),
    (
        "err_gsd_trim_no_second",
        "Select the second surface",
        "İkinci yüzeyi seçin",
    ),
    (
        "err_gsd_trim_curves",
        "Trim takes two surfaces or two curves",
        "Kırpma iki yüzey ya da iki eğri alır",
    ),
    (
        "err_gsd_trim_join",
        "The kept pieces do not join into one surface",
        "Tutulan parçalar tek bir yüzeyde birleşmiyor",
    ),
    // Messages shared by the cutting tools
    (
        "err_cut_kind",
        "This element cannot be cut: pick a surface or a curve",
        "Bu eleman kesilemez: bir yüzey ya da eğri seçin",
    ),
    (
        "err_cut_cutter_kind",
        "The cutting element must be a plane, a planar face, a surface or a curve on the surface (a point cuts only a curve)",
        "Kesen eleman bir düzlem, düzlemsel bir yüz ya da bir yüzey olmalı (eğri ya da nokta yalnız bir eğriyi keser)",
    ),
    (
        "err_cut_curve_ends",
        "The curve ends inside the surface: let it run on to the border",
        "The curve ends inside the surface: let it run on to the border",
    ),
    (
        "err_cut_curve_corner",
        "The curve crosses a sharp edge of the surface, or no cut stands along it: use a surface as the cutting element",
        "The curve crosses a sharp edge of the surface, or no cut stands along it: use a surface as the cutting element",
    ),
    (
        "err_cut_curve_runs",
        "The curves are not one run: take each as a cutting element of its own",
        "The curves are not one run: take each as a cutting element of its own",
    ),
    (
        "err_cut_curve_off",
        "The curve does not lie on the surface: project it onto the surface first",
        "The curve does not lie on the surface: project it onto the surface first",
    ),
    (
        "err_cut_pieces_many",
        "The cuts leave more pieces than can be shown",
        "The cuts leave more pieces than can be shown",
    ),
    (
        "err_cut_piece_gone",
        "A piece that was kept is no longer there: choose the pieces again",
        "A piece that was kept is no longer there: choose the pieces again",
    ),
    (
        "err_cut_pieces_join",
        "The kept pieces do not join",
        "The kept pieces do not join",
    ),
    (
        "err_cut_not_surface",
        "Pick a whole surface",
        "Bütün bir yüzey seçin",
    ),
    (
        "err_cut_same",
        "The element and the cutting element are the same",
        "Eleman ile kesen eleman aynı",
    ),
    (
        "err_cut_invalid",
        "An input is not a valid surface or solid",
        "Bir girdi geçerli bir yüzey ya da katı değil",
    ),
    (
        "err_cut_no_intersection",
        "The cutting element does not cut the element",
        "Kesen eleman elemanı kesmiyor",
    ),
    (
        "err_cut_empty",
        "Nothing lies on the kept side: try the other side",
        "Tutulan tarafta bir şey yok: öbür tarafı deneyin",
    ),
    (
        "err_cut_not_through",
        "The cutting element does not cut the solid through: extend it past the solid",
        "Kesen eleman katıyı baştan başa kesmiyor: katının ötesine uzatın",
    ),
    (
        "err_cut_undecided",
        "A piece lies on the cutting element, so its side cannot be told",
        "Bir parça kesen elemanın üzerinde; hangi tarafta olduğu anlaşılamıyor",
    ),
    ("err_cut_failed", "The cut failed", "Kesme başarısız oldu"),
];
