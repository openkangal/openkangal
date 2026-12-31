# Lessons: thirty rules from our own faults

Read out of the repairs of the last weeks (about 3500 changes, their subjects, the notes and the comments that tell a
decision). A rule stands here only when its kind of mistake came at least twice or cost much. **Cases** is a rough count
of the repairs behind it. **Guard**: what holds the rule today; *review* means only the reader of the change does.
The heaviest stand first in each part.

## Results that must be true

| # | Rule | Why, with an example | Where | Guard | Cases |
|---|---|---|---|---|---|
| 1 | "No number" is never small, settled or nought. Write a comparison so that it fails when there is no number | The largest change of a round was no number, the loop took it for quiet and gave the result out | all engines, geometry | `lost_nan_tests`, checks at the end of a study | 27 |
| 2 | Everything a result reads counts in its stamp | A temperature or a value of the material was changed, and the old result stayed "up to date" | analysis, graphs, kept geometry | `reads_tests`, `session_stamp_tests` | 11 |
| 3 | Who changes what a shared function promises looks at all its users; a shortcut is asked for by name | An early stop meant for the clash check also cut short the measured distance | geometry, base | review; a name of its own (`nets_within`) | 3, dear |
| 4 | Limits count work, not time. Time may only end what can stay undecided, and that is told | A clash check gave another answer on a busy computer, as its five seconds were over | clash, search, solvers | review | 6 |
| 5 | Numbers are tested by what must stay the same: balance, symmetry, mirrored, turned over, moved, other units, the other order | Plies laid plus on minus in one order made a wound pipe twist when pulled | analysis, composites, motion | tests, one engine at a time | about 30 |
| 6 | A result does not hang on cells or triangles beyond what is told | The pressed side of a bearing load was not found on coarse elements | textures, flow, paths | tests with two sizes, for some | 20 |
| 7 | Seen is not computed: a mesh for the screen reaches no result, and a picture does not lie about the shape | The coloured cut of a section did not cover the whole cut, and looked like a hole | view, kernel, exchange | a type of its own for drawn meshes; review | about 10 |
| 8 | Nothing is counted twice: each amount has one place where it is added | The heat of melting stood in the store of warmth and again as a source | analysis, cost, mass | balance tests | 6 |
| 9 | An answer as good as the numbers allow is taken; a fixed smallest error is not asked for | A correct vibration of a slender part was refused | solvers | tests at the ends of the range | 5 |
| 10 | The thing itself is asked, not its box | The cell of a pattern was as large as the roomy box round the body | clash, patterns, textures | review | 4 |
| 11 | A known answer is worked out by a second way, never copied from the program | Several volumes that tests expected were wrong themselves and had to be worked out again by hand | all tests of numbers | review | about 15 |
| 12 | One input gives one output, with any number of threads: sums in a fixed order, ties by number, chance with a seed | A mesh hung on the order of a hash table, so two runs gave two meshes | engines, textures, graphs | tests with one and many threads, for some | 7 |

## People must be able to rely on it

| # | Rule | Why, with an example | Where | Guard | Cases |
|---|---|---|---|---|---|
| 13 | Nothing is refused, left out or cut short without a word: what, why, what would do | Clicks of an agent that hit nothing were ignored, and it went on as if they had worked | everywhere | `spoken_texts_tests` for the wording; review | about 60 |
| 14 | What was entered is kept: typed text, picks, a dialog that refused OK, a stopped search | Opening a file from its place could drop the unsaved changes of the document that stood open from it | dialogs, graphs | `dialog_behaviour.rs`; review | 12 |
| 15 | What was selected before the command is in its box | Faces were picked, the command opened and its list was empty | all commands with boxes | `session_selected_first_tests.rs`, a list | 4 sweeps over many commands |
| 16 | Of two that fit equally none is taken by chance; the person or a told rule decides | Of several files that held the same component and differed, one was taken in silence | picks, files, products | review | 8 |
| 17 | It is always clear which document is meant; "the last one that asked" and "the one in front" are not the same | A file sent by a script went to the document that had asked for a file last, not to the one the script worked in | session, workspace, agents | tests of the workspace | 4 |
| 18 | A crash never takes the work: files are written beside and moved over, the unsaved is kept | A lost graphics card closed the window with an unsaved part | window, files | recovery tests, `damaged_files_tests` by hand | 16 |
| 19 | Progress counts what is done, a forecast only what was measured; where the whole is unknown there is no bar | The bar ran to its end and began again, as it counted tries that were begun | long operations | one place holds the rule (`progress_bar.rs`) | 5 |
| 20 | Numbers in sentences are for people: few digits, unit, their decimal sign. Numbers for programs keep a point and all digits | A refusal said `84.29999999999998` | words, agents, files | one way for all (`readable`), its tests | 12 |
| 21 | A thing the person did not touch behaves as before: a new choice begins at what was | How far an edge may turn and still be followed became a setting; untouched, every part stays as it was | options, commands | samples open as they were | a habit |
| 22 | What leaves the program for a machine trusts nothing that came before it | After a change of tool the first fast move ran at the height of the change, as a place told before was left out | tool paths | the program is read back and followed | 3 |

## Fast, and small enough

| # | Rule | Why, with an example | Where | Guard | Cases |
|---|---|---|---|---|---|
| 23 | Work over the whole model never runs on the thread of the window, changes of the view included | Changing the accuracy of a large product stopped the window for 23 seconds | window, dialogs | review; `standstill.rs` tells the person | 19 |
| 24 | Each repetition has an end that is counted, and each growth a bound | A skin beside a joined detail was split without end | meshers, solvers, readers | tests of single loops | 14 |
| 25 | A thing has one owner; others borrow it with a place | A product kept the triangles of a screw once more for each place of it | products, view, meshes | review; `Arc` and a place | 10 |
| 26 | First ask whether there is room, then ask for less; never assume memory, a graphics card or a right | A full card closed the program | view, solvers, updates | tests with a small card | 8 |

Whether people can use it is a page of its own: [people.md](people.md).

## How we work

| # | Rule | Why, with an example | Where | Guard | Cases |
|---|---|---|---|---|---|
| 27 | Joining two right branches can be wrong: build all, look for what one took away and the other began to use, and for doubled lines | One removed a function that the other had begun to call; a text name stood twice | joins | compiler, registry checks; for documents review | 18 |
| 28 | A test asks for what must hold, not for a place, a count, an order or the corner that rounding chooses | Tests of the window held a fixed number of icons and broke with each new one | tests | review | about 35 |
| 29 | What is written before it was built is not finished. It says so, and is built and tested before the next thing stands on it | Many changes in a row were "not built yet"; faults of the first showed after the tenth | all | `cargo` before a join; the note in the change | many |
| 30 | A rule or a number stands in one place and is asked there; a decision has its reason above it | Each tool path had its own rule for the grid of the raw piece, and metal beside it was counted as cut away, until one rule served all | everywhere | review | about 20 |

## Habits that proved good

- A file begins with `//!`: what it holds, and the note that tells why.
- What was cut short is not kept for the next time as if it were whole.
- Bounds are rounded to the safe side, and the line says so.
- The largest piece of work first, so that the last thread does not wait.
- Random tests print their seed.
- Numbers given out (ids) are never used again.
- A log goes to its file, never into the answer for a program.
- The physics in a crate without window and document, so that it can be held against a book.
