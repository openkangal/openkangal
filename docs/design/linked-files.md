# Files a document follows

A document can follow files: a design table its CSV file, a table of a drawing
its CSV file, a curve its file of points; a product, a drawing and an analysis
point to other documents. The document always holds what it shows: values, rows
and points are stored in it, and the file only says whether there are newer
ones.

## One rule

A document of somebody else names files of their choice. Opening a place in a
network sends the name of the user to the computer named there, and can make
the window wait; and a letter such as `Z:` can stand for a network too. So no
file is read because a document was opened, shown, or came back to the front:
the first time it is read is when the user asks for it. That holds for the
window and for the server that programs and scripts talk to.

What the user has once chosen in a dialog or asked for is followed: on this
computer it is looked at again when they return to the window, so that a change
made in another program is told. A place in a network (`\\server\folder`,
`//server/folder`) is read only when asked, each time.

| Link | Read by itself | Read when asked | Asking |
|---|---|---|---|
| Design table | on return to the window, a file on this computer that was chosen or asked for in this session | every file | Update, or *Synchronize from file* in the dialog |
| Table of a drawing | the same | the same | Update |
| Curve from a table | the same | the same | Update |
| Documents of a product, drawing or analysis | next to the document and on this computer; on the server the document itself was opened from | another server | Update, *Find* in Desk or Send To |

While a file waits, the document shows the values it keeps and says once that
the file was not read; Update stays available. What Update reads is taken over
at once by curves and by tables of drawings. A design table says that its file
has changed, and *Synchronize from file* takes it: it can change the whole part.

The documents of a product, a drawing or an analysis are what it is made of:
without them it cannot be shown, so those on this computer are looked for when
it is opened. For them, and on return to the window, a network drive with a
letter (`Z:\`), which the user connected, counts as a place on this computer.
So does everything on a system whose paths do not name
a computer, except that a path that begins with two slashes waits.

## Asked by an agent or a macro

An agent in the window of a person has files of its own (`--root`); the window reaches every file of the
person. So what an agent asks for is read by its own storage alone. A file that one does not reach is
refused and the agent is told; it is not left to the window, neither at once nor when the person comes back to
it (`KnowledgeState::agents_files`). When the person presses Update, or chooses the file, it is theirs. A macro of
somebody else that runs Update reads no place in a network.

## Not links

- Pictures, meshes, imported solids and tables of an analysis are stored in the
  document when they are read; no path is looked at again.
- The results file of an analysis and the shapes kept beside a part are looked
  for beside the document only.
- Libraries of materials, the folder of own parts and the vault are places the
  user set on this computer, not the document.

## In the code

`kangal-core/src/linked_files.rs` holds the rule. The front end (the window and
the server for other programs) asks `Session::linked_files_to_read` and answers
with `Session::linked_file`, or `Session::linked_file_refused`; it reads no other file for a document. A new kind
of link is added to those two functions. `workspace_elsewhere.rs` applies the
rule to documents.
