# Ten cases, walked through

Told generally, from real ones. The numbers are the steps of [judging.md](judging.md).

## 1. The cut of a large product shows holes

*"I cut a machine in two and some parts look hollow that are not."*
Understood (1), not known (3), other than the truth (5): a fault. The measure of the section is right, so no wrong number, but a
picture that says "hollow" is believed: weight 3 (6). One part or all? Each body whose faces lie in the cut (7): a class.
The cause lies in the drawing of the cut, not in the solid (8): [session and window](session-and-window.md).
Repaired for every body, tried on a product with equal parts, one part mirrored, one see-through; lesson 7 beside it.
**Told:** what looked wrong, that measures were right, the version with the repair. `bug` `weight:3` `at:session-and-window`

## 2. A progress bar that was not true

*"It said 90 % for ten minutes, then began again."*
A fault (5), weight 5 by its looks. But people stop computations because of it: weight 4 (6). The bar counted tries that were
begun; the same place serves every long operation (7). So the rule went where all steps pass: a whole is one only while it stays, the
bar never goes back, and without a known whole there is none (8). `bug` `weight:4` `at:session-and-window`

## 3. A dish antenna

*"A tool that draws the dish of a ground station and tells its gain."*
A wish (5). The need: one thing of one trade (9). Nothing near it could take it as an option (10). The test of the name fails:
the sentence needs the job (11). Plugin. Its general half, currents on the skin of large bodies, is a study and stays in the program.
It had been built in the program; so the dialogs, words, help, aims and tests went in one piece of work. `enhancement` `to:plugin` `at:analysis`

## 4. A wound pipe twists when it is pulled

*"My layup is plus and minus the same angle. Why does the pipe turn?"*
Arithmetic says a balanced wall does not twist (5). A number that looks right and is wrong: weight 1 (6). The plies were laid all plus, then
all minus; wound cloth is woven through (7: closed and open walls, pull and warmth). Repaired where the winding becomes a layup
(8, [composites](composites.md)), with a test of the balance and not of one number. The changelog tells on top which studies change.
**Told at once:** do not rely on the twist of wound walls until the repair. Had it been in a released version: a notice within two working days, with
the kinds of layup that are hit and what to compute again ([updates](updates.md#a-wrong-result-in-a-released-version)). `bug` `weight:1` `confirmed` `at:composites`

## 5. "The icons are too small"

A wish (5) that exists (3): *Customize Interface*, page *Look*. **Told:** where it is. When a second person asks: the
search does not know the word they used, or the place is wrong; add the word. No second option is built. `question` `at:guide`

## 6. A study of a new kind

*"How many hours does this hot part last, with a start each morning?"*
Something near exists (10): the study that follows a part while its loads grow lets it creep for so many hours. But it gives a
shape after a time, and here a life is asked for, from hours, starts and stops: another answer from other inputs. So a new kind, by the
[list](fitting-together.md#a-new-kind-of-study): its description, its window, the physics in the crate for fatigue without a window,
held against rupture tests from the literature. Card on the study map, stamp, report and the block of the design graph came by
themselves. The note says what it leaves out. `enhancement` `to:program` `at:analysis`

## 7. A new block

*"A block for a bead weld between two plates in my graph."*
Is there a command? Yes, *Weld Edge* for the bevel and the weld of a product (10). For the bevel: a thin block over the same
operation, same options, compared with the command ([artisan](artisan.md)). The weld of a product: graphs are of parts, so not now, and
the reason stands in the table of what is covered. `enhancement` `to:program` `at:artisan`

## 8. A stored name is to change

*"The studies have new names in the window. The files should say the same."*
Nobody who uses the program asked (9). Before 1.0.0 it can be done at once: names, samples and description together, no
old name kept beside, a new number of the format, and on top of the changelog that older files do not open and what to do; where reading the old
word costs little, it is read. Ask first whether it is worth that to those who have files. From 1.0.0 on the answer turns: the name in the
window changes, the word in the file stays, for every saved file would be read wrongly by one of two versions. If the meaning itself has to change: a new member beside the old one, a new number of the
format, a step from old to new, a sample of each ([documents](documents.md), [updates](updates.md)). `at:documents`

## 9. A pull request with a fine fillet, partly from another project

Step 4 ends it for the code: it is under a licence that would bind us, and the rights cannot be given over by the one who sends it. The
case it repairs is good. **Told:** thanks; why the code cannot come in; that we take the shape as a fault of the class "corner of three
rounds", and will solve it on our own from the geometry. Nobody who will write the repair reads the code closely.
`rights` `needs-own-words`, and a new issue `bug` `weight:3` `at:geometry`

## 10. Outside our field

*"Can it do the accounts of my workshop?"*
A wish, one that no branch of the tree carries (11, 12): the numbers of a cost check are ours, books are not. No, with what helps: the cost
table and the bill can be saved as a table and taken into the program they use. `declined`

## What the ten show

| Asked first | Would have gone wrong without it |
|---|---|
| Where does the cause lie? | 1 would have been searched in the solid |
| One or a class? | 2 would have been mended in one command |
| What is the sentence without the job? | 3 would have stayed in the program |
| What must stay the same? | 4 would have been tested with the wrong number |
| Does it exist? | 5 and 6 would have grown twins |
