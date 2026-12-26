# Models of verification and export

What FerusCAD writes into a folder has to belong to what it verified, also when two programs run at once, one of them is
killed, or the disk is full. These are models of those steps in TLA+. [WarpSpec](https://github.com/elliottslaughter/warpspec)
0.4.0 looks at every order in which they can happen, within small bounds.

**A model is not the code.** Everything below that says "proven" is proven about a model. What connects it to the code are
real runs, which are evidence and no proof. Nothing here is needed to build, test or use FerusCAD.

| Model | Question | Production code |
|---|---|---|
| [save](save/Save.tla) | How files get into a folder, or none of them | `print/save.rs`: `save`, `Lock`, `Plan`, `Record` |
| [folder](folder/Folder.tla) | Whether a folder belongs to the design, its report and its order of parts | `verify.rs`, `export.rs`, `plates/order.rs` |
| [order](order/Order.tla) | How `part-order.json` goes in and out so that it knows every part beside it | `Plan::move_all`, its way back and the mark in `Record`; `Order` |
| [there](there/There.tla) | Which files of a folder are of this design, which are old or gone, which a person changed, and when nobody can tell | `Design::files_in`, `print/listed.rs` |
| [look](look/Look.tla) | What `files_in` says while an export writes | the shared lock of `Reading::of` |
| [budget](budget/Budget.tla) | What becomes of work on several threads when a limit is reached | kernel `budget.rs`, `threads.rs` |
| [replace](replace/Replace.tla) | `fmt` of one model file by several programs | `file::replace` of the command |

## Proven, within the bounds

A file named `holds_…` has the bounds, and WarpSpec has looked at every state in them. "Runs" are exports, and each may be
killed after any step.

| Claim | Property | Bounds, distinct states and depth |
|---|---|---|
| No file ever has the contents of another path | `RightFile` | save, 4 runs of up to 3 files, any kills, and work of a person between them: 179,111, depth 112 |
| An export that says "done" has written all of its files | `SaysDone` | the same |
| One that is refused, or says that no file changed, changed none, in exports without pictures | `SaysRefused`, `SaysUnchanged` | the same, and 3 runs with up to 2 steps that the disk refuses: 75,504, depth 90 |
| An error names exactly the files that are not as the export found them, also those that only its first try changed, and says that no file was changed only when that is so | `SaysFirstTry`, `SaysMixed` | the same 3 runs, and those with a picture below, including `fresh` failing twice |
| When one stays new, the order of parts stays new with it. An export anew that was cut off leaves its mark | `GuardStays`, `CutIsMarked` | the same, and in a folder that is laid out anew: 84,189, depth 90 |
| After a kill at any step the next export works, and takes no file of its own for foreign | `Knows`, `Clears`, `LastWorks` | the same |
| Work that a person saves between two exports is never written over | `KeepsWork` | save, 3 runs with 2 refusals: 244,281, depth 90 |
| A picture that cannot be written or removed, or that a person changed, stays out alone and stays known in the list, and the claims above hold for the other files | the same, and `KeepsWork` | save with a picture, 3 runs of 3 files, 2 steps that the disk refuses: 126,324, depth 119. With work of a person: 433,371, depth 119. With an uninterrupted `fresh` at the end: 139,912, depth 119 |
| Every export ends, and the last one ends well, if the system gives each program its turn | `AllEnd`, `LastEndsWell` | save: 75,504, depth 90. With a picture: 126,324, depth 119 |
| Only the design that was verified last goes into a folder, and never one that changed since | `OnlyVerified` | folder, 6 designs, 4 lists of exceptions, any number of changes and exports: 6,214,489, depth 43 |
| An export that is done leaves one design in all of its files | `DoneIsWhole` | the same |
| The report has every answer that does not hold on the layout beside it, and an exception covers only its own answer | `ReportFits`, `OnlyExcepted` | the same |
| An exception whose name no answer has is refused, unless somebody asked for those that are there only | `NamedIsKnown` | the same, with strict exceptions: 3,318,175, depth 43 |
| A folder is told as stale exactly when it is, also after a kill, unless nobody can tell, which is said | `SameIsSame`, `StaleIsStale` | the same |
| The place of a part never becomes that of another, until somebody lays the folder out anew | `PlaceStays`, `KnowsParts` | the same |
| After a kill the same export is not refused for the order of its parts | `AgainWorks` | the same |
| No project file has a part at a place that `part-order.json` does not know, unless the folder has the mark, and then only another export anew is taken | `KnownOrMarked`, `NoSwap` | order, any number of exports of 4 designs, up to 3 failures in each: 2,646, depth 19 |
| Files are called those of this design only when all of them are as its export writes them, and when they are, no other answer comes but that nobody can tell | `FreshIsFresh`, `CannotTellIsSaid`, `FreshIsTold` | there, 4 exports of 3 designs, 2 changes by a person, 2 failures: 987,996, depth 30 |
| Exactly the files that a person changed are called changed, and no export replaces them. Old and missing ones are called stale | `ChangedIsByHand`, `ChangedIsKept`, `StaleIsNotByHand` | the same. Where the hidden list can get lost, only the row above and `ChangedIsKept`: 1,133,614, depth 30 |
| A look at a folder says what was so at some moment of it | `SameWasSo`, `StaleWasSo` | look, 3 exports: 253, depth 17 |
| Work in a budget says "ok" only when each piece was done in full, also when the work hides a refusal, and when one solid is too large for a run and for the one around it | `OkIsWhole`, `OkIsSmall` | budget, 3 runs, one of them inside another, 5 pieces, 2 threads and all limits: 159,592,328, depth 68. 3 threads and one limit at a time: up to 38,424,745, depth 68 |
| A run tells only a limit of its own or of the run around it, also when both callers are threads of one pool | `TellsOwn`, `RightBudget` | the same; in one pool: 3,154,693, depth 60 |
| No run gives an answer while a piece of it still works, and each run ends if its threads get their turn | `NobodyLeft`, `AllEnd` | the same; the end with 4 pieces: 801,700, depth 50 |
| A model file is whole at every moment, and `fmt` leaves nothing behind unless it is killed, also when the disk refuses a step | `Whole`, `Clean` | replace, 3 programs, 2 saves of a person: 92,152, depth 18 |

More runs, files or parts could still show something that needs all of them at once. For the steps of saving, three files
are the least that show a failed way back, and three runs the least with a kill of a repair. A fourth of either only
repeats those steps, but that is a reason and no proof.

It is not enough that `part-order.json` goes in first. `order/fault_…` shows what each other rule is for:

- What a failed export moved has to go back with the last file first (`fault_first_alone_…`)
- When a file cannot be put back, the order has to stay new as well. Otherwise the next export can put another part in that
  place, without any kill (`fault_goes_on_swap`)
- An export anew needs the mark, since no order of the moves helps it (`limit_no_mark_swap`)

## Real, and repaired

These models and their ties know of no open bug. Earlier versions had nine, which they found and which are now repaired. Each is a mistake here
now that has to be found, or an ordinary test: a part in the place of another after a kill (`folder/fault_order_last`), a
folder of two designs that counted as up to date (`folder/fault_digest_alone`), files that stayed new and were not named
(`models faults`), a folder that stayed locked after its export (`crates/feruscad/tests/starting.rs`), a run that got the limit of
another caller (`budget/fault_in_pool`), a second export of an unchanged design that wrote another report (`models faults`), an export
with pictures that failed twice and named only what its second try changed (`save/fault_forgets_first_try`), a solid too large for
two budgets of which only the inner one heard (`budget/fault_only_inner_hears`), and an export anew with pictures that failed twice
and named a newly created then removed picture as changed (`save/fault_anew_picture`).

## Known limits

They are in the models as `limit_….cfg`, and no fault of the steps:

- Work that a person saves in the moments while an export or `fmt` already replaces that file is lost
- A disk that knows no locks, such as some network drives, lets two exports write at once. Then a folder can end with
  files of both
- After an export that was killed, the folder can remember a part that no file has yet. A design with another part in that place
  is refused, and so is every design after an export anew that was killed. `export_anew`, or `--anew` of the command, gets out of
  both. The tests do that after a kill between any two files
- "Stale, and nothing changed by hand" does not promise that the next export goes through. A file of the design that the report
  does not name can still be changed by hand, and then the export is refused (`there/limit_replaced`)
- An export that lays a folder out anew keeps a file that a person changed, and the numbers of the parts in it no longer fit
- In a copy of a folder without its hidden list, a changed report that still can be read counts as the one of the export
- A look at a folder on a disk without locks can call it good although it never was as a whole
- The report names no picture, so nobody is told that one is of an earlier design after a kill between the report and the pictures

## Not proven

- That the code has the steps of the models. See below for what connects them
- Power cuts. Nothing here is written through to the disk before the next step, so after one the order of the steps
  may be another. The models are about programs that end while the system goes on
- Folders inside each other, links in the folder, what earlier versions left behind, and a disk that fails without saying so
- Repacking with saved slicer settings. The export steps model preserving the existing part order and regenerating the export
- The checks themselves, the bytes of the files, that the digest covers every input of the files, and what a slicer
  makes of them. `Crowded` in `folder` assumes that an answer about the layout can fail; no real design in the tests does that
- The two halves of a question to a budget are steps of their own, but memory that several threads see is taken as one
  order. The scheduler of `rayon` is any thread taking any piece
- Work that a caller moves to threads of its own has no budget there. The checks of the files are such work: a limit is asked for before and
  after them, and does not end them
- The `save` model tracks `named` as one set of changed paths without separating written from removed; `print/tests/steps.rs` checks both clauses separately on real errors

## What connects them to the code

| Tie | Covers | Does not cover |
|---|---|---|
| `models logs` runs tests that write down each step of the real code, on the usual disk and in memory, and WarpSpec finds the same steps in the model | save: a kill before every step, one and two refusals of the disk, a second export at each step, work of a person, folders laid out anew. folder: a kill between any two moves, all pairs of designs, exceptions, and what `files_in` says after each. there: exports, a kill after any move of one over another, files that a person changes or removes, a lost list, and which files `files_in` calls stale or changed. budget: real threads that share pieces | a layout that is refused; exceptions that count only where they are there; `order`, `look` and `replace` by themselves |
| `models faults` puts 32 mistakes into a copy of the real code, and each has to be found where it is | that these comparisons can fail | |
| Ordinary tests compare the steps with [save/steps.txt](save/steps.txt) and [folder/files.txt](folder/files.txt), so a change of the code that the models do not follow fails without any tool | the order of the steps and files | the budget, whose steps have no list; `models faults` stops when their place in the code is gone |
| Real programs are killed while they export (`crates/feruscad/tests/dying.rs`) and lay out a model (`crates/cli/tests/at_once.rs`) | the locks and files of the system itself | which step a kill hits is left to chance |

The steps of `order` are those of `save` for three files, whose comparison has the same order, way back and mark. In `folder` a
killed export writes the files of one that ended, on a disk that is gone after some moves. The pictures are real,
but each is drawn once for a design and layout and then used again. In `there` the disk refuses
nothing, since `save` has that. A file of that model stands for all real files that change with it: `plates` for the plates, the
assembly, `design.3mf`, the lists of parts and the unchanged `lid` STL files; `stl` for both STL files of `base`; and `extra` for both
STL files of `spare`. When a person changes one of them, only that one counts. The lists of steps are of the version beside this file.

Against an earlier version in another language, whose model was the start of this one, the steps of saving differ so: a link
in the way is refused instead of followed; the list of files is written in the staging folder and moved, instead of beside
the files; a new copy can be there half under its own name, since only the staging folder has it; the order of parts goes in first and out last; and what cannot be put back is named in full.

## Running them

```sh
cd rust/proofs/models
cargo run -- check                  # every configuration, about 5 minutes
cargo run -- logs                   # real steps beside the models, about 5 minutes
cargo run -- faults                 # mistakes in a copy of the code, about 20 minutes
cargo run -- check --only save      # only names with this word
```

It needs `warpspec` 0.4.0 in the path. WarpSpec takes a graphics card when it finds one, so every check runs with
`--cpu --threads 2 --auto-ram 2G`; `--jobs 4` runs four at once. `conform` never takes one and has no such options.

The beginning of a name says what has to come out: `holds_` a proof within the bounds, `fault_` a mistake in the model that
has to be found, `found_` a counterexample in the code as it is, `limit_` a known limit, and `reach_` a situation that has to be possible, so
that nothing holds only because it never happens. For all but the first, the last word of the file is the property that has to break.
`conform_` is for the steps of real runs.
