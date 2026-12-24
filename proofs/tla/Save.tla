-------------------------------- MODULE Save --------------------------------
(***************************************************************************)
(* `save` in print/save.blood: exports write the files of a model into one *)
(* folder. Each may be stopped between any two steps, as by kill -9, and a *)
(* person may put work of their own over a file.                           *)
(*                                                                         *)
(* In .print-staging a new file has a number for its name, its place in    *)
(* the list of the run, and the copy of the old one has the same number.   *)
(* Two exports may have a path at other places, since one of them has an   *)
(* option or a part more.                                                  *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS
    Runs,           \* the exports, r1 and others
    SamePlaces,     \* whether all exports list the paths in the same order
    Locked,         \* whether an export waits until no other one is at work in the folder
    MarkLast,       \* whether the mark of `save` leaves the staging folder after everything else in it
    RecordFirst,    \* whether the record names the new files before they are moved, as `write_record(folder, during)` does
    ChecksOurs,     \* whether `check_ours` refuses files that `save` did not write
    MayStop,        \* whether exports are stopped
    Edits           \* "never", "between" for a person who works while no export does, or "anytime"

Paths == {"a", "b"}
Places == 1..2
PathAt(r, i) == IF (SamePlaces \/ r = "r1") = (i = 1) THEN "a" ELSE "b"

(* What a file holds: whose it is, and the path that it was made for *)
None == <<"none", "">>
Mine == <<"mine", "">>
Old == [p \in Paths |-> <<"old", p>>]
By(r, p) == <<r, p>>
Contents == {None, Mine} \cup {<<r, p>> : r \in Runs \cup {"old"}, p \in Paths}

VARIABLES
    disk,       \* the file at each path
    list,       \* what .print-files.json counts as written by `save` at each path
    new, kept,  \* the new files in the staging folder, and the copies of the ones they replace
    mark,       \* whether the staging folder has the mark of `save`
    pc,         \* the next step of each export, or how it ended
    place,      \* the next file of each export
    seen,       \* the record as each export read it
    saw,        \* the files as each export saw them when it looked whose they are
    lost        \* whether an export wrote over the work of a person

vars == <<disk, list, new, kept, mark, pc, place, seen, saw, lost>>

Ended == {"done", "refused", "failed", "stopped"}
Steps == {"start", "look", "clear", "empty", "stage", "during", "move", "after", "unmark", "discard"} \cup Ended

TypeOK ==
    /\ disk \in [Paths -> Contents]
    /\ list \in [Paths -> SUBSET Contents]
    /\ new \in [Places -> Contents]
    /\ kept \in [Places -> Contents]
    /\ mark \in BOOLEAN
    /\ pc \in [Runs -> Steps]
    /\ place \in [Runs -> Places]
    /\ seen \in [Runs -> [Paths -> SUBSET Contents]]
    /\ saw \in [Runs -> [Paths -> Contents]]
    /\ lost \in BOOLEAN

Init ==
    (* an earlier export, which ended well *)
    /\ disk = Old
    /\ list = [p \in Paths |-> {Old[p]}]
    /\ new = [i \in Places |-> None]
    /\ kept = [i \in Places |-> None]
    /\ mark = FALSE
    /\ pc = [r \in Runs |-> "start"]
    /\ place = [r \in Runs |-> 1]
    /\ seen = [r \in Runs |-> [p \in Paths |-> {}]]
    /\ saw = [r \in Runs |-> [p \in Paths |-> None]]
    /\ lost = FALSE

At(r, step) == pc[r] = step
Goes(r, step) == pc' = [pc EXCEPT ![r] = step]
Idle == \A r \in Runs : pc[r] \in Ended \cup {"start"}
IsEmpty == \A i \in Places : new[i] = None /\ kept[i] = None

(* `read_record`. The system lets go of a lock when its program ends, also when it is stopped *)
Start(r) ==
    /\ At(r, "start")
    /\ Locked => Idle
    /\ seen' = [seen EXCEPT ![r] = list]
    /\ Goes(r, "look")
    /\ UNCHANGED <<disk, list, new, kept, mark, place, saw, lost>>

(* `current` and `check_ours` for each file *)
Look(r) ==
    /\ At(r, "look")
    /\ saw' = [saw EXCEPT ![r] = disk]
    /\ Goes(r, IF ChecksOurs /\ \E p \in Paths : disk[p] # None /\ disk[p] \notin seen[r][p] THEN "refused" ELSE "clear")
    /\ UNCHANGED <<disk, list, new, kept, mark, place, seen, lost>>

(* `clear_staging` takes a folder with the mark for one that a stopped export left, and refuses files without it. It
   removes the files one after the other, and the mark in the order of the file system or last *)
Clear(r) ==
    /\ At(r, "clear")
    /\ Goes(r, IF mark \/ IsEmpty THEN "empty" ELSE "refused")
    /\ mark' = (mark /\ MarkLast)
    /\ UNCHANGED <<disk, list, new, kept, place, seen, saw, lost>>
Empty(r) ==
    /\ At(r, "empty")
    /\ new' = [i \in Places |-> None]
    /\ kept' = [i \in Places |-> None]
    (* `stage` begins with the mark *)
    /\ mark' = TRUE
    /\ Goes(r, "stage")
    /\ UNCHANGED <<disk, list, place, seen, saw, lost>>

(* `stage`, one file after the other, each with a copy of the one that it will replace *)
Stage(r) ==
    /\ At(r, "stage")
    /\ LET i == place[r]
           p == PathAt(r, i)
       IN /\ new' = [new EXCEPT ![i] = By(r, p)]
          /\ kept' = [kept EXCEPT ![i] = disk[p]]
          /\ IF i = 1 THEN place' = [place EXCEPT ![r] = 2] /\ UNCHANGED pc
             ELSE place' = [place EXCEPT ![r] = 1] /\ Goes(r, "during")
    /\ UNCHANGED <<disk, list, mark, seen, saw, lost>>

(* `write_record(folder, during)`: the old and the new version of each file count as written here *)
During(r) ==
    /\ At(r, "during")
    /\ list' = IF RecordFirst THEN [p \in Paths |-> {By(r, p), saw[r][p]} \ {None}] ELSE list
    /\ Goes(r, "move")
    /\ UNCHANGED <<disk, new, kept, mark, place, seen, saw, lost>>

(* `replace`. When a new file is not there, `put_back` moves the copies of the old ones back, and the export says that no
   file was changed. A copy that is gone as well leaves the new version, and the export says that *)
Move(r) ==
    /\ At(r, "move")
    /\ LET i == place[r]
           p == PathAt(r, i)
           first == PathAt(r, 1)
       IN IF new[i] # None
          THEN /\ disk' = [disk EXCEPT ![p] = new[i]]
               /\ lost' = (lost \/ disk[p] = Mine)
               /\ new' = [new EXCEPT ![i] = None]
               /\ IF i = 1 THEN place' = [place EXCEPT ![r] = 2] /\ UNCHANGED pc
                  ELSE Goes(r, "after") /\ UNCHANGED place
               /\ UNCHANGED <<list, kept>>
          ELSE /\ IF i = 2 /\ kept[1] = None
                  THEN Goes(r, "stopped") /\ UNCHANGED <<disk, list, kept>>
                  ELSE /\ disk' = IF i = 2 THEN [disk EXCEPT ![first] = kept[1]] ELSE disk
                       /\ kept' = IF i = 2 THEN [kept EXCEPT ![1] = None] ELSE kept
                       /\ list' = seen[r]
                       /\ Goes(r, "failed")
               /\ UNCHANGED <<new, place, lost>>
    /\ UNCHANGED <<mark, seen, saw>>

(* `write_record(folder, after)`, and then `discard` in the same two steps as `clear_staging` *)
After(r) ==
    /\ At(r, "after")
    /\ list' = [p \in Paths |-> {By(r, p)}]
    /\ Goes(r, "unmark")
    /\ UNCHANGED <<disk, new, kept, mark, place, seen, saw, lost>>
Unmark(r) ==
    /\ At(r, "unmark")
    /\ mark' = (mark /\ MarkLast)
    /\ Goes(r, "discard")
    /\ UNCHANGED <<disk, list, new, kept, place, seen, saw, lost>>
Discard(r) ==
    /\ At(r, "discard")
    /\ new' = [i \in Places |-> None]
    /\ kept' = [i \in Places |-> None]
    /\ mark' = FALSE
    /\ Goes(r, "done")
    /\ UNCHANGED <<disk, list, place, seen, saw, lost>>

Stop(r) ==
    /\ MayStop
    /\ pc[r] \notin Ended \cup {"start"}
    /\ Goes(r, "stopped")
    /\ UNCHANGED <<disk, list, new, kept, mark, place, seen, saw, lost>>

(* a slicer saves the project of a person over a file *)
Edit(p) ==
    /\ Edits = "anytime" \/ (Edits = "between" /\ Idle)
    /\ \A q \in Paths : disk[q] # Mine
    /\ disk' = [disk EXCEPT ![p] = Mine]
    /\ UNCHANGED <<list, new, kept, mark, pc, place, seen, saw, lost>>

Next ==
    \/ \E r \in Runs :
        \/ Start(r) \/ Look(r) \/ Clear(r) \/ Empty(r) \/ Stage(r) \/ During(r)
        \/ Move(r) \/ After(r) \/ Unmark(r) \/ Discard(r) \/ Stop(r)
    \/ \E p \in Paths : Edit(p)
    \/ (\A r \in Runs : pc[r] \in Ended) /\ UNCHANGED vars

-----------------------------------------------------------------------------
(* A file never holds what was made for another path: under the name of the base is never the lid *)
RightFile == \A p \in Paths : disk[p] \in {None, Mine} \/ disk[p][2] = p

(* When no export was stopped, all files are of one export *)
Whole == (\A r \in Runs : pc[r] \in Ended \ {"stopped"}) => \E by \in Runs \cup {"old"} : \A p \in Paths : disk[p] \in {Mine, <<by, p>>}

(* The next export takes no file of `save` for the work of a person *)
Knows == Idle => \A p \in Paths : disk[p] \in {None, Mine} \/ disk[p] \in list[p]

(* The next export takes no staging folder of `save` for one that something else made *)
Clears == Idle => mark \/ IsEmpty

(* No export writes over the work of a person *)
KeepsWork == ~lost
=============================================================================
