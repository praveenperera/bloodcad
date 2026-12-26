------------------------------- MODULE Order -------------------------------
(***************************************************************************)
(* `part-order.json` beside the project files of a folder, step by step:   *)
(* the moves of an export, the way back after a move that the disk         *)
(* refuses, what `export_anew` takes away, and a kill at any moment. Any   *)
(* number of exports follow each other, and each may be killed.            *)
(*                                                                         *)
(* A slicer knows a part by its place in the project file, so no project   *)
(* file may ever have a part that the folder does not remember.            *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    First,      \* whether the order file moves before the project files, or after them
    Back,       \* the way back: "forward" from the first move on, or "backward" from the last one
    GoesOn,     \* whether it goes on after a file that cannot be put back
    KeepsOrder, \* whether the order file stays new as soon as one of the others does
    Marks,      \* whether an export that lays the folder out anew marks it until it is through, and all others are refused till then
    MostFails,  \* how many steps of one export the disk refuses
    Fault       \* a mistake put into the steps, or "none"

None == <<>>
Designs == {<<"base", "lid">>, <<"base", "lid", "spare">>, <<"base", "lid", "other">>, <<"lid", "base">>}
(* One set for all three files, since the checker cannot mix two *)
Seqs == Designs \cup {None, <<"spare">>, <<"other">>}
(* The third part lies on a plate of its own, which is another file *)
PlateOf(d) == CHOOSE p \in Seqs : IF Len(d) > 2 THEN Len(p) = 1 /\ p[1] = d[3] ELSE Len(p) = 0
Files == {"order", "project", "plate"}
Moves == IF First THEN <<"order", "project", "plate">> ELSE <<"project", "plate", "order">>

VARIABLES
    file,      \* the parts in each file on the disk, or `None` when it is not there
    old,       \* its copy from before this export
    new,       \* what this export puts there
    step,      \* "idle", "move" or "back"
    at,        \* which move
    moved,     \* the files that this export has moved and not put back
    stays,     \* whether one of them could not be put back
    fails,
    isAnew,    \* whether this export lays everything out anew
    unsure,    \* the project files from before an export that lays the folder out anew. Its caller says that nobody uses them
    wasUnsure, \* the same at the start of this export: a file that is put back is again what it was
    mark,      \* whether the folder has that mark
    wasMark,
    said
vars == <<file, old, new, step, at, moved, stays, fails, isAnew, unsure, wasUnsure, mark, wasMark, said>>

Contents == [Files -> Seqs]
TypeOK ==
    /\ file \in Contents
    /\ old \in Contents
    /\ new \in Contents
    /\ step \in {"idle", "move", "back"}
    /\ at \in 1..4
    /\ moved \in SUBSET Files
    /\ stays \in BOOLEAN
    /\ fails \in 0..MostFails
    /\ isAnew \in BOOLEAN
    /\ unsure \in SUBSET {"project", "plate"}
    /\ wasUnsure \in SUBSET {"project", "plate"}
    /\ mark \in BOOLEAN
    /\ wasMark \in BOOLEAN
    /\ said \in {"", "done", "refused", "unchanged", "mixed", "not removed", "killed"}
Empty == [f \in Files |-> None]
Init ==
    /\ file = Empty
    /\ old = Empty
    /\ new = Empty
    /\ step = "idle"
    /\ at = 1
    /\ moved = {}
    /\ stays = FALSE
    /\ fails = 0
    /\ isAnew = FALSE
    /\ unsure = {}
    /\ wasUnsure = {}
    /\ mark = FALSE
    /\ wasMark = FALSE
    /\ said = ""

Agree(a, b) == \A i \in 1..3 : i <= Len(a) /\ i <= Len(b) => a[i] = b[i]
End(word) ==
    /\ step' = "idle"
    /\ at' = 1
    /\ moved' = {}
    /\ stays' = FALSE
    /\ fails' = 0
    /\ isAnew' = FALSE
    /\ old' = Empty
    /\ wasUnsure' = {}
    /\ wasMark' = FALSE
    /\ new' = Empty
    /\ said' = word

Export(d, anew) ==
    /\ step = "idle"
    /\ LET before == IF anew THEN None ELSE file["order"] IN
       IF ~Agree(before, d) \/ (mark /\ ~anew)
       THEN /\ said' = "refused"
            /\ UNCHANGED <<file, old, new, step, at, moved, stays, fails, isAnew, unsure, wasUnsure, mark, wasMark>>
       ELSE /\ old' = file
            (* the folder remembers what went before. Without a third part no plate is written, and one from before stays *)
            /\ new' = [f \in Files |-> CASE f = "order" -> IF Len(before) > Len(d) THEN before ELSE d
                                        [] f = "project" -> d
                                        [] OTHER -> IF PlateOf(d) = None THEN file["plate"] ELSE PlateOf(d)]
            /\ step' = "move"
            /\ isAnew' = anew
            /\ mark' = (Marks /\ anew /\ file # Empty)
            /\ wasMark' = mark
            /\ unsure' = IF anew THEN {f \in {"project", "plate"} : file[f] # None} ELSE unsure
            /\ wasUnsure' = IF anew THEN {f \in {"project", "plate"} : file[f] # None} ELSE unsure
            /\ said' = ""
            /\ UNCHANGED <<file, at, moved, stays, fails>>

(* A file that has the right contents already is not moved *)
Move ==
    /\ step = "move"
    /\ at <= 3
    /\ LET f == Moves[at] IN
       /\ file' = [file EXCEPT ![f] = new[f]]
       /\ moved' = IF file[f] = new[f] THEN moved ELSE moved \cup {f}
       /\ unsure' = IF f = "plate" /\ PlateOf(new["project"]) = None THEN unsure ELSE unsure \ {f}
    /\ at' = at + 1
    /\ UNCHANGED <<old, new, step, stays, fails, isAnew, wasUnsure, mark, wasMark, said>>
MoveFails ==
    /\ step = "move"
    /\ at <= 3
    /\ file[Moves[at]] # new[Moves[at]]
    /\ fails < MostFails
    /\ fails' = fails + 1
    /\ step' = "back"
    /\ at' = 1
    (* a file that needed no move is again what it was before this export *)
    /\ unsure' = unsure \cup (wasUnsure \ moved)
    /\ UNCHANGED <<file, old, new, moved, stays, isAnew, wasUnsure, mark, wasMark, said>>

(* The way back over the files that moved, one after the other *)
Place(f) == CHOOSE i \in 1..3 : Moves[i] = f
Next1 == CHOOSE f \in moved :
    \A g \in moved : IF Back = "forward" THEN Place(f) <= Place(g) ELSE Place(f) >= Place(g)
PutBack ==
    /\ step = "back"
    /\ moved # {}
    /\ LET f == Next1 IN
       /\ IF (f = "project" /\ Fault = "skips a file") \/ (f = "order" /\ KeepsOrder /\ stays) THEN UNCHANGED file ELSE file' = [file EXCEPT ![f] = old[f]]
       /\ moved' = moved \ {f}
       /\ unsure' = IF f \in wasUnsure THEN unsure \cup {f} ELSE unsure
    /\ UNCHANGED <<old, new, step, at, stays, fails, isAnew, wasUnsure, mark, wasMark, said>>
PutBackFails ==
    /\ step = "back"
    /\ moved # {}
    /\ fails < MostFails
    /\ IF GoesOn
       THEN /\ fails' = fails + 1
            /\ stays' = TRUE
            /\ moved' = moved \ {Next1}
            /\ UNCHANGED <<old, new, step, at, isAnew, wasUnsure, mark, wasMark, said>>
       ELSE End("mixed") /\ UNCHANGED mark
    /\ UNCHANGED <<file, unsure>>
BackEnds ==
    /\ step = "back"
    /\ moved = {}
    /\ End(IF stays THEN "mixed" ELSE "unchanged")
    (* the list from before, with its mark, comes back only when every file did, and that can fail too *)
    /\ \/ mark' = IF stays THEN mark ELSE wasMark
       \/ fails < MostFails /\ UNCHANGED mark
    /\ UNCHANGED <<file, unsure>>

(* What the new version no longer has goes only when the folder is laid out anew *)
Remove ==
    /\ step = "move"
    /\ at = 4
    /\ IF isAnew /\ PlateOf(new["project"]) = None /\ file["plate"] # None
       THEN \/ file' = [file EXCEPT !["plate"] = None] /\ unsure' = unsure \ {"plate"} /\ mark' = (mark /\ Fault = "mark stays") /\ End("done")
            \/ fails < MostFails /\ UNCHANGED <<file, unsure, mark>> /\ End("not removed")
       ELSE UNCHANGED <<file, unsure>> /\ mark' = (mark /\ Fault = "mark stays") /\ End("done")
Kill ==
    /\ step # "idle"
    /\ End("killed")
    /\ UNCHANGED <<file, unsure, mark>>

Next ==
    \/ \E d \in Designs, anew \in BOOLEAN : Export(d, anew)
    \/ Move \/ MoveFails \/ PutBack \/ PutBackFails \/ BackEnds \/ Remove \/ Kill

-----------------------------------------------------------------------------
KnowsProject == \A i \in 1..Len(file["project"]) : i <= Len(file["order"]) /\ file["order"][i] = file["project"][i]
KnowsPlate == \A i \in 1..Len(file["plate"]) : \E k \in 1..Len(file["order"]) : file["order"][k] = file["plate"][i]
(* At every moment the order file knows each part of the project files, at its place. Those from before an export that lays the
   folder out anew do not count *)
Known == ("project" \notin unsure => KnowsProject) /\ ("plate" \notin unsure => KnowsPlate)
(* The same with those too *)
KnownAlways == KnowsProject /\ KnowsPlate
(* The same, unless the folder has the mark that keeps all other exports out *)
KnownOrMarked == KnownAlways \/ mark
(* An export that is done leaves no mark *)
DoneIsClean == said = "done" => ~mark
(* An export that says that it changed nothing changed nothing *)
SaysUnchanged == step = "back" /\ moved = {} /\ ~stays => file = old

(* So no export is let in that puts another part in the place of one in the project file on the disk *)
NoSwap == ~(step = "move" /\ at = 1 /\ ~isAnew /\ Len(file["project"]) = 3 /\ Len(new["project"]) = 3
            /\ file["project"][3] # new["project"][3])
NeverMarked == ~(step = "idle" /\ mark)
NeverMixed == said # "mixed"
NeverUnchanged == said # "unchanged"
NeverNotRemoved == said # "not removed"
NeverStays == ~(file["plate"] # None /\ Len(file["project"]) = 2 /\ said = "done")
=============================================================================
