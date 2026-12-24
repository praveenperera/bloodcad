# A folder of your own

How to get from an empty machine to checked files for OrcaSlicer, in a folder that holds only your designs.
You need Linux x86-64 and a shell.

## Start

Make a folder for your designs, outside of this repository, and start the first one:

```sh
mkdir my-parts
cd my-parts
curl -fsSL https://raw.githubusercontent.com/praveenperera/bloodcad/master/scripts/bloodcad.sh | sh -s -- new bitstand
```

This fetches BloodCAD at a fixed commit, installs the compiler, and writes `bitstand/` with a box with a lid as a first
design, already built and checked. It also builds the programs that check, draw and measure parts, so from then on only your
own design is left to build. All this takes about a minute. If clang or the linker is missing and `sudo` asks for a
password, it stops and names the command that a person has to run once.

From then on the folder has a `bloodcad.sh` of its own. Run it from there:

| Command | What it does |
| --- | --- |
| `./bloodcad.sh new NAME` | Starts another design beside the first. A name is one word of lowercase letters and digits. One that cannot work, such as `match` or `std`, is refused at once |
| `./bloodcad.sh check NAME` | Builds it, checks all parts and prints their sizes. For while you work |
| `./bloodcad.sh test NAME` | Runs its tests |
| `./bloodcad.sh ready NAME` | **Everything before a print**: lint, tests, all checks, also at the ends of the ranges, the files with their pictures, and OrcaSlicer |
| `./bloodcad.sh view`, `./bloodcad.sh measure` | Draws a part, or prints its size and faces |
| `./bloodcad.sh guide WORDS` | Looks something up: a task, a call, an option, or an error message. `./bloodcad.sh guide` alone lists all tasks |
| `./bloodcad.sh blood ...` | The compiler |
| `./bloodcad.sh update` | Moves BloodCAD to its newest commit. Nothing changes until you ask for it |

You need no other command, and never copy or rename a file. All of them load the compiler themselves, pick the build that is
faster for the job, and wait for each other, so two at the same time are fine. Commit everything except what the
`.gitignore` names. `new NAME --skill` also adds a [skill file](../skills/bloodcad/SKILL.md), which tells agents that open
the folder later about these commands.

Blood is a young language, and it is not Rust. [quick.md](quick.md) has what a model needs of it, `./bloodcad.sh blood guide language` and
`./bloodcad.sh blood guide effects` have the rest, and [blood.md](blood.md) has the usual traps.

## The smallest full program

Give every program a design of its own with `new`. In a package, only the `main` named as the entry in
`package.blood` can run a model. A second one fails with a message that does not explain why, such as
`unsupported generics` or `cannot provide layer`.

Replace `bitstand/main.blood` with this:

```blood
namespace bitstand

/// A block with a row of upright holes
@derive(Copy) struct Sizes { bits: u64, bit: f64, space: f64, height: f64, floor: f64 }

impl kit.Model for Sizes {
    fn id() -> str { "bitstand" }
    fn about() -> str { "a stand for drill bits" }

    fn sizes(mut d: kit.Dimensions) -> Sizes {
        Sizes {
            bits: d.count("bits", .{ default: 8, min: 1, max: 12, about: "number of holes" }),
            bit: d.length("bit", .{ default: 6.35, min: 2.0, max: 13.0, about: "across a drill bit" }),
            space: d.length("space", .{ default: 6.0, min: 1.2, max: 20.0, about: "material around each hole" }),
            height: d.length("height", .{ default: 25.0, min: 10.0, max: 100.0, about: "outside" }),
            floor: d.length("floor", .{ default: 2.0, min: 0.8, max: 5.0, about: "material below the holes" }),
        }
    }
}

layer Build: kit.Builder {
    fn build(chosen: kit.Chosen, printer: kit.Printer) -> kit.Design
        fails { kit.Error, cad.ShapeError, cad.DrawingError, cad.FeatureError } {
        let s = chosen.read<Sizes>()?
        // room for the bit to slide, and a little more because holes print too small
        let across = printer.hole(s.bit + 2.0 * printer.gap(.Sliding))
        let pitch = across + s.space
        let (width, depth) = (s.bits.to_f64() * pitch + s.space, across + 2.0 * s.space)
        // sizes that are fine alone can be too much together
        let bed = printer.bed().size()
        if width > bed.x.max(bed.y) { fail kit.bad_combination("bits", "this row is ${std.text.fmt_f64_fixed(width, 0)} mm long, which is more than the bed has") }
        let corner = (depth / 2.0 - 0.1).min(3.0)
        let outline = cad.Loop.rounded_rectangle(width, depth, corner)?
        let body = cad.extrude(cad.Profile.new(outline)?, s.height)?
        for i in 0..s.bits {
            let x = (i.to_f64() + 0.5) * pitch + s.space / 2.0 - width / 2.0
            // sticks out at the top by 1 mm, so that the cut leaves no skin
            let hole = cad.cylinder(across / 2.0, s.height - s.floor + 1.0, .{ at: cad.v3(x, 0.0, s.floor) })?
            body = cad.cut(body, hole)?
        }
        let design = kit.Design.new(printer)
        let _ = design.part("stand", body)?
        design
    }
}

pub fn main() -> u8 needs { std.sys.Env, std.sys.Stdio, std.sys.Fs } fails { std.sys.IoError } {
    provide { std.tasks.PoolTasks, Build } { kit.run<Sizes>(std.os.args())? }
}
```

- `fails` lists every error type a step can return, and listing an unused one is harmless: `cad.DrawingError` is
  for combined drawings, and `cad.FeatureError` is for `drill`, `fillet`, `shell`, `cut_all`, `join_all`, and the rest of
  [features.md](features.md).
- Dimension names can use dashes (such as `"wall-thickness"`), not underscores.
- `about` is what the person reads in the output, so write your own.

Build and check it:

```sh
./bloodcad.sh check bitstand
```

```
printer: no profile, so its bed, fits and allowances are defaults. Nobody has measured them on your printer
bitstand
  part stand: 109.6 x 18.95 x 25 mm, 44767.4 mm3, plate 1, thinnest wall 2 mm at (-48.0819, -2.1154, 1)
  10 checks passed
```

Other sizes need no change to the program: `./bloodcad.sh check bitstand bits=5`. When the numbers are right, make the files:

```sh
./bloodcad.sh ready bitstand
```

```
ok   checks and files
ok   lint
ok   tests
ok   parts
ok   OrcaSlicer
READY: open bitstand/print/bitstand.3mf in OrcaSlicer
```

Give the person `bitstand/print/bitstand.3mf` for OrcaSlicer. Only when `READY` stands at the end did everything pass, and
nothing in `bitstand/print/` changes before that. Above it are the grams, layers and time of each plate, as in
`74.5 g of PLA in 207 layers, 9 h 35 min at made-up slow speeds`. The person's printer is faster, so give them the grams
and say that OrcaSlicer shows the time.

`ready` takes about a minute the first time and less than half of that after a change. On a busy machine it has taken
three, so give it five before treating it as stuck. With other sizes, as in `ready bitstand bits=5`, it is a trial and
writes to `out/bitstand/` instead. For a design that comes in several sizes, `ready bitstand --file bitstand/sizes.json` writes a folder in
`bitstand/print/` for each: [models.md](models.md#variants).

## By hand

What `new` writes is an ordinary Blood workspace, so you can also use the compiler in it, or add packages of your own:

| | |
| --- | --- |
| `bitstand/` | Your design: `main.blood`, `package.blood`, and after `ready` the files in `print/` |
| `bloodcad.pin` | The commit of BloodCAD that your designs are made for. Commit it: a fresh clone of your folder fetches the same one again |
| `bloodcad/` | BloodCAD at that commit. Git ignores it, and `update` refuses to move it over changes of yours |
| `workspace.blood`, `package.lock` | Your designs and the packages of BloodCAD, side by side |
| `out/`, `build/` | Trials and programs. Delete them whenever you like, unless you saved an OrcaSlicer project in `out/` |

If a clone of BloodCAD is on the machine already, a folder beside it can take BloodCAD from there and not from the network. In the new, empty
folder, with the full path of the clone in both places:
`BLOODCAD_URL=/path/to/bloodcad sh /path/to/bloodcad/scripts/bloodcad.sh new bitstand`. Your folder gets a copy of its own at the
commit of the clone, without changes that are not committed there, and nothing in the clone changes. `./bloodcad.sh update` asks GitHub
for the newest commit, unless `BLOODCAD_URL` stands before it as well.

An error in one design stops the builds of all others in the folder, and a package with no source files fails with
`matched no files`. Finish a design, or take it out of `workspace.blood`, before you go on with the next one. After you
delete a design, take its name out of that line too and run `./bloodcad.sh blood pkg lock`.

## Without `kit`

A standalone program can use `cad` alone, as `examples/bracket/` and `examples/label/` do.
Run `check` yourself in that case, since nothing else checks the output. In a clone of this repository, such as the folder
`bloodcad` of your designs:

```sh
cd bloodcad
. scripts/env.sh                # finds the compiler, in this shell only
mkdir -p build
blood build check.main --release -o build/check
blood build bracket.main --dev -o build/bracket
build/bracket                   # writes bracket.stl
build/check bracket.stl         # exit status 1 if the mesh is open or crosses itself
cd ..
./bloodcad.sh view bloodcad/bracket.stl --overhangs -o out/bracket.png
```

OrcaSlicer opens STL files as well.

## A new version of an old part

To see what is different from an STL file that you already have:

```sh
build/check over bloodcad/bracket.stl old-bracket.stl   # add 0.1 for exit status 1 above 0.1 mm
```

It turns and moves the first part until most of the two surfaces coincide, so the files need not share an origin or a way up.
Then it tells how much of them is the same, and the largest distance both ways with its place in the second file. What the new part
has on top shows from first to second, and what it has lost from second to first. Only quarter turns are tried. Without `over`, `check`
moves nothing, and needs the limit.

## Set up

Only for work in a clone of this repository, such as a change to BloodCAD itself, which starts with [design.md](design.md):

```sh
sudo bloodcad/scripts/setup-ubuntu.sh   # compiler, linker and npm, for Ubuntu 24.04 or 26.04
bloodcad/scripts/setup-blood.sh         # Blood 0.0.19
. bloodcad/scripts/env.sh               # puts Blood on the PATH, in this shell only
```

Without `env.sh`, `blood` is not found, so load it again in every new shell.

