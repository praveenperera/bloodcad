# Guide for agents

BloodCAD makes parts for a 3D printer. A part is a small program with named sizes. One command builds and checks it, and writes the
files that OrcaSlicer opens.

1. **Read [quick.md](quick.md) as a whole.** It has a complete model, the traps of the language and the calls, which is enough to write most
   parts. Your first model can come right after it.
2. **Look up the rest, instead of reading the other pages.** They hold more than 400 kB, and one can cost more than your whole part. This prints only the answer:

   ```sh
   scripts/guide.sh snap fit                         # a task
   scripts/guide.sh cad.shell most_reach             # calls with their options, or one
   scripts/guide.sh 'FAIL overlap'                   # an error, or a whole message in quotes
   scripts/guide.sh models.md#fits                   # a section that a page or an answer names
   ```

   If your words find nothing, it lists [all tasks](topics.md) without any.
3. **Look up only the two or three calls that the main body needs, then write it** and `check` it. Every answer stays in your context and
   costs again at each later step. For dimensions, tests, pictures, printing and measuring, quick.md is enough for most parts. Look
   those up when something about them fails.
4. **Go on in small steps.** Compare the sizes, the volume and the thinnest wall that `check` prints with numbers that
   you worked out yourself.

## Where to work

- **In a clone of this repository**, the commands of quick.md work as they stand. If `blood` is missing, [set it up](start.md#set-up) first.
- **For designs that you keep**, take a folder of your own. This also installs the compiler:

  ```sh
  mkdir my-parts
  cd my-parts
  curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new bitstand
  ```

  Then `./bloodcad.sh check bitstand` builds and checks, `./bloodcad.sh ready bitstand` does everything before a print and writes
  `bitstand/print/bitstand.3mf`, the file to open. With other sizes, as in `bits=5`, it is `out/bitstand/bitstand.3mf`.
  `./bloodcad.sh guide` is the command from above. [start.md](start.md) has the rest.

## Before you hand it over

- `check --ends` passes, or in your own folder `./bloodcad.sh check bitstand --ends`: every size works at both ends of its range
- Each `WARN` has an answer: another way up, supports, a brim, or a reason why it prints
- You looked at `pictures/overview.png`, and each feature of the request is there, on the right side and open where it should be
- OrcaSlicer sliced the 3MF file. `ready` does that. In a clone it is `blood run orca.main -- check FILE.3mf`, which needs Docker
- The person knows which sizes you chose, which side lies on the bed, and that fits are guesses until
  [their printer is measured](printers.md)

[working.md](working.md) says more about each step, and [limits.md](limits.md) what a printer can do. To change BloodCAD itself, start with
[design.md](design.md).
