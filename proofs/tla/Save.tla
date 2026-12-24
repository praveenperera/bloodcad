-------------------------------- MODULE Save --------------------------------
(***************************************************************************)
(* `save_all` in print/save.blood: exports write the files of a model into *)
(* two folders, one for each variant. Each may be stopped between any two  *)
(* steps, as by kill -9, and a person may put work of their own over a     *)
(* file. Every folder has two files.                                       *)
(*                                                                         *)
(* In .print-staging a new file has a number for its name, its place in    *)
(* the list of the run, and the copy of the old one has the same number.   *)
(* Two exports may have a path at other places, since one of them has an   *)
(* option or a part more, and may name the folders in another order.       *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS
    Runs,           \* the exports, r1 and others
    SameOrder,      \* whether all exports list the folders and the paths in the same order
    DiskLocks,      \* whether the disk knows locks. Where it does not, `save_all` goes on without
    LocksFirst,     \* whether an export locks its folders before it looks at them
    PlansAll,       \* whether an export looks at all folders before it writes into the first one
    MarkWhole,      \* whether the mark is there in one step. A file has another name until it is whole
    MarkLast,       \* whether the mark leaves the staging folder after everything else in it
    RecordFirst,    \* whether the record names the new files before they are moved, as `write_record(folder, plan.during)` does
    ChecksOurs,     \* whether `check_ours` refuses files that `save` did not write
    MayStop,        \* whether exports are stopped
    Edits           \* "never", "between" for a person who works while no export does, or "anytime"

Folders == {"x", "y"}
Paths == {"a", "b"}
Places == 1..2
FolderAt(r, i) == IF (SameOrder \/ r = "r1") = (i = 1) THEN "x" ELSE "y"
PathAt(r, i) == IF (SameOrder \/ r = "r1") = (i = 1) THEN "a" ELSE "b"

(* What a file holds: whose it is, and the path that it was made for *)
None == <<"none", "">>
Mine == <<"mine", "">>
By(r, p) == <<r, p>>
Contents == {None, Mine} \cup {<<r, p>> : r \in Runs \cup {"old"}, p \in Paths}

VARIABLES
    disk,       \* the file at each path of each folder
    list,       \* what .print-files.json counts as written by `save` at each path
    new, kept,  \* the new files in each staging folder, and the copies of the ones they replace
    mark,       \* the mark in each staging folder: "no", "half" while it has another name, or "yes"
    held,       \* the folders that each export has locked
    pc,         \* the next step of each export, or how it ended
    at,         \* the folder of that step, by its place in the list of the export
    place,      \* the file of that step, by its place in the list
    seen,       \* the records as each export read them
    saw,        \* the files as each export saw them when it looked whose they are
    lost        \* whether an export wrote over the work of a person

vars == <<disk, list, new, kept, mark, held, pc, at, place, seen, saw, lost>>
outside == <<disk, list, lost>>
staging == <<new, kept, mark>>
plans == <<seen, saw>>

Ended == {"done", "busy", "refused", "failed", "stopped"}
Steps == {"start", "lock", "read", "look", "clear", "empty", "begin", "stage", "during", "move", "after", "unmark", "discard"} \cup Ended

TypeOK ==
    /\ disk \in [Folders -> [Paths -> Contents]]
    /\ list \in [Folders -> [Paths -> SUBSET Contents]]
    /\ new \in [Folders -> [Places -> Contents]]
    /\ kept \in [Folders -> [Places -> Contents]]
    /\ mark \in [Folders -> {"no", "half", "yes"}]
    /\ held \in [Runs -> SUBSET Folders]
    /\ pc \in [Runs -> Steps]
    /\ at \in [Runs -> Places]
    /\ place \in [Runs -> Places]
    /\ seen \in [Runs -> [Folders -> [Paths -> SUBSET Contents]]]
    /\ saw \in [Runs -> [Folders -> [Paths -> Contents]]]
    /\ lost \in BOOLEAN

Init ==
    (* the folders are empty, or an earlier export ended well *)
    /\ \E first \in {None, By("old", "a")} :
        /\ disk = [f \in Folders |-> [p \in Paths |-> IF first = None THEN None ELSE By("old", p)]]
        /\ list = [f \in Folders |-> [p \in Paths |-> IF first = None THEN {} ELSE {By("old", p)}]]
    /\ new = [f \in Folders |-> [i \in Places |-> None]]
    /\ kept = [f \in Folders |-> [i \in Places |-> None]]
    /\ mark = [f \in Folders |-> "no"]
    /\ held = [r \in Runs |-> {}]
    /\ pc = [r \in Runs |-> "start"]
    /\ at = [r \in Runs |-> 1]
    /\ place = [r \in Runs |-> 1]
    /\ seen = [r \in Runs |-> [f \in Folders |-> [p \in Paths |-> {}]]]
    /\ saw = [r \in Runs |-> [f \in Folders |-> [p \in Paths |-> None]]]
    /\ lost = FALSE

At(r, step) == pc[r] = step
Here(r) == FolderAt(r, at[r])
Idle == \A r \in Runs : pc[r] \in Ended \cup {"start"}

(* The system lets go of a lock when its program ends, also when it is stopped *)
Goes(r, step) == pc' = [pc EXCEPT ![r] = step] /\ held' = IF step \in Ended THEN [held EXCEPT ![r] = {}] ELSE held
(* The same step for the other folder, or another step for the first folder again *)
Twice(r, step, then) ==
    IF at[r] = 1 THEN at' = [at EXCEPT ![r] = 2] /\ Goes(r, step)
    ELSE at' = [at EXCEPT ![r] = 1] /\ Goes(r, then)

IsEmpty(f) == mark[f] # "half" /\ \A i \in Places : new[f][i] = None /\ kept[f][i] = None
(* `check_staging`. A list of files is there when an export got that far once *)
IsOurs(f) == mark[f] = "yes" \/ IsEmpty(f) \/ (mark[f] = "no" /\ \E p \in Paths : list[f][p] # {})

Start(r) ==
    /\ At(r, "start")
    /\ Goes(r, IF LocksFirst THEN "lock" ELSE "read")
    /\ UNCHANGED <<outside, staging, at, place, plans>>

(* `lock_and_save` takes one folder after the other, and gives up when another export has one of them *)
Lock(r) ==
    /\ At(r, "lock")
    /\ IF DiskLocks /\ \E s \in Runs \ {r} : Here(r) \in held[s]
       THEN Goes(r, "busy") /\ UNCHANGED at
       ELSE /\ held' = [held EXCEPT ![r] = @ \cup {Here(r)}]
            /\ at' = [at EXCEPT ![r] = 3 - @]
            /\ pc' = [pc EXCEPT ![r] = IF at[r] = 1 THEN "lock" ELSE IF LocksFirst THEN "read" ELSE "clear"]
    /\ UNCHANGED <<outside, staging, place, plans>>

(* `planned`: `read_record` and `check_staging`, and then `current` and `check_ours` for each file *)
Read(r) ==
    /\ At(r, "read")
    /\ seen' = [seen EXCEPT ![r][Here(r)] = list[Here(r)]]
    /\ Goes(r, IF IsOurs(Here(r)) THEN "look" ELSE "refused")
    /\ UNCHANGED <<outside, staging, at, place, saw>>
Look(r) ==
    /\ At(r, "look")
    /\ LET f == Here(r)
       IN /\ saw' = [saw EXCEPT ![r][f] = disk[f]]
          /\ IF ChecksOurs /\ \E p \in Paths : disk[f][p] # None /\ disk[f][p] \notin seen[r][f][p]
             THEN Goes(r, "refused") /\ UNCHANGED at
             ELSE IF PlansAll THEN Twice(r, "read", IF LocksFirst THEN "clear" ELSE "lock")
             ELSE Goes(r, "clear") /\ UNCHANGED at
    /\ UNCHANGED <<outside, staging, place, seen>>

(* `remove_staging` for what a stopped export left. It removes the files one after the other, and the mark in the order of
   the file system or last *)
Clear(r) ==
    /\ At(r, "clear")
    /\ mark' = [mark EXCEPT ![Here(r)] = IF MarkLast THEN @ ELSE "no"]
    /\ Goes(r, "empty")
    /\ UNCHANGED <<outside, new, kept, at, place, plans>>
Empty(r) ==
    /\ At(r, "empty")
    /\ new' = [new EXCEPT ![Here(r)] = [i \in Places |-> None]]
    /\ kept' = [kept EXCEPT ![Here(r)] = [i \in Places |-> None]]
    /\ mark' = [mark EXCEPT ![Here(r)] = IF MarkWhole THEN "yes" ELSE "half"]
    /\ Goes(r, IF MarkWhole THEN "stage" ELSE "begin")
    /\ UNCHANGED <<outside, at, place, plans>>
Begin(r) ==
    /\ At(r, "begin")
    /\ mark' = [mark EXCEPT ![Here(r)] = "yes"]
    /\ Goes(r, "stage")
    /\ UNCHANGED <<outside, new, kept, at, place, plans>>

(* `stage`, one file after the other, each with a copy of the one that it will replace *)
Stage(r) ==
    /\ At(r, "stage")
    /\ LET f == Here(r)
           i == place[r]
           p == PathAt(r, i)
       IN /\ new' = [new EXCEPT ![f][i] = By(r, p)]
          /\ kept' = [kept EXCEPT ![f][i] = disk[f][p]]
          /\ place' = [place EXCEPT ![r] = 3 - i]
          /\ Goes(r, IF i = 1 THEN "stage" ELSE "during")
    /\ UNCHANGED <<outside, mark, at, plans>>

(* `write_record(folder, plan.during)`: the old and the new version of each file count as written here *)
During(r) ==
    /\ At(r, "during")
    /\ LET f == Here(r)
       IN list' = IF RecordFirst THEN [list EXCEPT ![f] = [p \in Paths |-> {By(r, p), saw[r][f][p]} \ {None}]] ELSE list
    /\ Goes(r, "move")
    /\ UNCHANGED <<disk, lost, staging, at, place, plans>>

(* `replace`. When a new file is not there, `put_back` moves the copies of the old ones back, and the export says that no
   file was changed. A copy that is gone as well leaves the new version, and the export says that *)
Move(r) ==
    /\ At(r, "move")
    /\ LET f == Here(r)
           i == place[r]
           p == PathAt(r, i)
           first == PathAt(r, 1)
       IN IF new[f][i] # None
          THEN /\ disk' = [disk EXCEPT ![f][p] = new[f][i]]
               /\ lost' = (lost \/ disk[f][p] = Mine)
               /\ new' = [new EXCEPT ![f][i] = None]
               /\ place' = [place EXCEPT ![r] = 3 - i]
               /\ Goes(r, IF i = 1 THEN "move" ELSE "after")
               /\ UNCHANGED <<list, kept>>
          ELSE /\ IF i = 2 /\ kept[f][1] = None
                  THEN Goes(r, "stopped") /\ UNCHANGED <<disk, list, kept>>
                  ELSE /\ disk' = IF i = 2 THEN [disk EXCEPT ![f][first] = kept[f][1]] ELSE disk
                       /\ kept' = IF i = 2 THEN [kept EXCEPT ![f][1] = None] ELSE kept
                       /\ list' = [list EXCEPT ![f] = seen[r][f]]
                       /\ Goes(r, "failed")
               /\ UNCHANGED <<new, place, lost>>
    /\ UNCHANGED <<mark, at, plans>>

(* `write_record(folder, plan.after)`, and then `discard` in the same two steps as before *)
After(r) ==
    /\ At(r, "after")
    /\ list' = [list EXCEPT ![Here(r)] = [p \in Paths |-> {By(r, p)}]]
    /\ Goes(r, "unmark")
    /\ UNCHANGED <<disk, lost, staging, at, place, plans>>
Unmark(r) ==
    /\ At(r, "unmark")
    /\ mark' = [mark EXCEPT ![Here(r)] = IF MarkLast THEN @ ELSE "no"]
    /\ Goes(r, "discard")
    /\ UNCHANGED <<outside, new, kept, at, place, plans>>
Discard(r) ==
    /\ At(r, "discard")
    /\ new' = [new EXCEPT ![Here(r)] = [i \in Places |-> None]]
    /\ kept' = [kept EXCEPT ![Here(r)] = [i \in Places |-> None]]
    /\ mark' = [mark EXCEPT ![Here(r)] = "no"]
    /\ Twice(r, IF PlansAll THEN "clear" ELSE "read", "done")
    /\ UNCHANGED <<outside, place, plans>>

Stop(r) ==
    /\ MayStop
    /\ pc[r] \notin Ended \cup {"start"}
    /\ Goes(r, "stopped")
    /\ UNCHANGED <<outside, staging, at, place, plans>>

(* a slicer saves the project of a person over a file *)
Edit(f, p) ==
    /\ Edits = "anytime" \/ (Edits = "between" /\ Idle)
    /\ \A g \in Folders, q \in Paths : disk[g][q] # Mine
    /\ disk[f][p] # None
    /\ disk' = [disk EXCEPT ![f][p] = Mine]
    /\ UNCHANGED <<list, lost, staging, held, pc, at, place, plans>>

Next ==
    \/ \E r \in Runs :
        \/ Start(r) \/ Lock(r) \/ Read(r) \/ Look(r) \/ Clear(r) \/ Empty(r) \/ Begin(r) \/ Stage(r)
        \/ During(r) \/ Move(r) \/ After(r) \/ Unmark(r) \/ Discard(r) \/ Stop(r)
    \/ \E f \in Folders, p \in Paths : Edit(f, p)
    \/ (\A r \in Runs : pc[r] \in Ended) /\ UNCHANGED vars

-----------------------------------------------------------------------------
(* A file never holds what was made for another path: under the name of the base is never the lid *)
RightFile == \A f \in Folders, p \in Paths : disk[f][p] \in {None, Mine} \/ disk[f][p][2] = p

(* An export that is about to say that it wrote its files has written all of them *)
SaysTrue == \A r \in Runs : At(r, "discard") /\ at[r] = 2 => \A f \in Folders, p \in Paths : disk[f][p] \in {By(r, p), Mine}

(* An export that is refused, in whichever folder, has replaced nothing *)
AllOrNone == \A r \in Runs : pc[r] \in {"busy", "refused"} => \A f \in Folders, p \in Paths : disk[f][p][1] # r

(* The next export takes no file of `save` for the work of a person *)
Knows == Idle => \A f \in Folders, p \in Paths : disk[f][p] \in {None, Mine} \/ disk[f][p] \in list[f][p]

(* The next export takes no staging folder of `save` for one that something else made *)
Clears == Idle => \A f \in Folders : IsOurs(f)

(* No export writes over the work of a person *)
KeepsWork == ~lost
=============================================================================
