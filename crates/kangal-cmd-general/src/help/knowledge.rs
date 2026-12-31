// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of parameters and formulas.

use super::{en, t, Dev, ToolHelp, NONE};

const KNOWLEDGE_FILES: &[&str] = &[
    "crates/kangal-model/src/params/knowledge.rs",
    "crates/kangal-cmd-general/src/commands/knowledge/mod.rs",
    "crates/kangal-cmd-general/src/modules/knowledge.rs",
];

const KNOWLEDGE_NOTES: &[&str] = &["docs/design/design-table.md"];

const PARAMETER_NOTES: &[&str] = &["docs/design/parameters.md", "docs/design/values.md"];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "formula",
    summary: t(
        "Lists the parameters of the part, adds user parameters and gives any parameter a value or a formula that drives it.",
        "Parçanın parametrelerini listeler, kullanıcı parametreleri ekler ve her parametreye bir değer ya da onu belirleyen bir formül verir.",
    ),
    when: t(
        "When values depend on each other (a pocket half as deep as the pad is high, a pattern spacing from a width), or to name the values a part is driven by. Every length, angle and count of a feature, and every sketch dimension, is a parameter.",
        "Değerler birbirine bağlı olduğunda (pedin yüksekliğinin yarısı derinlikte bir cep, bir genişlikten desen aralığı) ya da parçayı belirleyen değerlere ad vermek için. Bir özelliğin her uzunluğu, açısı ve sayısı ile her sketch ölçüsü bir parametredir.",
    ),
    steps: &[
        t(
            "Tools > Formula... opens the dialog with every parameter: the user parameters first, then each feature's numbers by path (Pad.1\\FirstLimit\\Length). Filter on name and Show narrow the list.",
            "Araçlar > Formül... tüm parametrelerle pencereyi açar: önce kullanıcı parametreleri, sonra yoluyla her özelliğin sayıları (Pad.1\\FirstLimit\\Length). Ada göre süz ve Göster listeyi daraltır.",
        ),
        en("To add a user parameter, choose its type (Length, Angle, Real, Integer, Yes or No, Text, Choice, Area, Volume, Mass, Force) and press New Parameter: Length.1, Angle.1, ... is added and selected. Rename it in the Name row; give a Choice its words in the Choices row, separated by semicolons."),
        t(
            "Select a parameter in the list. Its Value row takes a value in the display units; its Formula row takes a formula such as H * 2 or Pad.1\\FirstLimit\\Length / 2 + 5mm (empty removes it). A parameter driven by a formula shows the formula's value with f(x).",
            "Listeden bir parametre seçin. Değer satırı görüntü birimlerinde bir değer alır; Formül satırı H * 2 veya Pad.1\\FirstLimit\\Length / 2 + 5mm gibi bir formül alır (boş bırakmak kaldırır). Formülle belirlenen bir parametre formülün değerini f(x) ile gösterir.",
        ),
        t(
            "In any feature dialog, type =H*2 (or any formula naming a parameter) into a value row, or use the f(x) button beside it; the row shows f(x) and is not dragged until the formula is removed. At OK the formula drives the feature's number.",
            "Herhangi bir özellik penceresinde bir değer satırına =H*2 (ya da bir parametre adı içeren herhangi bir formül) yazın veya yanındaki f(x) düğmesini kullanın; satır f(x) gösterir ve formül kaldırılana kadar sürüklenmez. Tamam'da formül özelliğin sayısını belirler.",
        ),
        en("Delete parameter deletes a user parameter. When formulas, rules or checks read it, they are listed first, and These formulas says what becomes of them: they keep the value it has now, or they are deleted too; Delete Now does it. Remove formula leaves the value as it is. OK or Cancel closes the dialog."),
        t(
            "Keyboard: every change applies the moment it is made, so Enter in the Value, Formula or Name field applies that field and the dialog stays open; Tab moves to the next widget and also applies. Only OK closes the dialog (Esc closes it too). The list shows about ten parameters before it scrolls.",
            "Klavye: her değişiklik yapıldığı anda uygulanır; Değer, Formül veya Ad alanında Enter o alanı uygular ve pencere açık kalır; Tab sonraki öğeye geçer ve uygular. Pencereyi yalnızca Tamam kapatır (Esc de kapatır). Liste kaydırmadan önce yaklaşık on parametre gösterir.",
        ),
    ],
    inputs: &[
        t(
            "Formulas: numbers with units (mm, cm, m, in, deg, rad), + - * / ^, parentheses, sin cos tan asin acos atan sqrt abs min max round floor ceil, pi, and parameter names (a name with spaces in backquotes). A number without unit is mm in a length and degrees in an angle.",
            "Formüller: birimli sayılar (mm, cm, m, in, deg, rad), + - * / ^, parantezler, sin cos tan asin acos atan sqrt abs min max round floor ceil, pi ve parametre adları (boşluklu bir ad ters tırnak içinde). Birimsiz bir sayı uzunlukta mm, açıda derecedir.",
        ),
        t(
            "A formula of the wrong kind (an angle for a length), one that reads itself through others, or one with an unknown name is refused with the reason.",
            "Yanlış türde bir formül (uzunluk için açı), kendini başkaları üzerinden okuyan ya da bilinmeyen bir ad içeren formül nedeniyle reddedilir.",
        ),
        en("More, for a user parameter: Smallest value, Greatest value and Allowed values (separated by semicolons) say what it may be. A value outside is refused; the present value moves to the nearest one allowed; a formula that gives another value is an error. With allowed values a list to choose from stands under the Value row. Comment is free text; Move Up and Move Down change its place in the tree and the lists."),
        en("Conditions: if(Width < 50mm, 8mm, 10mm) gives one of two values of the same kind; < <= > >= = <>, and, or, not, yes and no. Texts stand in quotes and are joined with +; text(Width, 1) writes a number with one decimal. Yes is not the number 1."),
        en("Whether a feature is there is a value too: type Active into the filter and give Pocket.1\\Active the formula Width > 50mm. Such a feature cannot be switched by hand."),
        en("A kept measure gives its readings to formulas, as Measure.1\\Volume or Measure.1\\Distance; Measure.1\\Mass when the body has a material. It is read as the body is just after the last feature above the measure, so a later feature may follow it. Values that would read each other in a circle are refused, with the way round."),
        en("More: Important puts a user parameter on top of the lists; Folder gathers parameters under one name in the tree."),
        en("More, for a parameter with a formula: Formula active, switched off, lets the formula rest; the value stays as it is."),
    ],
    creates: t(
        "User parameters and relations, shown in the tree under Parameters and Relations; each change is one undo step.",
        "Ağaçta Parametreler ve İlişkiler altında gösterilen kullanıcı parametreleri ve ilişkiler; her değişiklik bir geri alma adımıdır.",
    ),
    shortcuts: t(
        "No shortcut of its own; double-click a parameter or relation in the tree to open the dialog on it. Right-click a sketch dimension > Edit formula... opens the dimension's own dialog with its formula line open. In this dialog Enter applies the field and the dialog stays; OK closes it.",
        "Kendi kısayolu yok; pencereyi onda açmak için ağaçta bir parametreye ya da ilişkiye çift tıklayın. Bir sketch ölçüsüne sağ tık > Formülü düzenle... ölçünün kendi penceresini formül satırı açık olarak açar. Bu pencerede Enter alanı uygular ve pencere açık kalır; Tamam kapatır.",
    ),
    tips: t(
        "Renaming a feature or a parameter keeps every formula working (formulas store ids). Changing a parameter updates only the features that read it. A formula that breaks later (a value out of a function's range) is an update error of the feature it drives. Agents use list_parameters, add_parameter, set_parameter, set_formula, rename_parameter and delete_parameter, and set_field with a formula string.",
        "Bir özelliği ya da parametreyi yeniden adlandırmak her formülü çalışır bırakır (formüller kimlik saklar). Bir parametreyi değiştirmek yalnızca onu okuyan özellikleri günceller. Sonradan bozulan bir formül (bir fonksiyonun aralığı dışında bir değer) belirlediği özelliğin güncelleme hatasıdır. Ajanlar list_parameters, add_parameter, set_parameter, set_formula, rename_parameter ve delete_parameter araçlarını ve formül metniyle set_field'ı kullanır.",
    ),
    dev: Dev {
        code: "params::Parameters (DocState::parameters), params::expr (parser, evaluator, dimensions), params::fields (feature numbers by path), Document::apply_relations in Session::refresh; commands::formula::FormulaCommand; session_params.rs (operations, formulas of dialog rows); units::NumberFormat",
        files: &[
            "crates/kangal-model/src/params/mod.rs",
            "crates/kangal-model/src/params/expr.rs",
            "crates/kangal-model/src/params/fields.rs",
            "crates/kangal-cmd-general/src/commands/formula.rs",
            "crates/kangal-cmd-general/src/commands/formula_details.rs",
            "crates/kangal-cmd-general/src/commands/formula_delete.rs",
            "crates/kangal-model/src/params/value.rs",
            "crates/kangal-model/src/params/logic.rs",
            "crates/kangal-model/src/params/graph.rs",
            "crates/kangal-model/src/params/limits.rs",
            "crates/kangal-core/src/session_params.rs",
            "crates/kangal-core/src/units/mod.rs",
            "docs/design/parameters.md",
            "docs/design/values.md",
        ],
        events: "run(\"formula\"); set_field / set_field_text / press / list rows of the dialog; Session::add_parameter, set_parameter, set_formula, remove_formula, rename_parameter, delete_parameter, set_field_formula, clear_field_formula; MCP list_parameters, add_parameter, set_parameter, set_formula, rename_parameter, delete_parameter",
        data: "DocState::parameters: user parameters, relations with stored formulas ({u:3} * 2); feature numbers stay in their features",
        kernel: "",
        tests: &[
            "crates/kangal-commands/src/core_tests/expr_tests.rs::dimension_errors_are_clear",
            "crates/kangal-model/src/params/tests.rs::cycles_dimension_errors_and_unknown_names_are_refused_with_the_reason",
            "crates/kangal-model/src/params/fields/tests.rs::every_stored_number_of_a_feature_is_a_parameter",
            "crates/kangal-commands/tests/general/session_params_tests.rs::a_formula_typed_into_a_dialog_row_drives_the_feature",
            "crates/kangal-commands/tests/general/session_params_tests.rs::changing_a_parameter_reruns_only_the_features_that_read_it",
            "crates/kangal-commands/tests/general/session_params_tests.rs::the_formula_dialog_adds_edits_and_deletes_parameters",
            "crates/kangal-commands/tests/general/session_param_limits_tests.rs::a_bracket_width_from_a_list_of_sizes",
            "crates/kangal-model/src/params/limits.rs::a_sheet_thickness_from_a_list_and_a_width_in_a_range",
        ],
        notes: &["docs/design/parameters.md", "docs/design/general-options.md"],
    },
},
    ToolHelp {
        id: "know_design_table",
        summary: en("A table of sizes (configurations) that drives parameters: one row is active and sets them."),
        when: en("For a family of parts, such as bearing housings or flanges in several sizes, kept in one part."),
        steps: &[
            en("Name the dimensions that change (user parameters) and drive the features with formulas."),
            en("Tools > Design Table...: click the parameters to include and press Create from current values, or press Open file... for a CSV or tab separated file; columns named like parameters are associated by name."),
            en("Add one row per size in the Table box or in the file. Click a row to make it the active configuration."),
        ],
        inputs: &[
            en("Table text: header row of column names, optionally with a unit, as Bore (mm); one row per configuration. Numbers without a unit are mm and degrees."),
            en("Associations: a column and a parameter, or Associate by name, or Create parameters."),
        ],
        creates: en("A design table (DesignTable.1) under Relations and its configuration parameter DesignTable.1.Row, which a formula or a rule can drive. Each change is one undo step."),
        shortcuts: en("Double-click the table in the tree to reopen it."),
        tips: en("The table is stored in the part. A part that is opened reads no linked file: press Synchronize from file, or Update. After that a change of the file is reported when you come back to the window; in a network only when you ask again. A cell that gives no value is refused with its row and column."),
        dev: Dev {
            code: "commands::knowledge::DesignTableCommand; params::table, params::knowledge",
            files: KNOWLEDGE_FILES,
            events: "run, select list rows, set_field, set_field_text (f_dt_text), press, import_file, ok",
            data: "Parameters::tables (DesignTable { columns, rows, links, row, file })",
            kernel: "none",
            tests: &["crates/kangal-commands/tests/general/session_design_table_tests.rs::a_bearing_housing_family_follows_its_table"],
            notes: KNOWLEDGE_NOTES,
        },
    },
    ToolHelp {
        id: "know_rule",
        summary: en("Conditions that set parameters: if ... { name = value } else { ... }."),
        when: en("When a value changes by cases, such as more stiffening ribs on a thin wall."),
        steps: &[
            en("Tools > Rule..., type the statements (click a parameter in the list to insert its name) and press OK."),
        ],
        inputs: &[
            en("Rule: name = formula lines and if condition { } else if condition { } else { } blocks; conditions use < <= > >= == <> with and, or, not. A rule also sets yes or no, texts, choices and whether a feature is there: Pocket.1\\Active = no."),
        ],
        creates: en("A rule (Rule.1) under Relations. The parameters it sets cannot take a formula or a table column. One undo step."),
        shortcuts: en("Double-click the rule in the tree to edit it."),
        tips: en("A branch that does not set a parameter leaves it as it is."),
        dev: Dev {
            code: "commands::knowledge::RuleCommand; params::rule, params::condition",
            files: KNOWLEDGE_FILES,
            events: "run, set_field_text (f_rule_body), ok",
            data: "Parameters::rules (Rule { body })",
            kernel: "none",
            tests: &["crates/kangal-commands/tests/general/session_design_table_tests.rs::a_rule_sets_parameters_by_cases"],
            notes: KNOWLEDGE_NOTES,
        },
    },
    ToolHelp {
        id: "know_check",
        summary: en("A condition that should hold, shown green or red in the tree."),
        when: en("To guard a design rule, such as a minimum wall thickness, across every size of a family."),
        steps: &[
            en("Tools > Check..., choose Silent, Information or Warning, type the condition and the message, press OK."),
        ],
        inputs: &[
            en("Condition: two formulas compared, such as Wall >= 3mm, joined with and, or, not."),
            en("Message: what is said when it is violated."),
        ],
        creates: en("A check (Check.1) under Relations. It never changes the model. Information and Warning checks say so when they become violated."),
        shortcuts: en("Double-click the check in the tree to edit it."),
        tips: en("Add one before switching configurations of a design table."),
        dev: Dev {
            code: "commands::knowledge::CheckCommand; params::condition, Document::check_results",
            files: KNOWLEDGE_FILES,
            events: "run, set_field, set_field_text, ok",
            data: "Parameters::checks (Check { kind, condition, message })",
            kernel: "none",
            tests: &["crates/kangal-commands/tests/general/session_design_table_tests.rs::a_check_says_when_the_wall_is_too_thin"],
            notes: KNOWLEDGE_NOTES,
        },
    },
    ToolHelp {
        id: "know_equal",
        summary: en("Makes numbers of the part equal and keeps them so: one parameter drives them all."),
        when: en("When the same size appears in several features, such as one wall thickness, one fillet radius or one hole pitch, and must change in one place."),
        steps: &[
            en("Tools > Equivalent Dimensions..., click each parameter in the list; the filter narrows it. After the first only parameters of its type are offered."),
            en("Change the value if they should take another one, give the parameter a name if you like, press OK."),
        ],
        inputs: &[
            en("Stay equal: the parameters taken. A click on one lets it go."),
            en("Value of all: at first the value of the first one taken."),
            en("Name of the parameter: empty gives EquivalentDimensions.1."),
        ],
        creates: en("A user parameter and a formula on each of the numbers, as one undo step."),
        shortcuts: en("Double-click the parameter in the tree to change the value of all."),
        tips: en("Parameters a formula, table or rule sets already are not offered: remove that first in Formula."),
        dev: Dev {
            code: "commands::knowledge::EqualCommand; params::dependence, Document::make_equal",
            files: KNOWLEDGE_FILES,
            events: "run, set_field (f_know_params, f_equal_chosen, f_equal_value), set_field_text (f_equal_name), ok",
            data: "Parameters::user and Parameters::relations",
            kernel: "none",
            tests: &["crates/kangal-commands/tests/general/session_knowledge_more_tests.rs::two_pads_stay_as_high_as_each_other"],
            notes: PARAMETER_NOTES,
        },
    },
    ToolHelp {
        id: "know_inspector",
        summary: en("Shows what a parameter is computed from, what follows it, and what another value would change."),
        when: en("Before changing a value of a part with many formulas, or to find out why a value is what it is."),
        steps: &[
            en("Tools > Knowledge Inspector..., click a parameter. Computed from and Followed by list the others; those reached through another one stand further in. Click one of them to go on to it."),
            en("Type a value in What if it were: Would change lists every parameter with its value now and then. The part stays as it is."),
            en("Use this value sets it, or close the window."),
        ],
        inputs: &[
            en("Parameters: the one to look at."),
            en("What if it were: only for a parameter nothing sets."),
        ],
        creates: en("Nothing, unless Use this value is pressed (one undo step)."),
        shortcuts: NONE,
        tips: en("The list shows values, not shapes: a feature that fails with the new value is seen only after it is used."),
        dev: Dev {
            code: "commands::knowledge::InspectorCommand; params::dependence, Document::{dependent_params, what_if}",
            files: KNOWLEDGE_FILES,
            events: "run, set_field (f_know_params, f_insp_try), press (f_insp_use), ok",
            data: "none",
            kernel: "none",
            tests: &["crates/kangal-commands/tests/general/session_knowledge_more_tests.rs::another_width_is_tried_before_it_is_used"],
            notes: PARAMETER_NOTES,
        },
    },
    ToolHelp {
        id: "know_sizes",
        summary: en("Searches sizes of the part within limits for the least mass or surface, or for a wished volume."),
        when: en("To make a part lighter without setting up a study, to find the height at which a block or a container has a given volume, or the shape of a given volume with the least surface. When stresses or temperatures decide, use Parameter Study instead."),
        steps: &[
            en("Tools > Find Sizes..., click each size that may change in the list of parameters; the filter narrows it."),
            en("Click a size in May change and set its smallest and largest value. At first they are half and twice what it is now."),
            en("Choose Mass or Surface. For a wished volume tick The volume is to be and type it."),
            en("Press Search. Found shows every size, the mass, the surface and the volume, now and then. The part stays as it is."),
            en("Use these sizes changes the part, or close the window."),
        ],
        inputs: &[
            en("May change: one to four lengths, angles or numbers that no formula, table or rule sets. Counts are not searched."),
            en("As little as possible of: the mass with the materials of the bodies, or the surface. Shown bodies count, as in Measure Inertia."),
            en("The volume is to be: the volume of the material. The last size of the list is set so that every design has it; the others are searched. With one size nothing else is left to choose."),
        ],
        creates: en("Nothing, unless Use these sizes is pressed (one undo step)."),
        shortcuts: NONE,
        tips: en("The checks of the part (Tools > Check) are limits too: a design that breaks one is refused, and so is one with a feature that cannot be made. The mass alone nearly always ends at the limits, so say with a check what the part must keep. With several sizes and a check that ties them together the result can be a little heavier than the very best one; the search goes downhill from the part as it is, so another start can lead to another design. Sizes are found to 0.001 mm or degree; the one that sets the volume is not rounded. The volume inside a container is not known here: draw what is inside as the body, and shell it afterwards, or give it a parameter with a formula."),
        dev: Dev {
            code: "commands::knowledge::SizesCommand, sizes::seeking::best, sizes::trying::Trial",
            files: &[
                "crates/kangal-cmd-general/src/commands/knowledge/sizes/mod.rs",
                "crates/kangal-cmd-general/src/commands/knowledge/sizes/seeking.rs",
                "crates/kangal-cmd-general/src/commands/knowledge/sizes/trying.rs",
                "crates/kangal-cmd-general/src/modules/knowledge.rs",
            ],
            events: "run, set_field (f_know_params, f_size_sizes, f_size_from, f_size_to, f_size_least, f_size_holds, f_size_volume), press (f_size_search, f_size_use, f_size_drop), ok",
            data: "none",
            kernel: "kangal_calibrate::search::lowest; the mass of the solids",
            tests: &["crates/kangal-commands/tests/general/session_find_sizes_tests.rs::a_can_of_a_wished_volume_is_as_high_as_it_is_wide"],
            notes: &["docs/design/find-sizes.md"],
        },
    },
];
