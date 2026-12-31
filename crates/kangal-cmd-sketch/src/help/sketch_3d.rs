// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the Sketcher's 3D Geometry tools (Project 3D Elements,
//! Intersect 3D Elements), Isolate, and Snap to 3D.

use super::{en, t, Dev, ToolHelp, NONE};

const NOTE: &str = "docs/design/sketch-projection.md";

const DIALOG_DEV: Dev = Dev {
    code: "commands::project_3d::Project3d; projection::make / update",
    files: &[
        "crates/kangal-cmd-sketch/src/commands/project_3d.rs",
        "crates/kangal-model/src/projection.rs",
        "crates/kangal-model/src/projection/silhouette.rs",
        "crates/kangal-model/src/build/sketch_place.rs",
        "crates/kangal-sketch/src/constrain/mod.rs",
    ],
    events: "run; click_sub (faces, edges, vertices) / click (reference elements, planes), a picked item again removes it; set_field(f_p3d_elements, Slot { filled: None }) empties the box; switch_mode; ok / cancel",
    data: "Sketch::links (Link { element, kind: Projection | Intersection | Silhouette, source: Reference }) and the linked elements; recomputed by the update, fixed for the solver",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_straight_edge_projects_to_a_fixed_line_that_follows_the_pad",
        "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_tilted_circle_projects_to_an_ellipse_and_an_arc_to_an_elliptic_arc",
        "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_planar_face_intersects_to_a_line_across_it",
        "crates/kangal-commands/tests/sketch/session_geometry_3d_tests.rs::a_bore_cut_along_its_axis_gives_both_its_lines_and_they_follow_the_part",
        "crates/kangal-commands/tests/sketch/session_geometry_3d_tests.rs::a_whole_sketch_and_one_of_its_elements_are_projected_and_follow_it",
        "crates/kangal-commands/tests/sketch/session_geometry_3d_tests.rs::a_projected_edge_is_trimmed_and_still_follows_the_part",
        "crates/kangal-commands/tests/sketch/session_geometry_3d_tests.rs::the_outlines_of_a_bore_seen_from_the_side_follow_it",
        "crates/kangal-app/src/app_projection_tests.rs::project_3d_opens_its_dialog_from_the_ribbon_and_takes_an_edge",
    ],
    notes: &[NOTE],
};

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "project_3d",
        summary: t(
            "Projects edges, vertices and faces of the solid, and reference points and lines, onto the sketch plane as sketch geometry that follows them.",
            "Katının kenarlarını, köşelerini ve yüzeylerini, referans nokta ve doğrularını, onları izleyen çizim geometrisi olarak çizim düzlemine izdüşürür.",
        ),
        when: t(
            "To draw on the outline of existing geometry: a pocket on the edge of a face, a sketch that keeps to a pad's size.",
            "Var olan geometrinin hattı üzerinde çizmek için: bir yüzey kenarında cep, bir pad'in ölçüsüne uyan bir çizim.",
        ),
        steps: &[
            t(
                "In the Sketcher, click Project 3D Elements: the dialog opens with its box. Elements selected before go into it.",
                "Sketcher'da 3B Elemanları İzdüşür'e tıklayın: kutusuyla pencere açılır. Önceden seçilenler kutuya girer.",
            ),
            t(
                "Click edges, vertices or faces of the solid, reference points and lines, or elements of other sketches (a whole sketch from the tree); a face gives its boundary edges. A picked element again leaves the box. The preview shows what OK adds.",
                "Katının kenarlarına, köşelerine veya yüzeylerine, referans nokta ve doğrularına ya da başka çizimlerin elemanlarına (bütün çizim için ağaçtan) tıklayın; bir yüzey sınır kenarlarını verir. Tekrar seçilen eleman kutudan çıkar. Önizleme Tamam'ın ekleyeceğini gösterir.",
            ),
            t("OK adds the elements (one undo step).", "Tamam elemanları ekler (tek geri alma adımı)."),
        ],
        inputs: &[
            en("Mode row: Project, Intersect or Silhouette."),
            t("Elements: the selection box (several elements).", "Elemanlar: seçim kutusu (birden çok eleman)."),
            t("Note: what is still to select, or why the last pick gave nothing.", "Not: seçilecek olan veya son seçimin neden bir şey vermediği."),
        ],
        creates: t(
            "Lines, circles, arcs, ellipses, splines and points linked to their 3D elements, of the element type in use; drawn yellow, fixed for the solver, recomputed at every update.",
            "3B elemanlarına bağlı doğrular, çemberler, yaylar, elipsler, spline'lar ve noktalar, kullanılan eleman türünde; sarı çizilir, çözücü için sabittir, her güncellemede yeniden hesaplanır.",
        ),
        shortcuts: t("Esc closes the dialog; M switches to Intersect.", "Esc pencereyi kapatır; M Kesiştir'e geçer."),
        tips: t(
            "A circle not parallel to the sketch plane gives an ellipse; a spline edge or an intersection curve gives a spline (within 0.001 mm). Trim, Corner and the other modify tools on a projected element leave the projection whole as construction geometry and tie the pieces to it. Only what exists before the sketch in the update order can be projected. When the 3D element is lost, the element stays where it was, drawn as broken, and the sketch reports it in Update Diagnosis; Isolate turns it into ordinary geometry.",
            "Çizim düzlemine paralel olmayan çember elips, spline kenarı veya kesişim eğrisi spline verir (0,001 mm içinde). Budama, köşe ve diğer değiştirme araçları izdüşümü yapım geometrisi olarak bütün bırakır, parçaları ona bağlar. Yalnız güncelleme sırasında çizimden önce var olan izdüşürülebilir. 3B eleman kaybolunca eleman olduğu yerde kalır, kopuk çizilir ve çizim bunu Güncelleme Tanısı'nda bildirir; Bağı Kopar onu sıradan geometriye çevirir.",
        ),
        dev: DIALOG_DEV,
    },
    ToolHelp {
        id: "intersect_3d",
        summary: t(
            "Makes the intersection of faces, edges, reference lines and planes with the sketch plane, as sketch geometry that follows them.",
            "Yüzeylerin, kenarların, referans doğru ve düzlemlerin çizim düzlemiyle kesişimini, onları izleyen çizim geometrisi olarak oluşturur.",
        ),
        when: t(
            "To draw on a section of the part: where a wall crosses the sketch plane, where an edge pierces it.",
            "Parçanın bir kesiti üzerinde çizmek için: bir duvarın çizim düzlemini kestiği, bir kenarın deldiği yer.",
        ),
        steps: &[
            t(
                "In the Sketcher, click Intersect 3D Elements (or choose Intersect in the mode row).",
                "Sketcher'da 3B Elemanları Kesiştir'e tıklayın (veya mod satırında Kesiştir'i seçin).",
            ),
            t(
                "Click faces, edges, reference lines, planes or elements of other sketches; OK adds the results (one undo step).",
                "Yüzeylere, kenarlara, referans doğrularına, düzlemlere veya başka çizimlerin elemanlarına tıklayın; Tamam sonuçları ekler (tek geri alma adımı).",
            ),
        ],
        inputs: &[t("As Project 3D Elements.", "3B Elemanları İzdüşür gibi.")],
        creates: t(
            "A face: every line, arc or curve where the sketch plane cuts it (free-form ones as splines within 0.001 mm); a plane: a line 200 mm long centred near the sketch origin; an edge, a sketch curve or a reference line: the points where it goes through the plane. Linked like projections.",
            "Yüzey: çizim düzleminin onu kestiği her doğru, yay veya eğri (serbest olanlar 0,001 mm içinde spline); düzlem: çizim başlangıcı yakınında ortalanmış 200 mm doğru; kenar, çizim eğrisi veya referans doğrusu: düzlemden geçtiği noktalar. İzdüşümler gibi bağlıdır.",
        ),
        shortcuts: t("Esc closes the dialog; M switches to Project.", "Esc pencereyi kapatır; M İzdüşür'e geçer."),
        tips: t(
            "A face parallel to the sketch, or one the sketch plane does not reach or only touches, is refused with the reason. When a change of the part gives the face more or fewer cuts, each element follows the cut nearest to it.",
            "Çizime paralel olan, çizim düzleminin ulaşmadığı veya yalnız değdiği bir yüzey nedeniyle reddedilir. Parça değişip yüzeyin kesit sayısı artar veya azalırsa her eleman kendine en yakın kesiti izler.",
        ),
        dev: DIALOG_DEV,
    },
    ToolHelp {
        id: "silhouette_3d",
        summary: en("Projects the outlines of curved faces onto the sketch plane: what a cylinder, a cone, a ball or a free-form face shows of itself when seen square to the sketch."),
        when: en("To draw against the side of a round part: a cover that follows a shaft seen from the side, a clearance round a ball. Such an outline is no edge of the solid, so Project 3D Elements does not find it."),
        steps: &[
            en("In the Sketcher, click Project 3D Silhouette Edges (or choose it in the mode row)."),
            en("Click the curved faces; the preview shows their outlines. OK adds them (one undo step)."),
        ],
        inputs: &[
            en("Elements: the selection box (several faces)."),
            en("Note: what is still to select, or why the last face gave nothing."),
        ],
        creates: en("A cylinder or cone gives its two side lines, a ball a circle, a torus its circles, a free-form face splines within 0.001 mm. They are linked to the face like projections and follow it at every update; outlines hidden behind other faces are given too."),
        shortcuts: en("Esc closes the dialog; M switches to the next way."),
        tips: en("Outlines that run along an edge of the face are left out: project the edge. A flat face, and a cylinder seen along its axis, have none and say so."),
        dev: DIALOG_DEV,
    },
    ToolHelp {
        id: "sketch_isolate",
        summary: t(
            "Breaks the link of the selected projected or intersected elements: they become ordinary sketch geometry where they stand.",
            "Seçili izdüşürülmüş veya kesiştirilmiş elemanların bağını koparır: oldukları yerde sıradan çizim geometrisi olurlar.",
        ),
        when: t(
            "To edit a projected element, or to keep one whose 3D element was lost.",
            "İzdüşürülmüş bir elemanı düzenlemek veya 3B elemanı kaybolanı tutmak için.",
        ),
        steps: &[t(
            "Select the elements in the sketch, then click Isolate (one undo step).",
            "Çizimde elemanları seçin, sonra Bağı Kopar'a tıklayın (tek geri alma adımı).",
        )],
        inputs: &[],
        creates: t("Removes the links; the geometry stays.", "Bağları kaldırır; geometri kalır."),
        shortcuts: NONE,
        tips: t(
            "Greyed out while no linked element is selected.",
            "Bağlı eleman seçili değilken soluktur.",
        ),
        dev: Dev {
            code: "Session::isolate_selected (session_projection.rs); Sketch::isolate",
            files: &["crates/kangal-core/src/session_projection.rs", "crates/kangal-sketch/src/sketch.rs"],
            events: "click_element; run",
            data: "Sketch::links",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_projection_tests.rs::isolate_breaks_the_link_and_leaves_ordinary_geometry",
            ],
            notes: &[NOTE],
        },
    },
    ToolHelp {
        id: "snap_3d",
        summary: en("Lets the drawing tools snap to the corners, edge middles, centres and edges of the solid lying in the sketch plane; a snap only places the point there."),
        when: t(
            "Off by default: the tools find the sketch's own elements only. Turn it on to snap to the edges and corners of the support face.",
            "Varsayılan olarak kapalı: araçlar yalnızca sketch'in kendi elemanlarını bulur. Destek yüzeyinin kenar ve köşelerine yakalamak için açın.",
        ),
        steps: &[t(
            "Click it to switch it on or off; the running tool goes on.",
            "Açmak veya kapatmak için tıklayın; çalışan araç sürer.",
        )],
        inputs: &[],
        creates: en("Nothing. A snapped click puts the point exactly on the corner or edge: no projected element and no constraint is made, so the sketch does not follow the solid. To tie the sketch to the solid, use Project 3D Elements and constrain to the projection."),
        shortcuts: NONE,
        tips: en("Points of the sketch win over its curves, its curves over the solid, the solid over the grid. The candidates are gathered once per update, not while the cursor moves. Tools > Options > Sketcher sets the default of a new session."),
        dev: Dev {
            code: "Session::snap_hit / snap_ref (session_projection.rs); projection::snap_candidates; GridSettings::snap_3d",
            files: &[
                "crates/kangal-core/src/session_projection.rs",
                "crates/kangal-model/src/projection.rs",
                "crates/kangal-model/src/command/display.rs",
                "crates/kangal-app/src/viewport/mod.rs",
            ],
            events: "run (toggle); checked; point(p, tol) of a drawing tool",
            data: "cx.grid.snap_3d (session), Options::snap_3d (default)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_projection_tests.rs::snap_to_3d_is_off_by_default",
                "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_click_near_a_corner_of_the_face_only_places_the_point",
                "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_click_on_an_edge_only_places_the_point_on_it",
                "crates/kangal-commands/tests/sketch/session_projection_tests.rs::snap_to_3d_off_makes_no_projection",
                "crates/kangal-app/src/app_projection_tests.rs::a_click_near_a_face_corner_snaps_to_it_without_projecting",
            ],
            notes: &[NOTE],
        },
    },
    ToolHelp {
        id: "sketch_output",
        summary: en("Gives single elements of the sketch out as curves of their own."),
        when: en("When a surface, a rib or a pattern needs one curve of a sketch that holds more."),
        steps: &[
            en("Select the elements, or click Output Feature first and pick them."),
            en("Press OK."),
        ],
        inputs: &[en("Elements; Leave them out of the sketch's own profile (on: they become construction elements).")],
        creates: en("One curve per element, Output.1 and on, in a geometrical set. They follow the sketch. One undo step."),
        shortcuts: NONE,
        tips: en("The curves are Joins of sketch elements: double-click one in the tree to change it. Points are taken from the sketch directly."),
        dev: Dev {
            code: "commands::sketch_output::SketchOutput (Command); operations::join on Reference::Element",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/sketch_output.rs",
                "crates/kangal-model/src/operations.rs",
                "crates/kangal-model/src/wireframe.rs",
            ],
            events: "run; click_element; set_field(so_*); ok",
            data: "FeatureKind::Join(Join { elements: Reference::Element, .. }) in a geometrical set",
            kernel: "kangal_kernel::sew::join",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_outputs_tests.rs::an_output_leaves_the_profile_and_follows_the_sketch"],
            notes: &["docs/design/sketch-outputs.md"],
        },
    },
    ToolHelp {
        id: "sketch_profile",
        summary: en("Gives an outline of the sketch out as one curve that Pad and other tools take."),
        when: en("When one sketch holds the profiles of several features."),
        steps: &[
            en("Pick one element of the outline: what it is joined to comes along. Or choose Only the selected elements and pick each."),
            en("Set the checks and press OK."),
            en("In Pad, pick the new curve as the profile."),
        ],
        inputs: &[en("Elements; Take (joined ones too, or only the selected); Check connexity (on), Check tangency (off); Leave them out of the sketch's own profile.")],
        creates: en("One curve, Profile.1 and on, in a geometrical set. It follows the sketch. One undo step."),
        shortcuts: NONE,
        tips: en("With Check connexity on, elements that do not meet are refused; an element may be in several profiles."),
        dev: Dev {
            code: "commands::sketch_output::SketchOutput (Command); operations::join on Reference::Element",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/sketch_output.rs",
                "crates/kangal-model/src/operations.rs",
                "crates/kangal-model/src/wireframe.rs",
            ],
            events: "run; click_element; set_field(so_*); ok",
            data: "FeatureKind::Join(Join { elements: Reference::Element, .. }) in a geometrical set",
            kernel: "kangal_kernel::sew::join",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_outputs_tests.rs::two_pads_take_two_profiles_of_one_sketch"],
            notes: &["docs/design/sketch-outputs.md"],
        },
    },
];
