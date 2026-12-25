----------------------------- MODULE BudgetLog -----------------------------
(***************************************************************************)
(* The steps of real runs on real threads beside the model `Budget`. A     *)
(* list has many of them, one after the other. A line stands for something *)
(* that a thread did or heard while no other one could write a line. What  *)
(* happens inside the kernel between two lines is for the search to find.  *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Workers, Kinds, Pieces, CanUnset, First, InPool, Aside, Fault
VARIABLES
    reached, isOver, isStop, given, piece, outer, run, said, stack, watch, pc, asks, around,
    told,   \* what each piece found so far
    heard,  \* what the caller of each run heard
    round,
    rest    \* steps in which nothing happens after each line, so that the search between two lines never tries many of them

B == INSTANCE Budget

LogTypeOK ==
    /\ B!TypeOK
    /\ told \in [Pieces -> {"", "on", "good", "whole", "cut", "refused"}]
    /\ heard \in [B!Runs -> {"", "ok"} \cup B!Limits]
    /\ round \in 0..19
    /\ rest \in 0..5
(* The budgets of a line have no time at all, or as much as they want. The threads of the pool take the pieces, and the callers
   sleep *)
Late == IF "time" \in Kinds THEN [B!Runs -> BOOLEAN] ELSE {[r \in B!Runs |-> FALSE]}

Init ==
    /\ reached = [r \in B!Runs |-> "none"]
    /\ isOver \in Late
    /\ isStop = [r \in B!Runs |-> FALSE]
    /\ given = [r \in B!Runs |-> IF isOver[r] THEN {"time"} ELSE {}]
    /\ piece = [p \in Pieces |-> "left"]
    /\ outer = [r \in B!Runs |-> "none"]
    /\ run = [r \in B!Runs |-> "no"]
    /\ said = [r \in B!Runs |-> ""]
    /\ stack = [t \in B!Threads |-> <<>>]
    /\ watch = [t \in B!Threads |-> "none"]
    /\ pc = [t \in B!Threads |-> "idle"]
    /\ asks = [t \in B!Threads |-> "none"]
    /\ around = [t \in B!Threads |-> "none"]
    /\ told = [p \in Pieces |-> ""]
    /\ heard = [r \in B!Runs |-> ""]
    /\ round = 0
    /\ rest = 0

Line == rest = 0 /\ rest' = 5
Rest == rest > 0 /\ rest' = rest - 1 /\ UNCHANGED <<B!vars, told, heard, round>>
IsAt(t, step) == pc[t] = step /\ B!Top(t).name \in Pieces
Name(t) == B!Top(t).name

(* The work of a piece begins *)
Body(p) == \E t \in B!Threads :
    /\ Line
    /\ IsAt(t, "work")
    /\ Name(t) = p
    /\ told[p] = ""
    /\ told' = [told EXCEPT ![p] = "on"]
    /\ UNCHANGED <<B!vars, heard, round>>
(* It asks its budget, and hears the answer *)
Heard(p) == \E t \in B!Threads :
    /\ Line
    /\ IsAt(t, "size")
    /\ Name(t) = p
    /\ p # "a1"
    /\ told[p] = "on"
    /\ told' = [told EXCEPT ![p] = IF piece[p] = "cut" THEN "refused" ELSE "good"]
    /\ UNCHANGED <<B!vars, heard, round>>
(* It has a solid of some size, and ends *)
Size(p) == \E t \in B!Threads :
    /\ Line
    /\ IsAt(t, "size")
    /\ Name(t) = p
    /\ told[p] \in {"good", "refused"} \/ (p = "a1" /\ heard["c"] # "")
    /\ B!Size(t)
    /\ told' = [told EXCEPT ![p] = piece'[p]]
    /\ UNCHANGED <<heard, round>>
(* A run has ended, and its caller hears what came of it *)
Said(r) ==
    /\ Line
    /\ said[r] # ""
    /\ heard[r] = ""
    /\ heard' = [heard EXCEPT ![r] = said[r]]
    /\ UNCHANGED <<B!vars, told, round>>
Stop(r) == Line /\ B!Stop(r) /\ UNCHANGED <<told, heard, round>>

(* What nobody outside of the kernel sees *)
Inside == \E t \in B!Threads :
    /\ rest = 0
    /\ \/ B!Start(t) \/ (t \in Workers /\ \E p \in Pieces : B!Take(t, p)) \/ B!Reached(t) \/ B!Clock(t) \/ B!End(t) \/ B!Join(t)
       \/ (IsAt(t, "work") /\ told[Name(t)] = "on" /\ (B!Nested(t) \/ B!Work(t)))
    /\ UNCHANGED <<told, heard, round, rest>>

(* The next runs of the list are new ones *)
Again ==
    /\ Line
    /\ \A r \in B!Runs : heard[r] # "" \/ run[r] = "no"
    /\ reached' = [r \in B!Runs |-> "none"]
    /\ isOver' \in Late
    /\ isStop' = [r \in B!Runs |-> FALSE]
    /\ given' = [r \in B!Runs |-> IF isOver'[r] THEN {"time"} ELSE {}]
    /\ piece' = [p \in Pieces |-> "left"]
    /\ outer' = [r \in B!Runs |-> "none"]
    /\ run' = [r \in B!Runs |-> "no"]
    /\ said' = [r \in B!Runs |-> ""]
    /\ stack' = [t \in B!Threads |-> <<>>]
    /\ watch' = [t \in B!Threads |-> "none"]
    /\ pc' = [t \in B!Threads |-> "idle"]
    /\ asks' = [t \in B!Threads |-> "none"]
    /\ around' = [t \in B!Threads |-> "none"]
    /\ told' = [p \in Pieces |-> ""]
    /\ heard' = [r \in B!Runs |-> ""]
    /\ round' = (round + 1) % 20

Next ==
    \/ Inside \/ Rest \/ Again
    \/ (\E p \in Pieces : Body(p) \/ Heard(p) \/ Size(p))
    \/ (\E r \in B!Runs : Said(r) \/ Stop(r))

OkIsWhole == B!OkIsWhole
OkIsSmall == B!OkIsSmall
TellsOwn == B!TellsOwn
RightBudget == B!RightBudget
NobodyLeft == B!NobodyLeft
=============================================================================
