# Test any CAD tool on parts for 3D printing

47 parts, from a wall plate to a worm gearbox, that you can give to any CAD tool, or to an agent that uses one.
You hand over a request in plain words and get back STL or 3MF files. The checker measures the files and gives a score.
It does not need BloodCAD, and it does not care how a part was made.

**We wrote this test, and BloodCAD was built against it.** We saw the facts, and we fixed BloodCAD until every part passed.
So our own score says nothing about how good BloodCAD is, and you should not compare it with the score of a tool that sees
the requests for the first time.

## Run it

You need Node.js 24 and this repository. There is nothing to install.

```sh
git clone https://github.com/praveenperera/bloodcad
node bloodcad/verify/ladder/requests.ts my-test    # writes all requests into a new folder
# let your tool make the parts
node bloodcad/verify/ladder/score.ts my-test
```

Each part has a folder in `my-test` with a `request.txt`. Two parts come with another file, which lies beside it. Put the
finished part there too:

| The part has | Put in its folder |
|---|---|
| One piece | One STL or 3MF file with any name, and no other mesh |
| Several pieces | One file per piece with the name from the request, such as `box.stl` and `lid.stl`, or one 3MF file whose objects have these names and that holds nothing else |

Other mesh files in the folder of a part with several pieces are not looked at.

STL files may be binary or text. A 3MF file may use any unit, and its groups and transforms are followed. A 3MF file
that takes objects from a second model inside it, or that has beam lattices or other shapes beyond plain meshes, is refused:
export it as plain meshes.

To look at a single part, run `node bloodcad/verify/ladder/check.ts wall-plate my-test/wall-plate`. It prints every fact with
the wanted and the measured value. The score of all parts takes a few minutes.

## Keep it fair

- Give the tool `request.txt` as it is, and the files that lie beside it. Nothing else
- Keep this repository out of its reach. `docs/ladder.md` and `verify/ladder/` list the facts, and `models/ladder/`
  and `verify/ladder/models/` hold solutions. If an agent can search the web, it can find them too
- Decide before you start how many tries a part gets, and whether the tool sees what the checker said. Trying again
  after each report makes the test much easier
- When you share a score, say which tool, model and version made the parts, what it could see, how many tries it had, and
  the test version that `score.ts` prints. Share the files as well, so that others can check them

## Read the score

```text
wrong      wall-plate           13 of 15 facts
             line: two screw holes near the back
               wanted   ...
               measured ...
score: 31 of 47 parts right, 66.0%. 10 wrong, 1 unreadable, 5 missing
facts: 1204 of 1578 hold, 76.3%. A part with one wrong fact is still a wrong part
test version 0123456789ab
```

These numbers are made up, to show the form.

- **The score is the share of right parts.** A part is right if every fact holds. Parts that are missing, cannot be read, or are
  too broken to measure count against the score like wrong ones
- **The facts only show how far off a tool is.** They are not equally important, and one mistake can break many. If a mesh is
  not closed, none of its facts can be measured, so none hold
- **Scores compare only within one test version.** It changes when a request, a fact or the checker changes
- `--full` checks movements and thin places more densely and takes longer. Say so if you use it
- `--json` prints everything for a program to read. The exit code is 0 if all parts are right, 1 if not, and 2 if there is no score

## What is checked

Each request gives sizes, the place of every piece, what the part has to do and how it prints. The checker measures this on the
mesh: volumes and cuts, holes and walls, the room between pieces, whether a hinge swings or a lid comes off, and whether the part
prints without supports where the request asks for that. Each surface must also be closed, clean, without a
hollow sealed inside, and small enough for a bed of 256 mm.

**Corners that rounding split are joined.** Many programs compute the same corner twice, and the 32-bit numbers in the file
can then differ in their last digit. The checker joins corners within 0.000001 mm plus one step of a 32-bit number, which is
0.000008 mm at 100 mm. It does so only if the surface is open without it, and it prints a note with the number of corners and
the distance. Wider gaps count as open.

## How far to trust it

- Every part has a reference model that is made without BloodCAD, with another kernel or from formulas. It must pass
- Every part also has wrong versions, such as a hole that is missing or a pin that is too thick. Each must fail, by the facts
  that are meant to catch it. `node verify/ladder/test.ts` runs all of this, after `npm --prefix verify ci`
- We tried files from other CAD programs, with right parts and wrong ones. That covered a few simple parts, not all
- The checker sees only the shape. Strength, looks, and how easy the model is to change are not measured
- Whether a part prints is judged by rules, not by printing. Each request states the rules
- The test is small. A difference of one or two parts between two tools says little
- We chose the parts, so they lean toward what we thought of. If a request is unclear, or a right part fails, please open an issue
  with the file

[ladder.md](ladder.md) lists all requests with their facts and says how the checker works.
