----------------------------- MODULE FolderLog -----------------------------
(***************************************************************************)
(* The steps of real exports beside the model `Folder`. A list has many    *)
(* folders one after the other. `of` is the design of each file, as the    *)
(* files themselves show it. `begun` counts what somebody asked for. After *)
(* each of those comes a rest of a few steps, so that the search between   *)
(* two lines never tries many of them in a row.                            *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Designs, MayKill, Crowded, Strict, Fault
VARIABLES design, excepts, verified, file, lists, remembers, report, listed, marked, doing, plan, loaded, said, of, round, begun, rest

F == INSTANCE Folder

Shown(f) == [k \in {"3mf", "parts", "report"} |-> f[k][1]]
LogTypeOK ==
    /\ F!TypeOK
    /\ of \in [{"3mf", "parts", "report"} -> {"none"} \cup Designs]
    /\ round \in 0..19
    /\ begun \in 0..19
    /\ rest \in 0..3
Init == F!Init /\ of = Shown(file) /\ round = 0 /\ begun = 0 /\ rest = 0

Shows == of' = Shown(file') /\ UNCHANGED <<round, begun, rest>>
Asked == rest = 0 /\ rest' = 3 /\ of' = Shown(file') /\ UNCHANGED round /\ begun' = (begun + 1) % 20
Rest == doing = 0 /\ rest > 0 /\ rest' = rest - 1 /\ UNCHANGED <<F!vars, of, round, begun>>
Change == F!Change /\ Asked
Verify == F!Verify /\ Asked
Export == F!Export /\ Asked
ExportAnew == F!ExportAnew /\ Asked
List == F!List /\ Shows
Move == F!Move /\ Shows
Finish == F!Finish /\ Shows
Kill == F!Kill /\ Shows
Check == F!Check /\ Shows

(* The next folder of the list is a new one *)
Again ==
    /\ doing = 0
    /\ rest = 0
    /\ design' \in Designs
    /\ excepts' = {}
    /\ verified' = "none"
    /\ file' = [k \in F!Kinds |-> F!NoFile]
    /\ lists' = <<>>
    /\ remembers' = <<>>
    /\ report' = [open |-> {}, excepts |-> {}]
    /\ listed' = FALSE
    /\ marked' = FALSE
    /\ doing' = 0
    /\ plan' = F!NoPlan
    /\ loaded' = [i \in 1..3 |-> {}]
    /\ said' = ""
    /\ of' = Shown(file')
    /\ round' = (round + 1) % 20
    /\ begun' = 0
    /\ rest' = 3

Next == Change \/ Verify \/ Export \/ ExportAnew \/ List \/ Move \/ Finish \/ Kill \/ Check \/ Rest \/ Again

OnlyVerified == F!OnlyVerified
DoneIsWhole == F!DoneIsWhole
ReportFits == F!ReportFits
OnlyExcepted == F!OnlyExcepted
NamedIsKnown == F!NamedIsKnown
PlaceStays == F!PlaceStays
KnowsParts == F!KnowsParts
AgainWorks == F!AgainWorks
SameIsSame == F!SameIsSame
StaleIsStale == F!StaleIsStale
=============================================================================
