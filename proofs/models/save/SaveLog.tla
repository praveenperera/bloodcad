------------------------------ MODULE SaveLog ------------------------------
(***************************************************************************)
(* The steps of `Save` for lists of what real exports did. One list has    *)
(* many folders, one after the other, so WarpSpec starts only once.        *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS Runs, Last, Many, Pictures, DiskLocks, MayKill, MostFails, Edits, Fault

VARIABLES disk, list, flag, cut, dir, mark, new, old, next, text, textFlag, held, pc, turn, seen, sawFlag, saw, tries, left, first, stuck, mind, told, named, changed, lost, fails,
    begun, \* how many exports have started in this folder
    kills, \* how many of them were killed
    round  \* counts the folders. It goes around after more of them than steps can be hidden

S == INSTANCE Save

Init == S!Init /\ round = 0 /\ begun = 0 /\ kills = 0

counts == <<round, begun, kills>>

(* The same steps under the same names, which the lists use *)
Start(r) == S!Start(r) /\ begun' = begun + 1 /\ UNCHANGED <<round, kills>>
Lock(r) == S!Lock(r) /\ UNCHANGED counts
Read(r) == S!Read(r) /\ UNCHANGED counts
Look(r) == S!Look(r) /\ UNCHANGED counts
Clear(r) == S!Clear(r) /\ UNCHANGED counts
Make(r) == S!Make(r) /\ UNCHANGED counts
Mark(r) == S!Mark(r) /\ UNCHANGED counts
NewHalf(r) == S!NewHalf(r) /\ UNCHANGED counts
New(r) == S!New(r) /\ UNCHANGED counts
OldHalf(r) == S!OldHalf(r) /\ UNCHANGED counts
Old(r) == S!Old(r) /\ UNCHANGED counts
DuringHalf(r) == S!DuringHalf(r) /\ UNCHANGED counts
DuringWhole(r) == S!DuringWhole(r) /\ UNCHANGED counts
DuringMove(r) == S!DuringMove(r) /\ UNCHANGED counts
Move(r) == S!Move(r) /\ UNCHANGED counts
Remove(r) == S!Remove(r) /\ UNCHANGED counts
AfterHalf(r) == S!AfterHalf(r) /\ UNCHANGED counts
AfterWhole(r) == S!AfterWhole(r) /\ UNCHANGED counts
AfterMove(r) == S!AfterMove(r) /\ UNCHANGED counts
Back(r) == S!Back(r) /\ UNCHANGED counts
UndoHalf(r) == S!UndoHalf(r) /\ UNCHANGED counts
UndoWhole(r) == S!UndoWhole(r) /\ UNCHANGED counts
UndoMove(r) == S!UndoMove(r) /\ UNCHANGED counts
Wipe(r) == S!Wipe(r) /\ UNCHANGED counts
Wiped(r) == S!Wiped(r) /\ UNCHANGED counts
Fails(r) == S!Fails(r) /\ UNCHANGED counts
Kill(r) == S!Kill(r) /\ kills' = kills + 1 /\ UNCHANGED <<round, begun>>
Edit(f, p) == S!Edit(f, p) /\ UNCHANGED counts

(* A new folder, in either of the two ways that they start *)
Again ==
    /\ \A r \in Runs : pc[r] \in S!Over \cup {"start"}
    /\ round' = (round + 1) % 20
    /\ begun' = 0
    /\ kills' = 0
    /\ \E some \in BOOLEAN :
        /\ disk' = [f \in S!Folders |-> [p \in S!Paths |-> IF some /\ p \in S!OldPaths THEN <<"old", p>> ELSE S!None]]
        /\ list' = [f \in S!Folders |-> [p \in S!Paths |-> IF some /\ p \in S!OldPaths THEN {<<"old", p>>} ELSE {}]]
    /\ dir' = [f \in S!Folders |-> FALSE]
    /\ mark' = [f \in S!Folders |-> FALSE]
    /\ flag' = [f \in S!Folders |-> FALSE]
    /\ cut' = [f \in S!Folders |-> FALSE]
    /\ textFlag' = [f \in S!Folders |-> FALSE]
    /\ new' = [f \in S!Folders |-> S!NoCopies]
    /\ old' = [f \in S!Folders |-> S!NoCopies]
    /\ next' = [f \in S!Folders |-> "no"]
    /\ text' = [f \in S!Folders |-> S!NoRecord]
    /\ held' = [r \in Runs |-> {}]
    /\ pc' = [r \in Runs |-> "start"]
    /\ turn' = [r \in Runs |-> 1]
    /\ sawFlag' = [r \in Runs |-> [f \in S!Folders |-> FALSE]]
    /\ seen' = [r \in Runs |-> [f \in S!Folders |-> S!NoRecord]]
    /\ saw' = [r \in Runs |-> [f \in S!Folders |-> S!NoFiles]]
    /\ tries' = [r \in Runs |-> 1]
    /\ left' = [r \in Runs |-> {}]
    /\ first' = [r \in Runs |-> S!NoFiles]
    /\ stuck' = [r \in Runs |-> {}]
    /\ mind' = [r \in Runs |-> ""]
    /\ told' = [r \in Runs |-> ""]
    /\ named' = [r \in Runs |-> {}]
    /\ changed' = [r \in Runs |-> FALSE]
    /\ lost' = FALSE
    /\ fails' = 0

Next ==
    \/ \E r \in Runs :
        \/ Start(r) \/ Lock(r) \/ Read(r) \/ Look(r) \/ Clear(r) \/ Make(r) \/ Mark(r) \/ NewHalf(r) \/ New(r) \/ OldHalf(r)
        \/ Old(r) \/ DuringHalf(r) \/ DuringWhole(r) \/ DuringMove(r) \/ Move(r) \/ Remove(r) \/ AfterHalf(r) \/ AfterWhole(r)
        \/ AfterMove(r) \/ Back(r) \/ UndoHalf(r) \/ UndoWhole(r) \/ UndoMove(r) \/ Wipe(r) \/ Wiped(r) \/ Fails(r) \/ Kill(r)
    \/ \E f \in S!Folders, p \in S!Paths : Edit(f, p)
    \/ Again

TypeOK == S!TypeOK /\ round \in 0..19 /\ begun \in 0..5 /\ kills \in 0..3
RightFile == S!RightFile
SaysDone == S!SaysDone
SaysRefused == S!SaysRefused
SaysUnchanged == S!SaysUnchanged
SaysMixed == S!SaysMixed
SaysFirstTry == S!SaysFirstTry
GuardStays == S!GuardStays
CutIsMarked == S!CutIsMarked
Knows == S!Knows
Clears == S!Clears
KeepsWork == S!KeepsWork
=============================================================================
