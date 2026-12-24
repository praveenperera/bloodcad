# Models of verification and export

What BloodCAD writes into a folder has to belong to what it verified, also when two programs run at once, one of them is
killed, or the disk is full. These are models of those steps in TLA+. [WarpSpec](https://github.com/elliottslaughter/warpspec)
0.4.0 looks at every order in which they can happen, within small bounds.

**A model is not the code.** Everything below that says "proven" is proven about a model. What connects it to the code are
real runs, which are evidence and no proof. Nothing here is needed to build, test or use BloodCAD.

| Model | Question | Production code |
|---|---|---|
| [save](save/Save.tla) | How files get into a folder, or none of them | `print/save.rs`: `save`, `Lock`, `Plan`, `Record` |
| [folder](folder/Folder.tla) | Whether a folder belongs to the design, its report and its order of parts | `verify.rs`, `export.rs`, `plates/order.rs`, `FilesThere::look` of the command |
| [budget](budget/Budget.tla) | What becomes of work on several threads when a limit is reached | kernel `budget.rs`, `threads.rs` |
| [order](order/Order.tla) | How `part-order.json` goes in and out so that it knows every part beside it | `Plan::move_all` and its way back, `Order`; the repair on its way |
| [there](there/There.tla) | Which files of a folder are of this design, which are old or gone, which a person changed, and when nobody can tell | `Design::files_in`, on its way |
| [look](look/Look.tla) | What a `check` says while an export writes | `FilesThere::look`; `files_in` with its shared lock, which is on its way |
| [replace](replace/Replace.tla) | `fmt` of one model file by several programs | `file::replace` of the command |

## Proven, within the bounds

A file named `holds_…` has the bounds, and WarpSpec has looked at every state in them. "Runs" are exports.

| Claim | Property | Bounds, distinct states and depth |
|---|---|---|
| No file ever has the contents of another path | `RightFile` | 3 runs of 2 or 3 files, killed after any step: 220,956, depth 112. Two folders and 2 runs: 1,069,094, depth 155 |
| An export that says "done" has written all of its files | `SaysDone` | the same |
| One that is refused, or says that no file changed, changed none | `SaysRefused`, `SaysUnchanged` | the same, and up to 2 steps that the disk refuses: 64,367, depth 79 |
| After a kill at any step the next export works, and takes no file of its own for foreign | `Knows`, `Clears`, `LastWorks` | the same |
| Work that a person saves between two exports is never written over | `KeepsWork` | up to 2 failures: 111,188, depth 87 |
| Every export ends, and the last one ends well, if the system gives each program its turn | `AllEnd`, `LastEndsWell` | 103,821, depth 90 |
| Only the design that was verified last goes into a folder, and never one that changed since | `OnlyVerified` | 6 designs, 4 lists of exceptions, any number of changes: 33,704,138, depth 56 |
| An export that is done leaves one design in all of its files | `DoneIsWhole` | the same |
| The report has every answer that does not hold on the layout beside it, and an exception covers only its own answer | `ReportFits`, `OnlyExcepted` | the same |
| After a kill the same export is not refused for the order of its parts | `AgainWorks` | the same |
| A folder without a kill in its past is told as stale exactly when it is, and keeps the places of its parts | `SameIsSame`, `StaleIsStale`, `PlaceStays` | without kills: 11,569, depth 22 |
| Work in a budget says "ok" only when each piece was done in full, also when the work hides a refusal | `OkIsWhole`, `OkIsSmall` | 3 runs, one of them inside another, 5 pieces, 2 threads and all limits: 121,604,120, depth 69. 3 threads and one limit at a time: up to 28,645,629, depth 68 |
| A run tells only a limit of its own or of the run around it | `TellsOwn`, `RightBudget` | the same, for callers outside of the thread pool |
| No run gives an answer while a piece of it still works, and each run ends if its threads get their turn | `NobodyLeft`, `AllEnd` | the same; the end with 4 pieces: 736,940, depth 51 |
| A look that compares every file and keeps exports away says what was so at some moment of it | `SameWasSo`, `StaleWasSo` | 3 exports: 253, depth 17 |
| A model file is whole at every moment, and `fmt` leaves nothing behind unless it is killed | `Whole`, `Clean` | 3 programs, 2 saves of a person: 43,984, depth 18 |

More runs, files or parts could still show something that needs all of them at once. For the steps of saving, three files
are the least that show a failed way back, and three runs the least with a kill of a repair. A fourth of either only
repeats those steps, but that is a reason and no proof.

## Counterexamples that are real

Each comes from a model, `found_….cfg` shows it, and it was seen in the real code. The tests say what should hold and
expect to fail. After a repair they pass, which the tests report, and then the mark `should_panic` goes and the
model follows.

| What happens | Model | Real code |
|---|---|---|
| An export is killed after the project file and before `part-order.json`. A later export puts another part in the place of one that the project file already had, and a slicer would give it the settings of that one | `folder/found_place` | `print/tests/replays.rs` |
| After such a kill, `check` of the design from before calls the folder up to date, though some files are of the other design | `folder/found_same`, `look/found_digest` | `crates/cli/tests/command.rs` |
| A file cannot be moved, and then one of the others cannot be put back. The rest stay new as well, and the error names only the first | `save/found_mixed` | `print/tests/replays.rs` |
| Two callers share a thread pool. One gets the limit of the other, because its run began on a thread that waited | `budget/found_in_pool` | `crates/kernel/src/threads/steps.rs` |
| An export is refused as busy although the one before has ended, when the program starts another program in that moment | not from a model: a test that kills real programs met it | `crates/bloodcad/tests/starting.rs` |

`folder/…_report_last` has the files in the order of a version on its way, whose report comes last and lists all others. The
first two happen there as well.

## Repairs on their way, proven as models

This code is not in this version yet, so nothing connects these models to it.

`folder/holds_kills_order_first`, `folder/holds_kills_files` and `budget/holds_in_pool_aside…` hold as well.

**The order of parts** (`order/holds_marked`, any number of exports of 4 designs, killed after any step, up to 3 steps that the
disk refuses in each: 2,646 states, depth 19). No project file has a part at a place that `part-order.json` does not know,
unless the folder has the mark of an export anew that was cut off, and then only another export anew is taken. It is not enough
that `part-order.json` goes in first:

- What a failed export moved has to go back with the last file first (`fault_first_alone_…`)
- When the way back goes on after a file that cannot be put back, the order has to stay new as well. Otherwise the next export
  can put another part in that place, without any kill (`fault_goes_on_swap`). A way back that stops there needs no such rule
- An export anew needs the mark, since no order of the moves helps it. Without the mark a kill of one lets such a swap in too
  (`limit_no_mark_swap`)

After a kill the order can know a part that no file has yet, and a design with another part in its place is refused.

**What is in a folder** (`there/holds`, 4 exports of 3 designs, 2 changes by a person, 2 steps that the disk refuses: 987,996
states, depth 30; `there/holds_lost_list`, where the hidden list can get lost: 1,133,614, depth 30):

| Claim | Property |
|---|---|
| Files are called those of this design only when all of them are as its export writes them | `FreshIsFresh`, `CannotTellIsSaid` |
| When they are, no other answer comes, but that nobody can tell after an export anew that was cut off. With the list | `FreshIsTold` |
| Exactly the files that a person changed are called changed. With the list | `ChangedIsByHand` |
| Old and missing files are called stale, and changed ones never. With the list | `StaleIsNotByHand` |
| No export replaces a file that is called changed | `ChangedIsKept` |

Where nobody can tell (no report, a broken one, the mark of an export anew) the answer is a refusal of its own. A folder that an export
writes into is refused too, which is in `look`.

## Known limits

They are in the models as `limit_….cfg`, and no fault of the steps:

- Work that a person saves in the moments while an export or `fmt` already replaces that file is lost
- A disk that knows no locks, such as some network drives, lets two exports write at once. Then a folder can end with
  files of both
- "Stale, and nothing changed by hand" does not promise that the next export goes through. A file of the design that the report
  does not name can still be changed by hand, and then the export is refused (`there/limit_replaced`)
- An export that lays a folder out anew keeps a file that a person changed, and the numbers of the parts in it no longer fit
- In a copy of a folder without its hidden list, a changed report that still can be read counts as the one of the export
- A look that compares every file but keeps no export away can call a folder good that never was as a whole

## Not proven

- That the code has the steps of the models. See below for what connects them
- Power cuts. Nothing here is written through to the disk before the next step, so after one the order of the steps
  may be another. The models are about programs that end while the system goes on
- Folders inside each other, links in the folder, what earlier versions left behind, and a disk that fails without saying so
- The checks themselves, the bytes of the files, that the digest covers every input of the files, and what a slicer
  makes of them. `Crowded` in `folder` assumes that an answer about the layout can fail; no real design in the tests does that
- The two halves of a question to a budget are steps of their own, but memory that several threads see is taken as one
  order. The scheduler of `rayon` is any thread taking any piece
- Work that a caller moves to threads of its own has no budget there

## What connects them to the code

| Tie | Covers | Does not cover |
|---|---|---|
| `models logs` runs tests that write down each step of the real code, on the usual disk and in memory, and WarpSpec finds the same steps in the model | save: a kill before every step, one and two refusals of the disk, a second export at each step, work of a person. folder: a kill between any two moves, all pairs of designs, exceptions. budget: real threads that share pieces | a second folder in one export; looks of the command; a layout that is refused; `replace` |
| `models faults` puts 15 mistakes into a copy of the real code, and each has to be found where it is | that these comparisons can fail | |
| Ordinary tests compare the steps with [save/steps.txt](save/steps.txt) and [folder/files.txt](folder/files.txt), so a change of the code that the models do not follow fails without any tool | the order of the steps and files | the budget, whose steps have no list; `models faults` stops when their place in the code is gone |
| Real programs are killed while they export (`crates/bloodcad/tests/dying.rs`) and lay out a model (`crates/cli/tests/at_once.rs`) | the locks and files of the system itself | which step a kill hits is left to chance |

The lists of steps are of the version beside this file. The models of `look` and `replace` have only the tests in the last row and `found_same`.

Against an earlier version in another language, whose model was the start of this one, the steps of saving differ so: a link
in the way is refused instead of followed; the list of files is written in the staging folder and moved, instead of beside
the files; a new copy can be there half under its own name, since only the staging folder has it; and all folders are locked
one after the other before any is read. The order of the other steps is the same.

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
