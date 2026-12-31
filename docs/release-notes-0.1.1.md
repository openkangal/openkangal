# OpenKangal 0.1.1

The first public version.

**What it is.** OpenKangal is a free, open-source program for designing parts and products and for computing how they behave. You
draw a part, put it together with others, make its drawing, and find out whether it holds, how it shakes, how warm it gets or how a
fluid goes through it. All of it happens in one program and on one model. The program runs on your own computer.

**Who it is for.** For people who design things that are made: engineers, students, workshops, makers with a 3D printer. And for people
who like to automate: scripts and AI agents can use the same commands as you. Started as
`openkangal --mcp`, the program does all of its work without ever opening a window.

## Try these three first

1. **Draw a part.** The guide *Your first part in ten minutes* (`docs/guide/start.md`) leads you from a sketch to a flange with bolt holes.
   Press **F2** over any tool to read what it does, or **Ctrl+K** to search for one.
2. **Ask whether it holds.** Make a new analysis of your part, clamp one face, press on another and compute. The colours show where the
   stress is highest. Then make a wall thicker in the part and compute again.
3. **Let blocks do the work.** On the Artisan canvas you join blocks with wires, and the shape follows every slider. In a design graph
   the same kind of blocks change a thickness, compute the part and go on until a limit is kept.

## What is not ready

- The program is in English only. It is developed and tested on Windows; Linux and macOS are not tested regularly.
- There are packages for Windows and Linux (64 bit) and one for the browser; for macOS there is none yet. The Linux package needs
  Ubuntu 24.04 or a system as new (glibc 2.39). The programs are not
  signed, so Windows warns you before the first start.
- Some shapes are refused, above all difficult fillets, shells and imported free-form solids. The program then says why.
- Many kinds of study are new and have hardly been used on real parts. Do not build on a result alone: compare it with a hand calculation,
  a test, or somebody who knows the field.
- Very large products and parts with many free-form faces can be slow.
- Until version 1.0.0 a new version may not open files of an earlier one, and commands may change; each release says so at the top with
  what to do (keep the old program, or save as STEP first), and from 1.0.0 on your files stay readable.

What goes wrong today, and the way round it, stands in the known faults: https://github.com/openkangal/openkangal/blob/main/docs/KNOWN-FAULTS.md
The changelog lists what the program can do.

## Good to know

- **Newer versions:** the program tells you when there is one. One button fetches it and one more restarts into it. Nothing is
  fetched or changed without your click. If your version cannot do it by itself, the button opens the download page.
- **An account is optional.** The program never needs one; it only shows you the answers to your own reports.
- **A fault?** Choose *Report a Problem* in the Help menu (the ? in the menu bar). You see everything that would be sent before you send it, and
  you can keep the report as a file instead. *Save Bug Report* packs your part and your last steps into one file, for the case that you want
  to pass them on. Please say what you did, what you expected and what happened.
- **Security problems** are reported privately; `SECURITY.md` says how.
- **Licence:** GNU Affero General Public License, version 3 or later. The source is open to read and to change.
