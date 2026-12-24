------------------------------- MODULE There -------------------------------
(***************************************************************************)
(* What `files_in` says about the files in a folder, after any exports of  *)
(* three designs that were killed, refused by the disk or done, and after  *)
(* a person changed or removed files between them, or copied the folder    *)
(* without its hidden list.                                                *)
(*                                                                         *)
(* A look keeps exports away, so it is one step between them here.         *)
(* `../look` has the look file by file. How the parts keep their places is *)
(* in `../order`.                                                          *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
    Exports,  \* how many exports there are
    Touches,  \* how many times a person does something
    MostFails, \* how many steps the disk refuses in all
    CanLose,  \* whether the hidden list can get lost
    Fault     \* a mistake put into the steps, or "none"

Designs == 1..3
Files == {"plates", "stl", "extra", "report"}
(* Contents of a file: 0 when it is not there, 1 to 3 as an export of a design writes it, 4 what a person wrote, and for a
   report 5 to 7 when a person changed it and it still can be read as that of design 1 to 3 *)
Contents == 0..7
(* The first two designs have a file in common, and only the second has the extra one *)
Of(d, f) == IF f = "extra" THEN (IF d = 2 THEN 2 ELSE 0) ELSE IF f = "stl" /\ d = 2 THEN 1 ELSE d
FilesOf(d) == {f \in Files : Of(d, f) # 0}
At(i) == IF i = 1 THEN "plates" ELSE IF i = 2 THEN "stl" ELSE IF i = 3 THEN "extra" ELSE "report"

VARIABLES
    file,   \* the contents of each file
    list,   \* the hidden list: for each file the contents that count as written by an export
    mark,   \* whether the list says that an export which lays the folder out anew is not through
    step,   \* "idle", "move", "back" or "end"
    at,     \* which file is next
    design, \* the design that is exported
    isAnew, \* whether this export lays the folder out anew
    old, oldList, oldMark, \* what was there before this export
    stays,  \* whether a file could not be put back
    lost,   \* whether the list ever got lost
    runs, touches, fails
vars == <<file, list, mark, step, at, design, isAnew, old, oldList, oldMark, stays, lost, runs, touches, fails>>

TypeOK ==
    /\ file \in [Files -> Contents]
    /\ list \in [Files -> SUBSET Contents]
    /\ mark \in BOOLEAN
    /\ step \in {"idle", "move", "back", "end"}
    /\ at \in 0..5
    /\ design \in Designs
    /\ isAnew \in BOOLEAN
    /\ old \in [Files -> Contents]
    /\ oldList \in [Files -> SUBSET Contents]
    /\ oldMark \in BOOLEAN
    /\ stays \in BOOLEAN
    /\ lost \in BOOLEAN
    /\ runs \in 0..Exports
    /\ touches \in 0..Touches
    /\ fails \in 0..MostFails
Init ==
    /\ file = [f \in Files |-> 0]
    /\ list = [f \in Files |-> {}]
    /\ mark = FALSE
    /\ step = "idle"
    /\ at = 0
    /\ design = 1
    /\ isAnew = FALSE
    /\ old = [f \in Files |-> 0]
    /\ oldList = [f \in Files |-> {}]
    /\ oldMark = FALSE
    /\ stays = FALSE
    /\ lost = FALSE
    /\ runs = 0
    /\ touches = 0
    /\ fails = 0

HasList == \E f \in Files : list[f] # {}
(* What an export of this design would replace although no export wrote it *)
Foreign(d) == {f \in FilesOf(d) : Fault # "takes all" /\ file[f] # 0 /\ file[f] # Of(d, f) /\ file[f] \notin list[f]}
Rest == /\ step' = "idle"
        /\ at' = 0
        /\ design' = 1
        /\ isAnew' = FALSE
        /\ old' = [f \in Files |-> 0]
        /\ oldList' = [f \in Files |-> {}]
        /\ oldMark' = FALSE
        /\ stays' = FALSE

(* The list while the files are replaced comes before the first of them. An export that is refused changes nothing *)
Export(d, anew) ==
    /\ step = "idle"
    /\ runs < Exports
    /\ Foreign(d) = {}
    /\ ~mark \/ anew
    /\ runs' = runs + 1
    /\ step' = "move"
    /\ at' = 1
    /\ design' = d
    /\ isAnew' = anew
    /\ old' = file
    /\ oldList' = list
    /\ oldMark' = mark
    /\ list' = [f \in Files |-> IF f \in FilesOf(d) THEN {Of(d, f)} \cup (IF file[f] = 0 THEN {} ELSE {file[f]}) ELSE list[f]]
    /\ mark' = (anew /\ HasList)
    /\ UNCHANGED <<file, stays, lost, touches, fails>>
Move ==
    /\ step = "move"
    /\ LET f == At(at) IN file' = [file EXCEPT ![f] = IF Of(design, f) = 0 THEN file[f] ELSE Of(design, f)]
    /\ at' = IF at = 4 THEN 0 ELSE at + 1
    /\ step' = IF at = 4 THEN "end" ELSE "move"
    /\ UNCHANGED <<list, mark, design, isAnew, old, oldList, oldMark, stays, lost, runs, touches, fails>>
MoveFails ==
    /\ step = "move"
    /\ fails < MostFails
    /\ Of(design, At(at)) # 0
    /\ file[At(at)] # Of(design, At(at))
    /\ fails' = fails + 1
    /\ step' = "back"
    /\ at' = at - 1
    /\ UNCHANGED <<file, list, mark, design, isAnew, old, oldList, oldMark, stays, lost, runs, touches>>
PutBack ==
    /\ step = "back"
    /\ at > 0
    /\ at' = at - 1
    /\ \/ file' = [file EXCEPT ![At(at)] = old[At(at)]] /\ UNCHANGED <<stays, fails>>
       \/ /\ fails < MostFails
          /\ file[At(at)] # old[At(at)]
          /\ fails' = fails + 1
          /\ stays' = TRUE
          /\ UNCHANGED file
    /\ UNCHANGED <<list, mark, step, design, isAnew, old, oldList, oldMark, lost, runs, touches>>
(* The list from before comes back only when every file did *)
BackEnds ==
    /\ step = "back"
    /\ at = 0
    /\ \/ stays /\ UNCHANGED <<list, mark, fails>>
       \/ ~stays /\ list' = oldList /\ mark' = oldMark /\ UNCHANGED fails
       \/ ~stays /\ fails < MostFails /\ fails' = fails + 1 /\ UNCHANGED <<list, mark>>
    /\ Rest
    /\ UNCHANGED <<file, lost, runs, touches>>
(* What the design no longer has goes when the folder is laid out anew, unless somebody changed it. Then the list says that the
   export is through *)
Goes == isAnew /\ Of(design, "extra") = 0 /\ oldList["extra"] # {} /\ (file["extra"] = 0 \/ file["extra"] \in oldList["extra"])
Remove ==
    /\ step = "end"
    /\ Goes
    /\ file["extra"] # 0
    /\ file' = [file EXCEPT !["extra"] = 0]
    /\ UNCHANGED <<list, mark, step, at, design, isAnew, old, oldList, oldMark, stays, lost, runs, touches, fails>>
Finish ==
    /\ step = "end"
    /\ Goes => file["extra"] = 0
    /\ list' = [f \in Files |-> IF f \in FilesOf(design) THEN {Of(design, f)} ELSE IF Goes THEN {} ELSE list[f]]
    /\ mark' = FALSE
    /\ Rest
    /\ UNCHANGED <<file, lost, runs, touches, fails>>
(* Killed, or a file that could not be removed, or the last list that could not be written *)
Stop ==
    /\ step # "idle"
    /\ Rest
    /\ UNCHANGED <<file, list, mark, lost, runs, touches, fails>>

Touch ==
    /\ step = "idle"
    /\ touches < Touches
    /\ touches' = touches + 1
    /\ \/ \E f \in Files :
            /\ file[f] # 0
            /\ \/ file' = [file EXCEPT ![f] = 0]
               \/ file' = [file EXCEPT ![f] = 4]
               \/ f = "report" /\ file[f] \in 1..3 /\ file' = [file EXCEPT ![f] = file[f] + 4]
            /\ UNCHANGED <<list, mark, lost>>
       \/ /\ CanLose
          /\ HasList
          /\ list' = [f \in Files |-> {}]
          /\ mark' = FALSE
          /\ lost' = TRUE
          /\ UNCHANGED file
    /\ UNCHANGED <<step, at, design, isAnew, old, oldList, oldMark, stays, runs, fails>>

Next ==
    \/ \E d \in Designs, anew \in BOOLEAN : Export(d, anew)
    \/ Move \/ MoveFails \/ PutBack \/ BackEnds \/ Remove \/ Finish \/ Stop \/ Touch

-----------------------------------------------------------------------------
(* The design that the report names, or 0 when nobody can read it *)
Named == IF file["report"] \in 1..3 THEN file["report"] ELSE IF file["report"] \in 5..7 THEN file["report"] - 4 ELSE 0
State(f) ==
    IF f = "report"
    THEN IF ~HasList \/ file[f] \in list[f] THEN "written" ELSE "changed"
    ELSE IF file[f] = Of(Named, f) /\ Fault # "written counts as older" THEN "written"
         ELSE IF file[f] = 0 /\ Fault = "missing counts as written" THEN "written"
         ELSE IF file[f] = 0 THEN "older"
         ELSE IF (file[f] \in list[f] /\ Fault # "older counts as changed") \/ Fault = "changed counts as older" THEN "older"
         ELSE "changed"
Stale(own) == {f \in FilesOf(Named) : State(f) = "older" \/ (State(f) = "written" /\ Named # own)}
Changed(own) == {f \in FilesOf(Named) : State(f) = "changed"}
Says(own) ==
    IF mark THEN "mixed"
    ELSE IF file["report"] = 0 THEN (IF \A f \in Files : file[f] = 0 THEN "nothing" ELSE "no report")
    ELSE IF Named = 0 THEN "bad report"
    ELSE IF Fault = "digest alone" THEN (IF Named = own THEN "of this" ELSE "stale")
    ELSE IF Stale(own) # {} THEN "stale"
    ELSE IF Changed(own) # {} THEN "changed"
    ELSE "of this"
CannotTell == {"mixed", "no report", "bad report"}

IsLook == step = "idle"
(* Whether every file is as an export of this design writes it. Without the list nobody can tell whether the report is *)
IsFresh(own) == \A f \in FilesOf(own) : file[f] = Of(own, f) \/ (lost /\ f = "report" /\ Named = own)
(* Files that are called those of this design are those, all of them *)
FreshIsFresh == IsLook => \A own \in Designs : Says(own) = "of this" => IsFresh(own)
(* and when they are, no other answer comes but that nobody can tell *)
FreshIsTold == IsLook => \A own \in Designs :
    (\A f \in FilesOf(own) : file[f] = Of(own, f)) => Says(own) \in {"of this", "mixed"} \/ lost
(* While the list is there, exactly the files that a person changed are called changed, and never one of an export or a missing one *)
ChangedIsByHand == IsLook /\ ~lost => \A own \in Designs : Says(own) \in {"stale", "changed"} =>
    Changed(own) = {f \in FilesOf(Named) : file[f] >= 4}
(* An old or missing file is called stale, and one that a person changed never is. Also without the list *)
StaleIsNotByHand == IsLook /\ ~lost => \A own \in Designs : Says(own) \in {"stale", "changed"} =>
    /\ \A f \in Stale(own) : file[f] < 4
    /\ \A f \in FilesOf(Named) : file[f] < 4 /\ file[f] # Of(own, f) => f \in Stale(own)
(* Files of two designs side by side that no report tells apart are never called those of one *)
CannotTellIsSaid == IsLook => \A own \in Designs :
    ((\E f \in FilesOf(own) : file[f] # Of(own, f) /\ (f # "report" \/ file[f] < 4)) => Says(own) # "of this")
(* No export replaces a file that is called changed *)
ChangedIsKept == IsLook => \A own \in Designs : Says(own) \in {"stale", "changed"} =>
    Changed(own) \cap {f \in FilesOf(own) : file[f] # Of(own, f)} \subseteq Foreign(own)
(* The next export writes over stale files when none is called changed. A file of that design that the report does not name can
   still be of a person, and then it is refused *)
StaleIsReplaced == IsLook => \A own \in Designs : Says(own) = "stale" /\ Changed(own) = {} => Foreign(own) = {}

NeverOfThis == ~(IsLook /\ runs = 2 /\ Says(2) = "of this")
NeverStale == ~(IsLook /\ Says(2) = "stale")
NeverChanged == ~(IsLook /\ Says(2) = "changed")
NeverBoth == ~(IsLook /\ Says(2) = "stale" /\ Changed(2) # {})
NeverMixed == ~(IsLook /\ Says(2) = "mixed")
NeverNoReport == ~(IsLook /\ Says(2) = "no report")
NeverBadReport == ~(IsLook /\ Says(2) = "bad report")
=============================================================================
