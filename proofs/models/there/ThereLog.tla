----------------------------- MODULE ThereLog -----------------------------
(***************************************************************************)
(* The answers of the real `files_in` beside the model `There`, in folders *)
(* where a person changes and removes files between real exports, and where *)
(* exports are killed. A list has many folders one after the other. The    *)
(* files that an export replaces are for the search to find. After         *)
(* everything else comes a rest of as many steps, so that the search       *)
(* between two lines never tries many of them in a row.                    *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Exports, Touches, MostFails, CanLose, Fault
VARIABLES
    file, list, mark, step, at, design, isAnew, old, oldList, oldMark, stays, lost, runs, touches, fails,
    said,    \* what the last command said
    stale,   \* the files that it called stale
    changed, \* and those that it called changed
    round,
    rest

T == INSTANCE There

LogTypeOK ==
    /\ T!TypeOK
    /\ said \in {"", "done", "killed", "refused", "nothing", "no report", "bad report", "mixed", "of this", "stale", "changed"}
    /\ stale \in SUBSET T!Files
    /\ changed \in SUBSET T!Files
    /\ round \in 0..19
    /\ rest \in 0..5
Init == T!Init /\ said = "" /\ stale = {} /\ changed = {} /\ round = 0 /\ rest = 0

Quiet == stale' = {} /\ changed' = {} /\ UNCHANGED round
Asked == rest = 0 /\ rest' = 5
Rest == rest > 0 /\ rest' = rest - 1 /\ UNCHANGED <<T!vars, said, stale, changed, round>>

(* An export begins, replaces its files, and is done *)
Begins(d, anew) == T!Export(d, anew) /\ said' = "" /\ Quiet /\ rest = 0 /\ UNCHANGED rest
Inside == (T!Move \/ T!Remove) /\ UNCHANGED <<said, stale, changed, round, rest>>
Done(d, anew) == T!Finish /\ design = d /\ isAnew = anew /\ said' = "done" /\ Quiet /\ Asked
(* One that is killed on its way, after any number of its files *)
Stops(d, anew) == T!Stop /\ design = d /\ isAnew = anew /\ said' = "killed" /\ Quiet /\ Asked
(* One that would replace a file which no export wrote, or that goes on where one which lays the folder out anew was killed *)
Refused(d, anew) == step = "idle" /\ (T!Foreign(d) # {} \/ (mark /\ ~anew)) /\ said' = "refused" /\ Quiet /\ Asked /\ UNCHANGED T!vars
Works == T!Touch /\ lost' = lost /\ said' = "" /\ Quiet /\ Asked
Loses == T!Touch /\ lost' = TRUE /\ said' = "" /\ Quiet /\ Asked
Look(own) ==
    /\ step = "idle"
    /\ said' = T!Says(own)
    /\ stale' = IF T!Says(own) = "stale" THEN T!Stale(own) ELSE {}
    /\ changed' = IF T!Says(own) \in {"stale", "changed"} THEN T!Changed(own) ELSE {}
    /\ Asked
    /\ UNCHANGED <<T!vars, round>>

(* The next folder of the list is a new one *)
Again ==
    /\ step = "idle"
    /\ file' = [f \in T!Files |-> 0]
    /\ list' = [f \in T!Files |-> {}]
    /\ mark' = FALSE
    /\ lost' = FALSE
    /\ runs' = 0
    /\ touches' = 0
    /\ fails' = 0
    /\ said' = ""
    /\ stale' = {}
    /\ changed' = {}
    /\ round' = (round + 1) % 20
    /\ Asked
    /\ UNCHANGED <<step, at, design, isAnew, old, oldList, oldMark, stays>>

Next ==
    \/ Inside \/ Works \/ Loses \/ Rest \/ Again
    \/ \E d \in T!Designs : Look(d)
    \/ \E d \in T!Designs, anew \in BOOLEAN : Begins(d, anew)
    \/ \E d \in T!Designs, anew \in BOOLEAN : Done(d, anew)
    \/ \E d \in T!Designs, anew \in BOOLEAN : Stops(d, anew)
    \/ \E d \in T!Designs, anew \in BOOLEAN : Refused(d, anew)

FreshIsFresh == T!FreshIsFresh
FreshIsTold == T!FreshIsTold
ChangedIsByHand == T!ChangedIsByHand
StaleIsNotByHand == T!StaleIsNotByHand
CannotTellIsSaid == T!CannotTellIsSaid
=============================================================================
