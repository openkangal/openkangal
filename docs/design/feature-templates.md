# Feature templates

A template is a set of features kept with names for what they stand on and for their
values, to be made again elsewhere. It rests on selection sets and groups
([selection.md](selection.md)) and on Copy and Paste
([features.md](features.md) §15).

## 1. What it does

A boss with its ribs and holes, drawn once, can be made again on another face, with
other sizes, in any part.

1. Select the features (or click their group) and choose **Save as Template...**
   The dialog has found the inputs by itself and gives them names. With exactly
   the features of a template selected it edits that template.
2. In another part choose **Insert Template...**, pick it, and click what each
   input asks for. The preview appears when the last one is filled, and values
   can be changed before OK. "Insert again" keeps the command going.
3. The features are ordinary features afterwards, in a group with the
   template's name. One undo step takes the whole insertion back.

## 2. Words

- **Template**: a set of features kept with named inputs and named values.
- **Input**: a piece of geometry outside the set that the features refer to: a
  plane or planar face (a sketch's support), an edge, a point, a direction, a
  profile. It has a name and takes a certain kind of geometry.
- **Value**: a number of the set that the user may change while inserting.

## 3. Decisions

1. **A template is data of a part.** "Save as Template" keeps the definition in
   the part (`organisation.templates`); "Save to File" writes an ordinary `.kpart`
   with only what the set needs, the example with the geometry it stands on. It
   opens and is edited like any part and needs no format of its own.
2. **Inputs are found, not declared.** They are the references of the set that
   lead outside it. The user renames them; inputs given one name are one input,
   picked once ("Base face" used by three sketches). There is no switch for
   origin planes: an origin plane stands for itself in every part until another
   is picked.
3. **Inserting is a paste with a table.** Paste maps feature ids. Inserting maps
   whole references: every stored reference equal to an input becomes the
   reference the user picked, in the form that place needs:

   | Stored as | Picked: plane | Picked: planar face | Picked: edge, vertex | Picked: sketch |
   |---|---|---|---|---|
   | sketch support | plane | face | refused: "needs a plane" | refused |
   | general reference | plane | face | edge or vertex | its feature |
   | face name (shell, draft, up to surface) | refused: "needs a face" | face | refused | refused |
   | feature id (profile, object of a pattern) | refused | refused | refused | sketch, or feature of the same kind |

   A box takes only what every place of its input can take, so a wrong pick is
   refused at the click instead of failing after OK.
4. **No link.** What is inserted does not follow the template by itself; the group
   remembers where it came from, and a newer version is taken over when the user
   says so (section 7).
5. **Names only.** A template keeps the names of its inputs. What the inputs are
   is read from the features each time, so an edit of the example cannot leave a
   template that asks for the wrong things.
6. **Orientation.** A sketch on a picked face follows the axes rule it has in
   the example. A positioned sketch asks for its origin and direction like any
   input, so turning and flipping are done in its own dialog afterwards.
7. **Values** are the numbers of the features, all asked for unless the user says
   no; their limits are those the feature itself has. A formula that reads only
   the set is copied; one that reads anything else becomes the value it gives now.

8. **At all points of a sketch.** When the element picked for an input is a point
   of a sketch, the insertion can be repeated with every point of that sketch
   there (`commands/template/points.rs`), the other inputs as picked. It is one
   group and one undo step, and ordinary features again: points drawn later get
   nothing, which the window says. Points beside the picked flat face are named
   before OK, as are the features that fail, each with its point; OK is not
   refused, since a boss beside a face may be meant.

A template saved in one part is offered in every part that is open in the same
program, through a file (`Save to File...`, `From File...`), and from the folder
of own parts (an option).

## 4. Data

    Template { id, name, comment, words, version, mark, features: [feature id],
               inputs: [ { name, element } ],
               values: [ { name, param } ] }

`element` is a `Reference`, `param` a `ParamRef`. Names are unique in a document,
matched without regard to case.

## 5. How it is built

| Step | Where |
|---|---|
| 1. Walk the links of a feature: every place where it names another one | `kangal-model/src/links/` (`places.rs` finds them, `swap.rs` puts other elements there; Replace uses the same two) |
| 2. Data, inputs and values | `kangal-model/src/template/mod.rs` |
| 3. Insertion with the table of section 3 | `kangal-model/src/template/insert.rs` |
| 4. The two dialogs | `kangal-cmd-general/src/commands/template/` |

## 6. Not built

- Families of sizes from design tables ([design-table.md](design-table.md)), and
  another template chosen by itself for a kind of place.
- Taking over in several parts at once: each part is done when it is open.
- The values of a closed block under its own name in formulas (`Block.1\height`);
  they go by the names of the features inside.

## 7. Shelf, newer versions, blocks

- **Shelf.** No index file: the templates of the parts that were open, and of the
  files in the folder of own parts. `template/shelf.rs` finds by words: a whole
  word of the name counts 8, a part of it 4, the search words 3, the comment 1,
  and every word typed must be found. The pictures are drawn from the example
  while the window is open, so none is kept in a file.
- **Mark.** SHA-256 of the features in order, the inputs and the values, with the
  places of the features in place of their ids and the inputs in place of what
  they stand on (`template/mark.rs`). Name, comment, search words and picture are
  not in it. The version is counted up at a saving with another mark; an example
  changed since counts as one version more.
- **Origin.** The group of an insertion keeps, for each place, the template's id,
  version and mark, what was picked, the numbers its values drive and every
  feature as it was inserted. From this `Standing` is read: up to date, newer
  (perhaps in usual values only), differs, not at hand. Ungroup forgets it, and
  templates inserted before there were origins have none.
- **Taking over** (`template/renew.rs`). The new version is made beside the old
  one on a copy; features are matched by the longest common row and keep their
  ids. For each number, with B as inserted, M here and N new: N = B gives M; M = B
  or M = N gives N; else it is asked and M stays without an answer. The values of
  the template always stay M. Settings that are no numbers are one question for a
  feature. A feature deleted here stays deleted; one the template dropped goes
  unless something outside reads it. Each place is done by itself.
- **Block.** `Group.closed` shows one row; its window has only the values and
  inputs. A failure inside is told at the row. Nothing is hidden in the file.

## 8. Tests

`crates/kangal-commands/tests/general/session_template_tests.rs`: a boss made again
on another face with another size, a pick that does not fit, inputs of one name
picked once, one boss at six points in one step, a template through a file and from the folder of own parts.
`crates/kangal-commands/tests/general/session_template_shelf_tests.rs`: marks, search,
taking over, blocks. `crates/kangal-model/src/template_tests.rs`.
