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
| `faults [WORD]` | Puts 21 faults into a copy of the code, one after the other. A tie has to find each one. `WORD` picks those with it in their name |
| `tla` | Tries every order of the steps in which exports write files |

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
| 7 | The strain, both forces, the swing and the curve of a snap arm are those of a beam that is held at one end. A finger anywhere on the tab never strains the arm more than `Joint.strain` says, and moves it nowhere farther than a push at the nose or one at the end of the tab, the two that `Joint.check` tries. In the types, N, mm and MPa cannot be mixed up | Ordered numbers | `snap_latch`, `snap_fit`, `SnapBend.at`: 64 `EPS`, and a bent beam added up in 20,000 steps: 10⁻⁶ |

## What is not proven

- Nothing about rounding or the compiler. The limits in the table are what the ties allow, not proven bounds
- That the formulas in Lean are those of the code. Only the examples and the random numbers say so
- 6 is about one cell and about two neighbors. That the cells of a whole grid give one closed surface follows from it, but that step is
  written here and not checked by Lean
- 7 is about a slender straight beam that bends little. Real plastic, layers, a thick or short arm, and the round root are something else
- Stress and allowed stress as ranges, and the four answers (holds, fails, not clear, not supported): this code is not here yet

## How files are written

`tla/Save.tla` has the steps of `print.save_all`, with three exports into the same two folders, each of which may be killed after any step.
Killed means all at once, as by `kill -9` or when memory runs out. `holds_now` is the code as it is. In every order of the steps:

- No file holds what was made for another one, and an export that ends well has written all of its files
- An export that is refused has replaced nothing in any folder, and none writes over the work of a person
- After a kill, old files may stand beside new ones. The next export is never refused because of it, and makes all of them new

`fault_*` are faults put into the model, which WarpSpec has to find: no lock, a lock that comes after the look at the files, folders that are
looked at one by one, a mark that is there in two steps or is cleared first, a list of files that comes too late, and no question whose a
file is. `limit_edit` is what no order can prevent: work that a person saves over a file while an export writes can be lost.

**What the model leaves out**

- A disk that knows no locks, such as some network drives. There two exports at the same time can still mix their files, as in the two
  faults `fault_no_lock_*`
- A power cut, after which a disk may have lost writes that the program had already made
- Files that are new, stay as they are, or are taken away because the model has them no longer. The ties have those
- A hidden file `..print-files.json.blood-tmp-…` of a few KB, which a kill at the wrong moment leaves in the folder. Nothing removes it, and
  it does no harm

The ties stop the real `save_all` before each of its steps, on a disk in memory that gives a file another name until it is whole, as a real
one does. Once, by hand, a real export on XFS was killed at each system call that has to do with files, and from every folder that this left, the next
export was killed at each of its own. The one after that always worked, in all 10,392 folders that two kills left.

## Faults that were found here

All are repaired, and each has a test in `cad` or `print`.

- `Joint.check` moved the arm of a latch as if it was pushed at its nose. A finger at the end of the tab moves it farther, so a block could
  stop the tab before the lid was free: with a tab of 30 mm, and with the usual 8 mm on an arm of 10 mm
- Two exports into one folder at the same time could give `base.stl` the content of `lid.stl`, and end well with files of the other one
- An export that was killed while it cleared its copies, or while it made the mark of `.print-staging`, stopped every later one
