# Fit for people

A thing that works and that nobody can use is not finished. Our tests ask whether the result is right; they have mostly not asked whether a
person gets there. This page holds for every branch. What went wrong with us: a note lay over the view until it was pressed; a bar
stood full while the work went on; a window looked dead though it computed; a change of the view took 23 seconds; a shape nobody had asked for stood
there; a refusal spoke with fifteen digits; one could look through a cut; the program waited and did not say for what.

## 1. What a person may expect

| Question or wish | The rule |
|---|---|
| What can I do now? | The command in work says its next step. A button that is off says why |
| What is it doing? | Work that lasts has a name in plain words and something that moves |
| How long? | A bar only where the whole is known. Else the round, the time so far, and what is still off |
| How do I stop it? | Stop is in the same panel, and works. What was there before stays |
| How do I go back? | Escape leaves the innermost thing: list, menu, tool, dialog. Undo takes back one command |
| First time, no guide | From an empty window to a first solid by what is on the screen. Nothing stands in the part that the person did not make |
| Same thing | Has the same place, word, icon and key everywhere |
| Names and units | Those of a designer and of the shop, not of the code. The unit stands beside the number |
| Refused | What, where, and what to do next. The dialog stays, with all values |
| First values | Give a sensible result on a part of usual size; the last one used comes back where that helps |
| Common and rare | What each use needs is in sight; the rest is folded, and says that it is there when it is not as usual |
| Keyboard and mouse | Each way goes to the end alone. Tab in reading order, Enter is OK, Escape is Cancel |
| Screen | Usable in the smallest window the program allows and at 100 to 200 % scaling; dark and light. *Up to 200 %: proposed* |
| Colour | Never alone: a sign, a word or a line goes with it. Text 4.5 to 1 against its ground, lines and signs 3 to 1 (`ink.rs`) |
| Calm | Nothing jumps, blinks or covers the work. A row that comes or goes does not move the button under the mouse |

**Limits of time.** Measured on an ordinary computer, not the fastest.

| What | Limit | From |
|---|---|---|
| A press shows that it was felt | 0.1 s | *proposed*: slower feels like no answer |
| Short work changes nothing on the screen | up to 0.3 s | `QUIET` in `long_ops.rs` |
| First sign that it works, with its name | after 0.3 s | the same |
| Stop | with that sign, once the work asks whether to stop | `waiting_panel.rs` |
| Stop has stopped | 2 s | *proposed*: longer, and people end the program |
| The window without a frame | never over 0.5 s; told in the log | `standstill.rs` |
| Turning the view of a large product | 30 pictures a second, never under 10 | *proposed*: below that the hand overshoots |
| Dragging in a sketch | one solution under 16 ms | [solver](../design/solver.md) |
| Time foretold | only for what was measured on this computer, as a span | [long operations](../design/long-operations.md) |

## 2. What a test can guard

| Rule | Test today |
|---|---|
| Nothing outside the window or one over the other | `nothing_is_laid_out_outside_the_window_or_overlaps`: ribbon of Part Design and Sketcher, five sizes. Dialogs, other workbenches, scaling: none |
| Buttons of a dialog in sight | `the_buttons_stay_in_sight_when_the_dialog_grows`: one dialog. All dialogs: none |
| Texts cut off | none |
| Contrast | `words_of_the_light_theme_are_read_on_all_its_grounds`, `warning_and_failure_text_keep_their_contrast_on_both_themes`. Colours over the 3D view: none |
| Colour with a sign | none |
| Tab, Enter, Escape | `app_tool_keyboard_tests.rs`, `enter_confirms_the_dialog_with_the_value_being_typed`, `escape_closes_an_open_list_and_leaves_the_dialog`: samples. Order in each dialog: none |
| A name, a movement and Stop while it works | `the_panel_tells_the_step_moves_and_passes_stop_on`, `only_work_that_asks_can_be_stopped`. That each long command asks: none |
| Short work shows nothing | `short_work_shows_nothing` |
| What is pressed meanwhile is not lost | `what_is_pressed_waits_until_the_panel_stands` |
| Time of a frame | the log only; no test |
| Empty OK names what is missing | `dialog_behaviour.rs`, solids and sketcher. Others: none |
| First values that give a result | `every_form_opens_with_sizes_that_can_be_made`, stamps of sheet metal only |
| Readable numbers, no words of the code | `spoken_texts_tests` |
| A refusal says what to do next | none; review |

## 3. What only a person can judge

**The trial by hand.** For each new command and each changed dialog, before it counts as finished.

- **Who:** somebody who did not write it and does not look at the code. Once in a while somebody new to the program.
- **What:** a real part or product of several steps in which the command is needed, not a cube. Mouse and keyboard only. The guide only when stuck, and
  that is noted.
- **How:** the task is said in one sentence, not the way. The one who watches is silent.
- **What does not count:** a script, a test that presses buttons, or a trial by an agent. They are useful, they find other things, and they are
  never written down as a trial by hand.

| | The sheet |
|---|---|
| 1 | Did you find the command without help? Where did you look first? |
| 2 | Did you know at each moment what it wanted from you? |
| 3 | Which word, sign or unit did you not understand, or read wrongly? |
| 4 | Where did you stop for more than ten seconds? |
| 5 | What did you undo, or do again? |
| 6 | Were the first values of use? Which did you always change? |
| 7 | When it refused: did you know what to do next? |
| 8 | When it worked for long: did you know that, and could you stop it? |
| 9 | Did anything jump, cover your work or surprise you? |
| 10 | Is the result what you meant, and how did you make sure? |

Written down: date, version, screen and scaling, the task, the time, each place of stopping. No name of the person. It goes to the issue or the
note of the command. Two people stop at the same place: a fault of the place, judged as [any other](judging.md).

**Before each release,** on its candidate: five to eight everyday jobs, done by a person who did not write what is tried, from the start of the program to the saved
file, with time and places of stopping, held against the release before. A job that cannot be finished holds the release back.
The jobs of a release stand in its checklist.

**A notice of a wrong result is for people too:** somebody who did not write it reads it and can say whether their own work is hit, and what to do.
