------------------------------- MODULE Replace -------------------------------
(***************************************************************************)
(* `fmt` of the command puts a text in the place of a model file, as       *)
(* `file::replace` does: a file beside it that only this program knows,    *)
(* its text, and one move. Several of them run at once, each may be killed *)
(* after any step, and a person saves the same file meanwhile.             *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS
    Runs,      \* programs that format the file
    Saves,     \* how often a person saves
    Fault      \* a mistake put into the steps, or "none"

(* A text is a version of the person, formatted or not. While a program writes, a file can be half *)
Text == [version : 0..Saves, isTidy : BOOLEAN, isWhole : BOOLEAN]
Nothing == [version |-> 0, isTidy |-> FALSE, isWhole |-> FALSE]

VARIABLES
    file,    \* the model file
    beside,  \* the file beside it of each program, by the name that it has
    isThere, \* whether that one is there
    has,     \* what each program has read
    pc,      \* its step
    count,   \* how often the person has saved
    isLost   \* whether a version of the person is gone that they did not replace themselves
vars == <<file, beside, isThere, has, pc, count, isLost>>

Names == Runs \cup {"shared"}
NameOf(r) == IF Fault = "one name" THEN "shared" ELSE r
TypeOK ==
    /\ file \in Text
    /\ beside \in [Names -> Text]
    /\ isThere \in [Names -> BOOLEAN]
    /\ has \in [Runs -> Text]
    /\ pc \in [Runs -> {"read", "make", "fill", "end", "move", "done", "failed", "killed"}]
    /\ count \in 0..Saves
    /\ isLost \in BOOLEAN
Init ==
    /\ file = [version |-> 0, isTidy |-> FALSE, isWhole |-> TRUE]
    /\ beside = [n \in Names |-> Nothing]
    /\ isThere = [n \in Names |-> FALSE]
    /\ has = [r \in Runs |-> Nothing]
    /\ pc = [r \in Runs |-> "read"]
    /\ count = 0
    /\ isLost = FALSE

Go(r, step) == pc' = [pc EXCEPT ![r] = step]
Tidy(text, isWhole) == [version |-> text.version, isTidy |-> TRUE, isWhole |-> isWhole]

(* A text that is tidy already is left alone *)
Read(r) ==
    /\ pc[r] = "read"
    /\ has' = [has EXCEPT ![r] = file]
    /\ Go(r, IF file.isTidy /\ file.isWhole THEN "done" ELSE "make")
    /\ UNCHANGED <<file, beside, isThere, count, isLost>>
Make(r) ==
    /\ pc[r] = "make"
    /\ isThere' = [isThere EXCEPT ![NameOf(r)] = TRUE]
    /\ beside' = [beside EXCEPT ![NameOf(r)] = Nothing]
    /\ Go(r, "fill")
    /\ UNCHANGED <<file, has, count, isLost>>
Fill(r) ==
    /\ pc[r] \in {"fill", "end"}
    /\ LET text == Tidy(has[r], pc[r] = "end") IN
       IF Fault = "in place" THEN file' = text /\ UNCHANGED beside
       ELSE beside' = [beside EXCEPT ![NameOf(r)] = text] /\ UNCHANGED file
    /\ Go(r, IF pc[r] = "fill" THEN "end" ELSE "move")
    /\ UNCHANGED <<isThere, has, count, isLost>>
Move(r) ==
    /\ pc[r] = "move"
    /\ IF Fault = "in place" \/ ~isThere[NameOf(r)] THEN UNCHANGED <<file, isLost>>
       ELSE /\ file' = beside[NameOf(r)]
            /\ isLost' = (isLost \/ beside[NameOf(r)].version # count)
    /\ isThere' = [isThere EXCEPT ![NameOf(r)] = FALSE]
    /\ Go(r, "done")
    /\ UNCHANGED <<beside, has, count>>
(* The disk refuses a step. The file beside goes away with `Beside`, and the model file stays as it was *)
Fail(r) ==
    /\ pc[r] \in {"make", "fill", "end", "move"}
    /\ Fault # "in place"
    /\ isThere' = [isThere EXCEPT ![NameOf(r)] = Fault = "leaves it" /\ @]
    /\ Go(r, "failed")
    /\ UNCHANGED <<file, beside, has, count, isLost>>
Kill(r) ==
    /\ pc[r] \notin {"done", "failed", "killed"}
    /\ Go(r, "killed")
    /\ UNCHANGED <<file, beside, isThere, has, count, isLost>>
Save ==
    /\ count < Saves
    /\ count' = count + 1
    /\ file' = [version |-> count + 1, isTidy |-> FALSE, isWhole |-> TRUE]
    /\ UNCHANGED <<beside, isThere, has, pc, isLost>>
Next == Save \/ \E r \in Runs : Read(r) \/ Make(r) \/ Fill(r) \/ Move(r) \/ Fail(r) \/ Kill(r)

(* Whoever reads the file finds a whole text, also after a kill *)
Whole == file.isWhole
(* A program that was not killed takes its other file away *)
Clean == \A r \in Runs : pc[r] \in {"done", "failed"} => ~isThere[r]
(* What a person saved is there until they save again. This is not so while a program formats *)
KeepsWork == ~isLost

NeverTidy == ~(file.isTidy /\ \A r \in Runs : pc[r] = "done")
NeverLeft == ~(\E r \in Runs : pc[r] = "killed" /\ isThere[r])
=============================================================================
