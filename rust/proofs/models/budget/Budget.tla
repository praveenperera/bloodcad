------------------------------- MODULE Budget -------------------------------
(***************************************************************************)
(* Work within a budget on several threads: `Budget::run`, `Watch`,        *)
(* `SharedBudget`, and `map_all` and `in_parallel` of the kernel.          *)
(*                                                                         *)
(* Two callers that know nothing of each other share the same threads. The *)
(* first one works in the budget `a`, and one of its pieces starts a run   *)
(* with a budget `c` of its own inside. The second one works in `b`. A     *)
(* thread that waits for the pieces of its run takes on any piece that is  *)
(* left, also of the other caller, as the threads of rayon do.             *)
(*                                                                         *)
(* A question goes to the budget around the one of the thread first, and   *)
(* has two steps at each: what was reached before, and then the flag and   *)
(* the clock. Each remembers its own limit, and the inner one answers.     *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    Workers,   \* threads that only take pieces
    Kinds,     \* the limits that can be reached: "time", "stopped", "triangles"
    Pieces,    \* some of a1, a2, b1, b2, c1 and c2, named by their run
    CanUnset,  \* whether the flag to stop can be taken back
    First,     \* whether each piece asks before it begins, as in `map_all`, or not, as in `in_parallel`
    InPool,    \* whether the callers are threads of the pool, so that a waiting thread can take on a whole run of another caller
    Aside,     \* whether a thread puts its budget aside while it waits for its pieces
    Fault      \* a mistake put into the steps, or "none"

None == "none"
Runs == {"a", "b", "c"}
Outer(r) == IF r = "c" THEN "a" ELSE None
RunOf(p) == CASE p \in {"a1", "a2"} -> "a" [] p \in {"b1", "b2"} -> "b" [] OTHER -> "c"
PiecesOf(r) == {p \in Pieces : RunOf(p) = r}
Threads == {"first", "second"} \cup Workers
Caller(r) == IF r = "a" THEN "first" ELSE IF r = "b" THEN "second" ELSE None
Limits == {None, "time", "stopped", "triangles"}

VARIABLES
    reached,  \* what each budget remembers
    isOver,   \* whether its time is over
    isStop,   \* whether somebody asked to stop
    given,    \* every limit that a budget really came to
    piece,    \* "left", "on", "whole", "cut" by a refusal, or "never" begun because of one
    outer,    \* the budget around each one, which is that of the thread when its run begins
    run,      \* "no", "on", "ask" for the last look, or "said"
    said,     \* what a run gives: "ok", a limit, or "" before that
    stack,    \* what each thread is in the middle of, the last one on top
    watch,    \* the budget of each thread
    pc,       \* the step of each thread
    asks,     \* the budget that the question of a thread is at
    around    \* what the budget around that one has said to this question

vars == <<reached, isOver, isStop, given, piece, outer, run, said, stack, watch, pc, asks, around>>
world == <<isOver, isStop>>

(* A frame of the stack: a run or a piece, and the budget that the thread had before *)
Frame == [name : Runs \cup Pieces, before : {None} \cup Runs]
Steps == {"idle", "work", "size", "end", "wait", "asked first", "asked work", "asked last", "clock first", "clock work", "clock last"}

TypeOK ==
    /\ reached \in [Runs -> Limits]
    /\ isOver \in [Runs -> BOOLEAN]
    /\ isStop \in [Runs -> BOOLEAN]
    /\ given \in [Runs -> SUBSET Limits]
    /\ piece \in [Pieces -> {"left", "on", "whole", "cut", "never"}]
    /\ outer \in [Runs -> {None} \cup Runs]
    /\ run \in [Runs -> {"no", "on", "ask", "said"}]
    /\ said \in [Runs -> {"", "ok"} \cup Limits]
    /\ \A t \in Threads : Len(stack[t]) <= 6 /\ \A i \in 1..Len(stack[t]) : stack[t][i] \in Frame
    /\ watch \in [Threads -> {None} \cup Runs]
    /\ pc \in [Threads -> Steps]
    /\ asks \in [Threads -> {None} \cup Runs]
    /\ around \in [Threads -> Limits]

Init ==
    /\ reached = [r \in Runs |-> None]
    /\ isOver = [r \in Runs |-> FALSE]
    /\ isStop = [r \in Runs |-> FALSE]
    /\ given = [r \in Runs |-> {}]
    /\ piece = [p \in Pieces |-> "left"]
    /\ outer = [r \in Runs |-> None]
    /\ run = [r \in Runs |-> "no"]
    /\ said = [r \in Runs |-> ""]
    /\ stack = [t \in Threads |-> <<>>]
    /\ watch = [t \in Threads |-> None]
    /\ pc = [t \in Threads |-> "idle"]
    /\ asks = [t \in Threads |-> None]
    /\ around = [t \in Threads |-> None]

Top(t) == stack[t][Len(stack[t])]
Below(t) == SubSeq(stack[t], 1, Len(stack[t]) - 1)
Ended(p) == piece[p] \in {"whole", "cut", "never"}
Goto(t, step) == pc' = [pc EXCEPT ![t] = step]

-----------------------------------------------------------------------------
(* The world: time passes, and somebody asks to stop, or takes that back *)
TimeIsOver(r) ==
    /\ "time" \in Kinds
    /\ run[r] # "said"
    /\ ~isOver[r]
    /\ isOver' = [isOver EXCEPT ![r] = TRUE]
    /\ given' = [given EXCEPT ![r] = @ \cup {"time"}]
    /\ UNCHANGED <<reached, isStop, piece, outer, run, said, stack, watch, pc, asks, around>>
Stop(r) ==
    /\ "stopped" \in Kinds
    /\ run[r] # "said"
    /\ isStop[r] => CanUnset
    /\ ~isStop[r] => "stopped" \notin given[r]
    /\ isStop' = [isStop EXCEPT ![r] = ~@]
    /\ given' = [given EXCEPT ![r] = @ \cup {"stopped"}]
    /\ UNCHANGED <<reached, isOver, piece, outer, run, said, stack, watch, pc, asks, around>>

-----------------------------------------------------------------------------
(* `Budget::run`: a new budget inside of the one of this thread *)
Enter(t, r) ==
    /\ run[r] = "no"
    /\ run' = [run EXCEPT ![r] = "on"]
    /\ outer' = [outer EXCEPT ![r] = watch[t]]
    /\ stack' = [stack EXCEPT ![t] = Append(@, [name |-> r, before |-> watch[t]])]
    /\ watch' = [watch EXCEPT ![t] = IF Aside THEN None ELSE r]
    /\ Goto(t, "wait")
    /\ UNCHANGED <<reached, world, given, piece, said, asks, around>>
Start(t) ==
    \E r \in {"a", "b"} :
        /\ IF InPool THEN pc[t] \in {"idle", "wait"} ELSE pc[t] = "idle" /\ t = Caller(r)
        /\ Enter(t, r)
Nested(t) == pc[t] = "work" /\ Top(t).name = "a1" /\ Enter(t, "c")

(* Where a question to this budget begins, which is the one around it *)
Begin(r) == IF r = None \/ Fault = "own only" THEN r ELSE IF outer[r] = None THEN r ELSE outer[r]

(* A thread without work, or one that waits for its own pieces, takes any piece that is left. A caller that has not begun is no
   thread of the pool *)
Take(t, p) ==
    /\ ((pc[t] = "wait" /\ Fault # "no help") \/ (pc[t] = "idle" /\ t \in Workers))
    /\ piece[p] = "left"
    /\ run[RunOf(p)] = "on"
    /\ piece' = [piece EXCEPT ![p] = "on"]
    /\ stack' = [stack EXCEPT ![t] = Append(@, [name |-> p, before |-> watch[t]])]
    /\ watch' = [watch EXCEPT ![t] = IF Fault = "not lent" THEN @ ELSE RunOf(p)]
    /\ asks' = [asks EXCEPT ![t] = IF First THEN Begin(watch'[t]) ELSE None]
    /\ Goto(t, IF First THEN "asked first" ELSE "work")
    /\ UNCHANGED <<reached, world, given, outer, run, said, around>>

(* A question to the budget of the thread. Without one there is no limit *)
AnswerTo(t, limit) ==
    LET name == Top(t).name
        why == pc[t]
    IN CASE why \in {"asked first", "clock first"} ->
              /\ piece' = IF limit = None THEN piece ELSE [piece EXCEPT ![name] = "never"]
              /\ Goto(t, IF limit = None THEN "work" ELSE "end")
              /\ UNCHANGED <<run, said, stack>>
         [] why \in {"asked work", "clock work"} ->
              (* the work is refused. What it does then is its own affair *)
              /\ piece' = IF limit = None THEN piece ELSE [piece EXCEPT ![name] = "cut"]
              /\ Goto(t, "size")
              /\ UNCHANGED <<run, said, stack>>
         [] OTHER ->
              /\ said' = [said EXCEPT ![name] = IF limit = None THEN "ok" ELSE limit]
              /\ run' = [run EXCEPT ![name] = "said"]
              /\ stack' = [stack EXCEPT ![t] = Below(t)]
              /\ Goto(t, IF Len(stack[t]) = 1 THEN "idle" ELSE IF name = "c" THEN "size" ELSE "wait")
              /\ UNCHANGED piece

(* The budget that a thread wants to know about: that of its work, or of the run that is about to end *)
Wanted(t) == IF pc[t] \in {"asked last", "clock last"} THEN Top(t).name ELSE watch[t]
(* What the asked budget itself says. One around the wanted one says it first, and only counts when that has no limit of its own *)
Tells(t, limit) ==
    LET back == CASE pc[t] \in {"asked first", "clock first"} -> "asked first"
                  [] pc[t] \in {"asked work", "clock work"} -> "asked work"
                  [] OTHER -> "asked last"
    IN IF asks[t] # Wanted(t)
       THEN /\ asks' = [asks EXCEPT ![t] = Wanted(t)]
            /\ around' = [around EXCEPT ![t] = limit]
            /\ Goto(t, back)
            /\ UNCHANGED <<piece, run, said, stack>>
       ELSE /\ AnswerTo(t, IF limit = None THEN around[t] ELSE limit)
            /\ asks' = [asks EXCEPT ![t] = None]
            /\ around' = [around EXCEPT ![t] = None]
Reached(t) ==
    /\ pc[t] \in {"asked first", "asked work", "asked last"}
    /\ LET r == asks[t]
           next == [first |-> "clock first", work |-> "clock work", last |-> "clock last"]
           kind == CASE pc[t] = "asked first" -> "first" [] pc[t] = "asked work" -> "work" [] OTHER -> "last"
       IN IF r = None THEN AnswerTo(t, None) /\ UNCHANGED <<asks, around>>
          ELSE IF reached[r] # None THEN Tells(t, reached[r])
          ELSE Goto(t, next[kind]) /\ UNCHANGED <<piece, run, said, stack, asks, around>>
    /\ UNCHANGED <<reached, world, given, outer, watch>>

(* The first limit stays, also when another thread was faster since the first half of the question *)
Remember(all, limit) ==
    reached' = [r \in Runs |-> IF r \in all /\ reached[r] = None /\ Fault # "forgets" THEN limit ELSE reached[r]]
Clock(t) ==
    /\ pc[t] \in {"clock first", "clock work", "clock last"}
    /\ LET r == asks[t]
           own == IF isStop[r] THEN "stopped" ELSE IF isOver[r] THEN "time" ELSE None
       IN IF own = None THEN Tells(t, None) /\ UNCHANGED reached
          ELSE /\ Remember({r}, own)
               /\ Tells(t, IF Fault = "forgets" \/ reached[r] = None THEN own ELSE reached[r])
    /\ UNCHANGED <<world, given, outer, watch>>

(* A piece asks while it works *)
Work(t) ==
    /\ pc[t] = "work"
    /\ Top(t).name # "a1"
    /\ asks' = [asks EXCEPT ![t] = Begin(watch[t])]
    /\ Goto(t, "asked work")
    /\ UNCHANGED <<reached, world, given, piece, outer, run, said, stack, watch, around>>

(* `check_triangles`: a solid that is within all limits, or too large for the budget of this piece, the one around it, or both.
   Each of them hears of it *)
Chain(r) == IF r = None THEN {} ELSE {r} \cup (IF outer[r] = None THEN {} ELSE {outer[r]})
Own(r) == {r} \cup (IF Outer(r) = None THEN {} ELSE {Outer(r)})
Size(t) ==
    /\ pc[t] = "size"
    /\ LET name == Top(t).name
           own == Own(RunOf(name))
           asked == IF Fault = "own only" THEN {watch[t]} \ {None} ELSE Chain(watch[t])
           hear(over) == IF Fault = "only inner hears" /\ watch[t] \in over THEN {watch[t]} ELSE over \cap asked
       IN \E over \in SUBSET (IF "triangles" \in Kinds /\ piece[name] = "on" THEN own \cup asked ELSE {}) :
          /\ given' = [r \in Runs |-> IF r \in over \cap own THEN given[r] \cup {"triangles"} ELSE given[r]]
          /\ Remember(hear(over), "triangles")
          /\ piece' = IF piece[name] # "on" THEN piece ELSE [piece EXCEPT ![name] = IF over = {} THEN "whole" ELSE "cut"]
    /\ Goto(t, "end")
    /\ UNCHANGED <<world, outer, run, said, stack, watch, asks, around>>

(* The budget from before comes back *)
End(t) ==
    /\ pc[t] = "end"
    /\ watch' = [watch EXCEPT ![t] = IF Fault = "not back" THEN @ ELSE Top(t).before]
    /\ stack' = [stack EXCEPT ![t] = Below(t)]
    /\ Goto(t, IF Len(stack[t]) = 1 THEN "idle" ELSE "wait")
    /\ UNCHANGED <<reached, world, given, piece, outer, run, said, asks, around>>

(* All pieces have ended, so the budget from before comes back, and then the run looks once more. Work that hides no refusal
   ends the same way, since the refusal is what it returns *)
Join(t) ==
    /\ pc[t] = "wait"
    /\ LET r == Top(t).name IN
       /\ Fault = "no wait" \/ \A p \in PiecesOf(r) : Ended(p)
       /\ watch' = [watch EXCEPT ![t] = Top(t).before]
       /\ IF Fault = "no last look"
          THEN /\ said' = [said EXCEPT ![r] = "ok"]
               /\ run' = [run EXCEPT ![r] = "said"]
               /\ stack' = [stack EXCEPT ![t] = Below(t)]
               /\ Goto(t, IF Len(stack[t]) = 1 THEN "idle" ELSE IF r = "c" THEN "size" ELSE "wait")
               /\ UNCHANGED asks
          ELSE /\ run' = [run EXCEPT ![r] = "ask"]
               /\ asks' = [asks EXCEPT ![t] = Begin(r)]
               /\ Goto(t, "asked last")
               /\ UNCHANGED <<said, stack>>
    /\ UNCHANGED <<reached, world, given, outer, piece, around>>

Go(t) ==
    \/ Start(t) \/ Nested(t) \/ (\E p \in Pieces : Take(t, p)) \/ Reached(t) \/ Clock(t)
    \/ Work(t) \/ Size(t) \/ End(t) \/ Join(t)
IsOver == run["a"] = "said" /\ run["b"] = "said"
Done == IsOver /\ UNCHANGED vars
Next == (\E t \in Threads : Go(t)) \/ (\E r \in Runs : TimeIsOver(r) \/ Stop(r)) \/ Done
Spec == Init /\ [][Next]_vars /\ \A t \in Threads : WF_vars(Go(t))

-----------------------------------------------------------------------------
(* A run that gives its answer has done all of its pieces in full, whatever the work did with a refusal *)
OkIsWhole == \A r \in Runs : said[r] = "ok" => \A p \in PiecesOf(r) : piece[p] = "whole"

(* and no solid in it was too large, for this budget or for the one of a run inside *)
OkIsSmall == \A r \in Runs : said[r] = "ok" => "triangles" \notin given[r]

(* The limit that a run tells is one that this budget or the one around it came to, and never one of the other caller *)
TellsOwn == \A r \in Runs : said[r] \in Limits => said[r] \in given[r] \/ (Outer(r) # None /\ said[r] \in given[Outer(r)])

(* A thread works in the budget of what it is doing, and has none when it does nothing *)
RightBudget ==
    \A t \in Threads :
        IF stack[t] = <<>> THEN watch[t] = None
        ELSE LET top == Top(t) IN
             IF top.name \in Pieces THEN watch[t] = RunOf(top.name)
             ELSE run[top.name] = "on" => watch[t] = IF Aside THEN None ELSE top.name

(* No run gives an answer while one of its pieces is still in work *)
NobodyLeft == \A r \in Runs : run[r] = "said" => \A p \in PiecesOf(r) : Ended(p)

(* Every run comes to an end *)
AllEnd == <>IsOver

-----------------------------------------------------------------------------
(* What can happen *)
NeverOk == ~(\A r \in Runs : said[r] = "ok")
NeverCut == \A p \in Pieces : piece[p] # "cut"
NeverNever == \A p \in Pieces : piece[p] # "never"
(* the run inside is refused, and the one around it goes on *)
NeverInnerOnly == ~(said["c"] = "time" /\ said["a"] = "ok")
(* a thread helps the other caller while it waits *)
NeverHelps == ~(\E i \in 1..Len(stack["first"]) : stack["first"][i].name \in {"b1", "b2"})
NeverLate == ~(said["a"] \in Limits /\ \A p \in PiecesOf("a") : piece[p] = "whole")
=============================================================================
