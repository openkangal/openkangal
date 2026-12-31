// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts of module `assembly`: the constraints between parts.

/// `(key, English, Turkish)`.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    (
        "asm_coincidence",
        "Coincidence Constraint",
        "Çakışıklık Kısıtı",
    ),
    (
        "asm_coincidence_title",
        "Coincidence Constraint",
        "Çakışıklık Kısıtı",
    ),
    (
        "asm_contact",
        "Contact Constraint",
        "Temas Kısıtı",
    ),
    (
        "asm_contact_title",
        "Contact Constraint",
        "Temas Kısıtı",
    ),
    (
        "asm_offset",
        "Offset Constraint",
        "Ötele Kısıtı",
    ),
    (
        "asm_offset_title",
        "Offset Constraint",
        "Ötele Kısıtı",
    ),
    (
        "asm_angle",
        "Angle Constraint",
        "Açı Kısıtı",
    ),
    (
        "asm_angle_title",
        "Angle Constraint",
        "Açı Kısıtı",
    ),
    (
        "asm_constraint_edit",
        "Edit Constraint",
        "Kısıtı Düzenle",
    ),
    (
        "asm_constraint_edit_title",
        "Constraint Definition",
        "Kısıt Tanımı",
    ),
    (
        "asm_constraint_toggle",
        "Deactivate / Activate",
        "Devre Dışı / Etkin",
    ),
    (
        "asm_constraint_toggle_title",
        "Deactivate / Activate",
        "Devre Dışı / Etkin",
    ),
    (
        "asm_update",
        "Update All",
        "Tümünü Güncelle",
    ),
    (
        "asm_update_title",
        "Update All",
        "Tümünü Güncelle",
    ),
    (
        "prompt_asm_first",
        "Select the first element: a face, edge or vertex of a component",
        "İlk elemanı seçin: bir bileşenin yüzü, kenarı ya da köşesi",
    ),
    (
        "prompt_asm_pick_product",
        "Select the product to insert into: the top of the tree or a sub-product",
        "Eklenecek ürünü seçin: ağacın en üstü ya da bir alt ürün",
    ),
    (
        "err_asm_target_part",
        "A part cannot hold components: select a product.",
        "Bir parça bileşen tutamaz: bir ürün seçin.",
    ),
    (
        "prompt_asm_axis",
        "Planar angle: select the axis, a straight edge or a cylinder of either component, then OK",
        "Düzlemsel açı: ekseni, bileşenlerden birinin düz kenarını ya da silindirini seçin, sonra Tamam",
    ),
    (
        "f_asm_axis",
        "Axis",
        "Eksen",
    ),
    (
        "f_asm_angle_sector",
        "Sector",
        "Bölge",
    ),
    ("asm_sector_0", "Sector 1", "Bölge 1"),
    ("asm_sector_1", "Sector 2", "Bölge 2"),
    ("asm_sector_2", "Sector 3", "Bölge 3"),
    ("asm_sector_3", "Sector 4", "Bölge 4"),
    (
        "asm_angle_planar",
        "Planar angle",
        "Düzlemsel açı",
    ),
    (
        "err_asm_planar_axis",
        "Planar angle needs an axis (a straight edge or a cylinder) on the component of the first or the second element.",
        "Düzlemsel açı, birinci ya da ikinci elemanın bileşeninde bir eksen (düz kenar ya da silindir) ister.",
    ),
    (
        "prompt_asm_second",
        "Select the second element, on another component, then OK",
        "Başka bir bileşende ikinci elemanı seçin, sonra Tamam",
    ),
    (
        "prompt_asm_pick_constraint",
        "Select a constraint in the tree",
        "Ağaçta bir kısıt seçin",
    ),
    (
        "prompt_asm_update",
        "Moves the components so the constraints hold",
        "Bileşenleri kısıtlar sağlanacak biçimde taşır",
    ),
    (
        "f_asm_first",
        "First element",
        "İlk eleman",
    ),
    (
        "f_asm_second",
        "Second element",
        "İkinci eleman",
    ),
    (
        "f_asm_offset",
        "Offset",
        "Öteleme",
    ),
    (
        "f_asm_orientation",
        "Orientation",
        "Yönelim",
    ),
    (
        "f_asm_angle_mode",
        "Type",
        "Tür",
    ),
    (
        "f_asm_angle",
        "Angle",
        "Açı",
    ),
    (
        "f_asm_constraint",
        "Constraint",
        "Kısıt",
    ),
    (
        "asm_orient_undefined",
        "Undefined",
        "Tanımsız",
    ),
    (
        "asm_orient_same",
        "Same",
        "Aynı",
    ),
    (
        "asm_orient_opposite",
        "Opposite",
        "Zıt",
    ),
    (
        "asm_angle_angle",
        "Angle",
        "Açı",
    ),
    (
        "asm_angle_parallel",
        "Parallelism",
        "Paralellik",
    ),
    (
        "asm_angle_perpendicular",
        "Perpendicularity",
        "Diklik",
    ),
    (
        "asm_constraints",
        "Constraints",
        "Kısıtlar",
    ),
    (
        "asm_dof",
        "{} degrees of freedom",
        "{} serbestlik derecesi",
    ),
    (
        "asm_state_satisfied",
        "satisfied",
        "sağlanıyor",
    ),
    (
        "asm_state_not_satisfied",
        "not satisfied: Update applies it",
        "sağlanmıyor: Güncelle uygular",
    ),
    (
        "asm_state_conflicting",
        "conflicting: it cannot hold with the other constraints",
        "çelişkili: diğer kısıtlarla birlikte sağlanamaz",
    ),
    (
        "asm_state_inactive",
        "deactivated",
        "devre dışı",
    ),
    (
        "asm_broken_element",
        "an element it refers to is gone",
        "başvurduğu bir eleman artık yok",
    ),
    (
        "err_asm_two_elements",
        "Select the two elements of the constraint.",
        "Kısıtın iki elemanını seçin.",
    ),
    (
        "err_asm_pick_constraint",
        "Select a constraint in the tree.",
        "Ağaçta bir kısıt seçin.",
    ),
    (
        "f_asm_fix_in_space",
        "Fix in space",
        "Uzayda sabitle",
    ),
    (
        "err_asm_same_component",
        "Both elements are on the same component.",
        "İki eleman da aynı bileşende.",
    ),
    (
        "err_asm_coincidence_types",
        "Coincidence takes two axes, two planes, two points, a point and a line, a point and a plane, or a line and a plane.",
        "Çakışıklık iki eksen, iki düzlem, iki nokta, bir nokta ve bir doğru, bir nokta ve bir düzlem ya da bir doğru ve bir düzlem alır.",
    ),
    (
        "err_asm_contact_types",
        "Contact takes two planar faces, a cylinder or a sphere and a planar face, or two cylinders.",
        "Temas iki düzlemsel yüz, bir silindir ya da küre ile bir düzlemsel yüz, ya da iki silindir alır.",
    ),
    (
        "err_asm_contact_radius",
        "Two cylinders in contact must have the same radius.",
        "Temas eden iki silindirin yarıçapı aynı olmalı.",
    ),
    (
        "err_asm_offset_types",
        "Offset takes two planes, a point and a plane, or a line and a plane.",
        "Öteleme iki düzlem ya da bir nokta ve bir düzlem alır.",
    ),
    (
        "err_asm_angle_types",
        "Angle takes two planes or lines (or axes).",
        "Açı iki düzlem ya da doğru (veya eksen) alır.",
    ),
    (
        "err_asm_update_unsatisfied",
        "Update could not make every constraint hold: the unsatisfied ones are marked in the tree.",
        "Update could not make every constraint hold: the unsatisfied ones are marked in the tree.",
    ),
    (
        "err_asm_pick_element",
        "Select a face, edge or vertex of a component.",
        "Select a face, edge or vertex of a component.",
    ),
    (
        "err_asm_element_shape",
        "This element gives no plane, line, axis or point: select a planar, cylindrical, conical or spherical face, a straight or circular edge, or a corner.",
        "This element gives no plane, line, axis or point: select a planar, cylindrical, conical or spherical face, a straight or circular edge, or a corner.",
    ),
    (
        "err_asm_outside_active",
        "This component is not in the active product (underlined in the tree): double-click the product at the top to work on all of it.",
        "This component is not in the active product (underlined in the tree): double-click the product at the top to work on all of it.",
    ),
    (
        "err_asm_reconnect",
        "An element of the constraint is gone: click its box and select another.",
        "An element of the constraint is gone: click its box and select another.",
    ),
    (
        "err_asm_reuse_face",
        "Select a face of the patterned feature first.",
        "Select a face of the patterned feature first.",
    ),
    (
        "note_asm_not_made",
        "The constraint was not made: its dialog was left before OK.",
        "The constraint was not made: its dialog was left before OK.",
    ),
    (
        "note_asm_not_moved",
        "The move was taken back: its dialog was left before OK.",
        "The move was taken back: its dialog was left before OK.",
    ),
    (
        "note_asm_made",
        "{} does not hold yet: Update moves the components.",
        "{} does not hold yet: Update moves the components.",
    ),
    (
        "note_asm_both_fixed",
        "{} cannot hold: both components are fixed.",
        "{} cannot hold: both components are fixed.",
    ),
    (
        "note_asm_broken",
        "Not applied: {}",
        "Not applied: {}",
    ),
    (
        "note_asm_conflict",
        "In conflict (residual): {}",
        "In conflict (residual): {}",
    ),
    (
        "note_asm_part_kept",
        "{} shows this part: it stays loaded and closes with the product.",
        "",
    ),
    (
        "note_asm_nothing_moved",
        "Nothing moved: the constraints ({}) already hold.",
        "Nothing moved: the constraints ({}) already hold.",
    ),
    (
        "note_asm_no_constraints",
        "Nothing moved: the product has no active constraint{}",
        "Nothing moved: the product has no active constraint{}",
    ),
    (
        "note_asm_unsatisfied",
        "Constraints not satisfied (residual): {}",
        "Constraints not satisfied (residual): {}",
    ),
    (
        "err_asm_update_conflict",
        "The constraints cannot all hold: nothing moved. The conflicting ones are marked in the tree.",
        "Kısıtların hepsi birden sağlanamıyor: hiçbir şey taşınmadı. Çelişkili olanlar ağaçta işaretli.",
    ),
    (
        "chk_constraint_duplicate",
        "the constraint id {} is used twice",
        "{} kısıt kimliği iki kez kullanılmış",
    ),
    (
        "chk_constraint_component",
        "{} refers to a component that is not in the product",
        "{} üründe olmayan bir bileşene başvuruyor",
    ),
    (
        "chk_constraint_elements",
        "{} does not have the elements its kind takes",
        "{} türünün aldığı elemanlara sahip değil",
    ),
    (
        "chk_component_link",
        "a document is listed twice",
        "bir belge iki kez listelenmiş",
    ),
    // Design in context (in-context.md).
    (
        "ctx_back_hint",
        "The product this part is edited in: double-click to go back to it",
        "Bu parçanın içinde düzenlendiği ürün: ona dönmek için çift tıklayın",
    ),
    (
        "err_ref_external_lost",
        "The source of this external reference is gone (its component or element was deleted). Isolate keeps it where it is, without the link.",
        "Bu dış referansın kaynağı yok (bileşeni ya da elemanı silindi). Bağı Kopar onu bağsız, olduğu yerde tutar.",
    ),
    (
        "err_ref_external_kind",
        "This element of the other component cannot be copied: take a face, an edge or a vertex, or a plane, line, point or sketch.",
        "",
    ),
];
