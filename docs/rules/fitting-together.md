# Fitting together: what goes with what

Each table: what is needed, and the check that fails when it is left out. *Review* means that no test sees it; those rows
stand again under [Not guarded](#not-guarded). How to build each piece is in the [patterns](../patterns/README.md).

## A new command

| Needed | Fails when left out |
|---|---|
| Name, words, help, icon, a place | `the_built_in_modules_register_without_problems`, `every_command_has_exactly_one_entry_and_every_entry_a_command`, `every_toolbar_command_has_an_icon`, `every_command_stands_in_a_workbench_a_bar_or_a_menu` |
| At most four large and six small items in its group | `the_checks_find_each_kind_of_problem` (registry) |
| `docs/TOOLS.md` written again | `tools_md_is_up_to_date` |
| An aim for assistants, when its group or id tells none | `every_command_and_every_study_has_one_aim` |
| The list of what agents see written again, its changes read | `the_list_of_what_agents_see_is_up_to_date` |
| Help that names only keys and choices the dialog has in that state | review |
| A new workbench: a recipe | `every_workbench_is_shown_by_a_recipe` |
| Open or closed to macros, with a reason | `every_command_is_open_to_macros_or_closed_for_a_reason` |
| A dialog agents can fill | `every_command_has_a_page_with_the_keys_of_its_dialog`; a new sort of row: the compiler |
| Its stored data: [a file format](#a-file-format) | the format tests |
| Every number a parameter | `every_stored_number_of_a_feature_is_a_parameter` |
| Tests: both ways in, errors, undo, save and open | review (the help must name a test that exists) |
| What was selected before is in its box | review; `session_selected_first_tests.rs` looks at a list of commands |
| A block in Artisan if it makes or measures a shape, or the reason why not | review |
| A [trial by hand](people.md#3-what-only-a-person-can-judge) by somebody who did not write it. Without it the command is not finished | nobody but people |
| A design note, and its row in the index | review |
| The tables of the guide | by hand: `tools/guide.py --check` |

## A new kind of study

| Needed | Fails when left out |
|---|---|
| Description and window, in both lists | `every_form_has_its_window`, `every_form_holds_together` |
| Words and icons | `everything_a_study_form_names_has_its_words_and_icons`, `every_kind_of_study_has_an_icon` |
| Every value of the material it reads named | `what_is_read_of_a_material_counts_in_the_stamp` |
| A number at the end; what drives it | `every_kind_gives_a_number`, the test in `acting.rs` |
| Family and question on the study map | `every_kind_has_a_family_a_name_and_a_question` |
| Its aim | `every_command_and_every_study_has_one_aim` |
| Its block in the design graph (comes by itself) | `every_kind_is_a_block_of_its_own` |
| Known answer, balance, mirrored and turned model, two meshes | review |
| What it leaves out, told with the result | review |
| Where it can compute, our proposal and the choice of the person ([hardware](hardware.md)) | review |

## A new block of Artisan

The command comes first; the block calls its operation with the same options.

| Needed | Fails when left out |
|---|---|
| Node type, button, size of its area | `every_block_is_a_known_node_type_and_named_once`, `an_area_shows_no_more_items_than_a_group_has_room_for`, `every_node_is_well_formed` |
| Help for each port | `every_geometry_node_has_help_for_each_port` |
| The same result as the command | `artisan_command_results_tests.rs`, for the blocks listed there; else review |
| A list, a tree, an empty branch; seed on a port | review |
| Its line in [artisan-coverage](../design/artisan-coverage.md) | review |

A block in use never changes its meaning: another meaning is another number behind the `@`.

## A new block of the design graph

| Needed | Fails when left out |
|---|---|
| Ports with own names, quantity and unit | `every_kind_has_ports_with_names_of_their_own` |
| Its words in the format | tests of `graph_format` |
| It comes unconnected; the person draws the wires | review |
| It runs again only when something it read has changed | `session_study_chain_tests.rs`, for the blocks there |
| A failed design is a row with its reason | review |

## A file format

Of our own ([docs/format](../format)):

| Needed | Fails when left out |
|---|---|
| Description of each member | `every_member_is_described_and_every_description_has_a_member` (graphs), the walk of `format/tests` (parts) |
| A sample that uses it | the round trip of all features; a sample of its own: review |
| The number: until the first public release additions belong to version 1; afterwards, before 1.0.0 too, as [kpart, 6](../format/kpart.md#6-versioning) says: a new optional member keeps it, everything else raises it with `cargo xtask format-bump` | the specification test compares the number only |
| Nothing renamed, nothing given another meaning, in the same number | `every_sample_opens_and_is_saved_as_it_was`, as far as the samples go |

Of others: the open standard named in the note; a round trip; bounds; what was not read is named; a filter in the file window; its
way for agents (`every_kind_of_document_finds_its_own_format_by_the_ending`).

## A new option

| Needed | Fails when left out |
|---|---|
| Declared beside the code that reads it, with words, default and range | `every_row_has_a_text_and_a_default_in_its_range` |
| It reads back what it writes | `every_setting_reads_back_what_it_writes` |
| It never reaches a document | `options_never_reach_the_document` |
| The default keeps what people have today | review |
| It has an effect; without one now it is not shown | review |
| Rare ones `.advanced()`; found by the words people use | review |

An option is no way out of a decision. Two ways that both serve: an option. One is better: that one.

## A message

| Needed | Fails when left out |
|---|---|
| It goes the common way (notice, error of a command, failed feature, status bar), so the panel has it | review |
| Nothing new lies over the view; only what stops the work until answered | review |
| A sentence with units and numbers as people read them; no word of the code | `spoken_texts_tests` |
| Agents get it with the answer to their call | `window_parity`, for questions |

## A repaired fault

| Needed | Fails when left out |
|---|---|
| Weight 1 to 3: the smallest file or journal that shows it stays as a test, which failed before | review |
| A file that somebody attached to a report never goes in: the rights in it are theirs. The same case is built anew by us | review |
| The siblings are tested ([judging](judging.md), 7) | review |
| A wrong result in a released version: [its notice](updates.md#a-wrong-result-in-a-released-version) | review |
| Its row in the [known faults](../KNOWN-FAULTS.md) stands under *Repaired, not yet in the download*, with the version that will bring it | review |

## Joining two branches

Each was right alone. After joining: build everything, then look for what one removed or renamed and the other began to use; lists
that both made longer (a line twice); numbers and places both gave out (ids, notes, decisions); then the tests of both.

## Not guarded

Rules on these pages that no test holds today, with the test that is missing:

| Rule | Missing test |
|---|---|
| Each command that makes a shape has a block or a reason | a list like that of the macros: block, or why not |
| A block gives what its command gives | the comparison over all pairs, not a sample |
| A command has a design note, a behaviour test and starts from a selection | a count of commands without, that may only fall |
| A repaired fault of weight 1 to 3 left a test | the numbers of closed issues with these labels held against the tests that name them |
| A repair release changes no result, file or interface | the known answers of the last release (above), the samples and the list of what agents see, held together at each `-rc` |
| An aim has a recipe | the same for aims (for workbenches there is one) |
| Documents of a public version from 1.0.0 on open in every later one | one folder of samples for each public version, never rewritten |
| Saving never writes over a file of another format version unasked | *Save As* and `save_file` onto such a file |
| Help and description fit the dialog in each state; what is new is found by plain words | keys and choices named in the help held against the dialogs a recipe opens; a phrase for each new command |
| An older program does not drop what it does not know | a file with an unknown member at every level, opened and saved |
| Results of studies are compared between versions | the known answers of the last release kept beside those of today |
| Nothing long runs on the thread of the window | a guard in debug builds around long operations |
| A decision does not hang on the clock | a list of the time limits with a reason, and a run with all of them at zero |
| No message past the panel; no words written in the window | a search over `kangal-app` like that for old names |
| Dialogs of all workbenches fit a small window and a large scaling; no text is cut off | all dialogs opened at five sizes and three scalings |
| Each long command can be stopped | each command that goes to the worker, asked for Stop |
| Every option has an effect | a test that changes each row and asks who read it |
| Words nobody uses | the turned test of `every_text_the_code_names_is_there` |
| A program built without composites, making or graphs | these three in `a_program_without_a_workbench_has_no_loose_ends` |
| A command crate depends on no other | a look at the manifests in `xtask` |
| Links, numbers of decisions and test names in `docs` hold | a check of the documents in `xtask` |
| Files between 600 and 1500 lines do not grow | a second, softer list in `file_size_tests` |
| Generated guide and licences are fresh | both `--check` runs as tests |
