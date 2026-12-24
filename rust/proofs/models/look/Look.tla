-------------------------------- MODULE Look --------------------------------
(***************************************************************************)
(* Somebody looks whether the files in a folder are of the design of their *)
(* model, as `check` of the command does, while exports of two designs     *)
(* write there. An export moves its files into place one by one, the       *)
(* report last, and may be killed between two of them.                     *)
(***************************************************************************)
EXTENDS Naturals, Sequences

CONSTANTS
    Compare,  \* "digest" as the command does, or "files" as `exported_in` on the way to a later version does
    Own,      \* the design of the model that somebody looks from
    Locks,    \* whether a look keeps exports away, and is refused while one writes
    Exports,  \* the designs that are exported one after the other, over a whole export of `old`
    Fault     \* a mistake put into the steps, or "none"

(* A configuration takes one of these *)
Once == <<"new">>
Back == <<"new", "old">>
BackAgain == <<"new", "old", "new">>

Files == <<"3mf", "stl", "report">>
Kinds == {"3mf", "stl", "report"}
Order == IF Fault = "report first" THEN <<"report", "3mf", "stl">> ELSE Files

VARIABLES
    file,    \* the design of each file
    turn,    \* the export that comes next, or that writes now
    at,      \* the file that it moves next, or 0 between two exports
    look,    \* the step of the look: 0 before it, then the files that it has read, and 9 at its end
    seen,    \* whether all that it read was of this design
    was,     \* whether the whole folder was of it at some moment since the look began
    wasNot,  \* and whether it was not
    said     \* what the look says
vars == <<file, turn, at, look, seen, was, wasNot, said>>

IsOwn == \A k \in Kinds : file[k] = Own
TypeOK ==
    /\ file \in [Kinds -> {"old", "new"}]
    /\ turn \in 1..(Len(Exports) + 1)
    /\ at \in 0..3
    /\ look \in 0..9
    /\ seen \in BOOLEAN
    /\ was \in BOOLEAN
    /\ wasNot \in BOOLEAN
    /\ said \in {"", "same", "stale", "busy"}
Init ==
    /\ file = [k \in Kinds |-> "old"]
    /\ turn = 1
    /\ at = 0
    /\ look = 0
    /\ seen = TRUE
    /\ was = FALSE
    /\ wasNot = FALSE
    /\ said = ""

IsLooking == look \in 1..8
Notes == IF IsLooking
         THEN was' = (was \/ \A k \in Kinds : file'[k] = Own) /\ wasNot' = (wasNot \/ \E k \in Kinds : file'[k] # Own)
         ELSE UNCHANGED <<was, wasNot>>

Begin ==
    /\ turn <= Len(Exports)
    /\ at = 0
    /\ Locks => ~IsLooking
    /\ at' = 1
    /\ UNCHANGED <<file, turn, look, seen, was, wasNot, said>>
Move ==
    /\ at > 0
    /\ file' = [file EXCEPT ![Order[at]] = Exports[turn]]
    /\ at' = IF at = 3 THEN 0 ELSE at + 1
    /\ turn' = IF at = 3 THEN turn + 1 ELSE turn
    /\ Notes
    /\ UNCHANGED <<look, seen, said>>
Kill ==
    /\ at > 0
    /\ at' = 0
    /\ turn' = turn + 1
    /\ UNCHANGED <<file, look, seen, was, wasNot, said>>

Start ==
    /\ look = 0
    /\ IF Locks /\ at > 0
       THEN look' = 9 /\ said' = "busy" /\ UNCHANGED <<was, wasNot>>
       ELSE look' = 1 /\ was' = IsOwn /\ wasNot' = ~IsOwn /\ UNCHANGED said
    /\ UNCHANGED <<file, turn, at, seen>>
(* The report comes first, since it says which files there are and what is in them *)
Reads == IF Compare = "digest" THEN <<"report">> ELSE <<"report", "3mf", "stl">>
Read ==
    /\ look \in 1..Len(Reads)
    /\ seen' = (seen /\ file[Reads[look]] = Own)
    /\ look' = look + 1
    /\ UNCHANGED <<file, turn, at, was, wasNot, said>>
Say ==
    /\ look = Len(Reads) + 1
    /\ look' = 9
    /\ said' = IF seen THEN "same" ELSE "stale"
    /\ UNCHANGED <<file, turn, at, seen, was, wasNot>>
Next == Begin \/ Move \/ Kill \/ Start \/ Read \/ Say

(* A look that calls the files good says what was so at some moment of it *)
SameWasSo == said = "same" => was
(* and one that calls them stale as well *)
StaleWasSo == said = "stale" => wasNot

NeverSame == said # "same"
NeverStale == said # "stale"
NeverBusy == said # "busy"
=============================================================================
