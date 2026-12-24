# Proofs

**Not proven here:** anything about `f64` and its rounding, the Blood compiler, that the formulas in Lean are those of the code, and
everything else that is not in the [table](#what-is-proven). [More on that](#what-is-not-proven).

This folder proves a few things that BloodCAD relies on, over exact numbers, and ties each proof to the real code. A tie is a test in Blood
that runs the real functions on examples that Lean worked out, and on random numbers. All of it is optional: no build, no `ready` and no
check of `tests/` uses it.

`faults` puts mistakes into a copy of the code, and shows that the ties find each of them.

## The command

It needs Blood 0.0.19, for `lean` also [elan](https://github.com/leanprover/elan), which gets Lean 4.37.1, and for `tla` also WarpSpec 0.4.0.
Mathlib is not needed. From the folder of BloodCAD:

```sh
. scripts/env.sh
cd proofs/run
blood run proofs.main --dev            # all parts
blood run proofs.main --dev -- ties    # one part
```

| Part | What it does |
| --- | --- |
| `lean` | Checks the proofs, prints what they rest on, and compares the examples with those in `examples/` |
| `ties` | Runs the real code on the examples and on random numbers |
| `faults [WORD]` | Puts 17 faults into a copy of the code, one after the other. A tie has to find each one. `WORD` picks those with it in their name |
| `tla` | Tries every order of the steps in which exports write files |
| `open` | Runs the tests of faults that were found here and are still in the code |

The ties run on a copy in `build/proofs/room`, where they can call private functions. Nothing in the other folders changes.

The proofs contain no `sorry`. They rest only on `propext`, `Classical.choice` and `Quot.sound`, which belong to Lean, and `lean` fails when
there is another one.

## What is proven

"Any numbers" are those of a commutative ring, such as the integers, fractions or reals. "Ordered numbers" are those of an ordered field,
such as fractions or reals. `EPS` is 2⁻⁵², the gap between 1 and the next `f64`.

| | Statement | Over | Tie, and how far `f64` may be off |
| --- | --- | --- | --- |
| 1 | A turn followed by the turn back changes nothing. A turn keeps all lengths and angles, and never mirrors | Any numbers with cos² + sin² = 1 and an axis of length 1 | `Affine.turn` and `then`: 64 `EPS` × (1 + size) |
| 2 | A mirror done twice changes nothing. It keeps all lengths and angles, and turns every triangle around | Any numbers and an axis of length 1 | `Affine.mirror` and `mirrors`: the same, and 64 `EPS` for the determinant |
| 3 | A map multiplies the volume by its determinant, and `then` multiplies the determinants. A solid that was not inside out never becomes it, as corners are swapped just when `mirrors` says so | Any numbers, the last part ordered ones | `Solid.moved` and `mirrored_onto`: 16 `EPS` × triangles × 300³ |
| 4 | A closed mesh stays closed when `mirrored_onto` swaps the corners and renames the pairs | Whole numbers | The same pairs, exactly |
| 5 | The volume of a closed mesh does not depend on the point it is measured from. `check` measures the same number in another way | Any numbers in which 2x = 0 only for x = 0 | `volume_inside` from two points, and the volume of `check` |
| 6 | In each of the 256 kinds of voxel cells the surface closes into loops, each side of a triangle has its partner in the cell or lies on a face, and the sides on a face have their partners in the next cell | All cases, by calculation in the kernel of Lean | `cell_loops` and `cell_patterns` for all 256, exactly |
| 7 | The strain, both forces, the swing and the curve of a snap arm are those of a beam that is held at one end. A finger anywhere on the tab never strains the arm more than `Joint.strain` says. In the types, N, mm and MPa cannot be mixed up | Ordered numbers | `snap_latch`, `snap_fit`, `SnapBend.at`: 64 `EPS`, and a bent beam added up in 20,000 steps: 10⁻⁶ |

## What is not proven

- Nothing about rounding or the compiler. The limits in the table are what the ties allow, not proven bounds
- That the formulas in Lean are those of the code. Only the examples and the random numbers say so
- 6 is about one cell and about two neighbors. That the cells of a whole grid give one closed surface follows from it, but that step is
  written here and not checked by Lean
- 7 is about a slender straight beam that bends little. Real plastic, layers, a thick or short arm, and the round root are something else
- Stress and allowed stress as ranges, and the four answers (holds, fails, not clear, not supported): this code is not here yet

## How files are written

`tla/Save.tla` has the steps of `print.save`, with two exports into one folder that may be stopped after any step. The names of the settings
begin with what WarpSpec has to find:

| Settings | What they say |
| --- | --- |
| `holds_alone` | One export after the other, each stopped anywhere: no file has the content of another one, and the work of a person stays. All files are of one export, unless one was stopped: then new and old ones may stand side by side until the next export |
| `holds_repaired` | The same with the two repairs below, and the next export always works |
| `fault_*` | Faults put into the model, which have to be found: the list of files written too late, and no question whose a file is |
| `open_*` | What the code of now can do wrong, see below |
| `limit_edit` | Work that a person saves over a file while an export writes can be lost. A repair can only make that time shorter |

The model has two files, which every export writes anew. It leaves out a power cut, after which a disk may have lost writes that the program
had already made, and files that are new, stay as they are, or are taken away because the model has them no longer.

Two ties stop the real `save` before each of its steps, on a disk in memory, and the next export has to repair everything. One of them has
such new, unchanged and old files, and takes the old ones away as `export` of a program does.

## Faults that are still there

`open` runs a test for each of them, which fails until the code is right. Then it says `GONE`, and the test belongs with those of the package.

**A long tab of a latch can hit something that `Joint.check` does not see.** The check moves the arm as if it was pushed at the nose. A person
pulls at the end of the tab, which then goes out farther. With an arm of 26 mm and a tab of 30 mm the check moves the end of the tab by
3.25 mm, but it goes out by 3.97 mm. A block 3.57 mm away stops it before the lid is free, and the check passes. A short arm
does it with the usual tab of 8 mm too: with an arm of 10 mm the front edge of the tab goes out by about 3.6 mm until the lid is free, and a
block 3.4 mm away passes the check. With an arm of 26 mm and the usual tab, the check goes far enough. The field `swing` has the right
number, so leave at least that much room in front of a tab.

**Two exports into one folder at the same time can spoil each other.** Both use `.print-staging`, where a file has only a number for its name.

- `base.stl` can get the content of `lid.stl`, if the two exports list their files in another order
- An export can end with 0 and say that it wrote its files while some or all of them are of the other one, even of another design
- The next export can be refused, since it takes a file of the other one for somebody's work

`ready` lets no second `ready` of the same design in, so this can only happen when you call `export` of a program yourself. The two also have to
write at the same moment, which takes milliseconds: 9 pairs of real exports started within 30 ms of each other did no harm.

**An export that is stopped while it clears its copies can stop the next one.** The mark of the staging folder may go first, and does on XFS. The
next export then says that something else made `.print-staging`. Remove that folder by hand.

The repairs that the model shows to be enough: a lock on the folder from before the list is read until the copies are gone, and a mark that
is removed last.
