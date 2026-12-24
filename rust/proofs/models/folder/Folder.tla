------------------------------- MODULE Folder -------------------------------
(***************************************************************************)
(* What becomes of a design between its sizes and the files in a folder:   *)
(* `Design::verify`, `Verified::export` and `export_anew`, `Order::read`   *)
(* and `followed_by`, and `Design::files_in`. How files get into the       *)
(* folder one by one is what the module `Save` is about. Here each move is *)
(* one step, and an export may be killed between two of them.              *)
(*                                                                         *)
(* A design is a list of parts with a size. The project file `3mf` lists   *)
(* the parts, and a slicer knows a part by its place in that list.         *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    Designs,      \* the designs that somebody switches between, by name
    MayKill,      \* whether exports are killed
    Crowded,      \* whether `spare` lies badly beside parts that keep their places
    Strict,       \* whether an exception that is about no answer is refused, as in `Exceptions::named`, or only told, as in `if_there`
    Fault         \* a mistake put into the steps, or "none"

(* What is in a design. `small` and `large` differ by a size, `spare` and `other` add a part at the same place, `turned` has the
   parts in another order, and `loose` has an answer that does not hold *)
PartsOf(d) ==
    CASE d \in {"small", "large", "loose"} -> <<"base", "lid">>
      [] d = "spare" -> <<"base", "lid", "spare">>
      [] d = "other" -> <<"base", "lid", "other">>
      [] d = "turned" -> <<"lid", "base">>
Parts == {"base", "lid", "spare", "other"}

(* The names of the answers that do not hold. One is there on every layout, and `plates` only where the parts lie as in the
   files from before *)
OpenOn(d, isFirst) ==
    CASE d = "loose" -> {"size:base"}
      [] d = "spare" -> IF isFirst \/ ~Crowded THEN {} ELSE {"plate-gap:lid+spare"}
      [] OTHER -> {}
Names == {"size:base", "plate-gap:lid+spare", "bed:lid"}
(* The names of all answers. A plate gap has one only where it is too small *)
AnswersOn(d, isFirst) == {"size:base", "bed:lid"} \cup OpenOn(d, isFirst)
(* The exceptions that somebody may give: none, one that is about something else, and the right ones *)
Exceptions == {{}, {"bed:lid"}, {"size:base"}, {"plate-gap:lid+spare"}}

(* The digest of a design. Exceptions and the layout are not in it *)
Digest(d) == IF Fault = "digest misses" /\ d = "large" THEN "small" ELSE d
NoList == <<>>
Lists == {NoList} \cup {PartsOf(d) : d \in Designs}

(* The kinds of files, in the order they go into the folder. The order of parts guards the project file, and the report lists
   all other files *)
Moves == IF Fault = "order last" THEN <<"3mf", "parts", "order", "report">> ELSE <<"order", "3mf", "parts", "report">>
VARIABLES
    design,    \* the design that somebody has now
    excepts,   \* the exceptions that they give
    verified,  \* the design in the hand that may be exported, with its exceptions, or "none"
    file,      \* what each kind of file has: <<design, layout>>
    lists,     \* the parts in the order of the 3MF file
    remembers, \* the parts in part-order.json
    report,    \* what report.json says: the open answers and the exceptions
    listed,    \* whether the hidden list knows files of an export
    marked,    \* whether it says that an export that lays the folder out anew is not through
    doing,     \* the export: "no", or the step that comes next
    plan,      \* what it writes
    loaded,    \* the place of each part in some project file since the folder was laid out anew
    said       \* what the last command said

Kinds == {"3mf", "parts", "report", "order"}
None == "none"
(* The layout of a first export, or one that keeps to the files from before *)
Layouts == {"first", "later"}
NoFile == <<None, "first">>
Contents == {NoFile} \cup (Designs \X Layouts)
NoPlan == [file |-> NoFile, order |-> NoList, open |-> {}, excepts |-> {}, anew |-> FALSE]

vars == <<design, excepts, verified, file, lists, remembers, report, listed, marked, doing, plan, loaded, said>>

TypeOK ==
    /\ design \in Designs
    /\ excepts \in Exceptions
    /\ verified \in {None} \cup Designs
    /\ file \in [Kinds -> Contents]
    /\ lists \in Lists
    /\ remembers \in Lists
    /\ report \in [open : SUBSET Names, excepts : Exceptions]
    /\ listed \in BOOLEAN
    /\ marked \in BOOLEAN
    /\ doing \in 0..6
    /\ plan \in [file : Contents, order : Lists, open : SUBSET Names, excepts : Exceptions, anew : BOOLEAN]
    /\ loaded \in [1..3 -> SUBSET Parts]
    /\ said \in {"", "done", "refused", "order changed", "not verified", "stale", "same", "cannot tell", "nothing", "killed", "killed anew"}

Init ==
    /\ design \in Designs
    /\ excepts = {}
    /\ verified = None
    /\ file = [k \in Kinds |-> NoFile]
    /\ lists = NoList
    /\ remembers = NoList
    /\ report = [open |-> {}, excepts |-> {}]
    /\ listed = FALSE
    /\ marked = FALSE
    /\ doing = 0
    /\ plan = NoPlan
    /\ loaded = [i \in 1..3 |-> {}]
    /\ said = ""

folder == <<file, lists, remembers, report, listed, marked, loaded>>

(* Somebody changes the design or the exceptions. What was verified before is another value, and nobody can change it *)
Change ==
    /\ doing = 0
    /\ \E d \in Designs, e \in Exceptions : (d # design \/ e # excepts) /\ design' = d /\ excepts' = e
    /\ verified' = IF Fault = "keeps verdict" THEN verified ELSE None
    /\ said' = ""
    /\ UNCHANGED <<folder, doing, plan>>

(* `Design::verify`, which knows the first layout alone *)
Open(d, isFirst, e) == OpenOn(d, isFirst) \ (IF Fault = "covers all" /\ e # {} THEN Names ELSE e)
Verify ==
    /\ doing = 0
    /\ verified = None
    /\ IF Open(design, TRUE, excepts) = {} /\ (Strict /\ Fault # "takes any name" => excepts \subseteq AnswersOn(design, TRUE))
       THEN verified' = design /\ said' = ""
       ELSE verified' = None /\ said' = "refused"
    /\ UNCHANGED <<design, excepts, folder, doing, plan>>

-----------------------------------------------------------------------------
IsPrefix(a, b) == Len(a) <= Len(b) /\ \A i \in 1..Len(a) : a[i] = b[i]
Agree(a, b) == \A i \in 1..(IF Len(a) < Len(b) THEN Len(a) ELSE Len(b)) : a[i] = b[i]
Longer(a, b) == IF Len(a) >= Len(b) THEN a ELSE b

(* `export_as` up to the moves: what is read, laid out, judged once more and made in memory *)
Prepare(isAnew) ==
    /\ doing = 0
    /\ verified # None
    /\ LET now == PartsOf(verified)
           before == IF isAnew THEN NoList ELSE IF file["order"] # NoFile THEN remembers ELSE lists
           (* the places in part-order.json are those of the same design, or of another one that this one keeps to *)
           layout == IF before = NoList THEN "first" ELSE IF file["order"][1] = verified THEN file["order"][2] ELSE "later"
           isFirst == layout = "first"
           open == OpenOn(verified, isFirst)
       IN IF before # NoList /\ Fault # "layout unjudged" /\ Open(verified, isFirst, excepts) # {}
          THEN said' = "not verified" /\ UNCHANGED <<doing, plan, loaded>>
          ELSE IF (~Agree(before, now) /\ Fault # "any order") \/ (marked /\ ~isAnew)
          THEN said' = "order changed" /\ UNCHANGED <<doing, plan, loaded>>
          ELSE /\ plan' = [file |-> <<verified, layout>>,
                           order |-> IF Fault = "forgets parts" THEN now ELSE Longer(now, before),
                           open |-> IF Fault = "old report" THEN OpenOn(verified, TRUE) ELSE open,
                           excepts |-> excepts, anew |-> isAnew]
               /\ doing' = 1
               (* `export_anew` is for a folder whose files no project uses, so what a slicer knew is over *)
               /\ loaded' = IF isAnew THEN [i \in 1..3 |-> {}] ELSE loaded
               /\ said' = ""
    /\ UNCHANGED <<design, excepts, verified, file, lists, remembers, report, listed, marked>>
Export == Prepare(FALSE)
ExportAnew == Prepare(TRUE)

(* The hidden list comes before all files. An export that lays a folder out anew leaves its mark in it *)
List ==
    /\ doing = 1
    /\ doing' = 2
    /\ listed' = TRUE
    /\ marked' = (plan.anew /\ listed /\ Fault # "no mark")
    /\ UNCHANGED <<design, excepts, verified, file, lists, remembers, report, plan, loaded, said>>
(* One file goes into its place. A file that has the right contents already is not touched, which looks the same *)
Move ==
    /\ doing \in 2..5
    /\ LET kind == Moves[doing - 1] IN
       /\ file' = [file EXCEPT ![kind] = IF Fault = "old parts stay" /\ kind = "parts" /\ @ # NoFile THEN @ ELSE plan.file]
       /\ IF kind = "3mf"
          THEN /\ lists' = PartsOf(plan.file[1])
               /\ loaded' = [i \in 1..3 |->
                    loaded[i] \cup (IF i <= Len(PartsOf(plan.file[1])) THEN {PartsOf(plan.file[1])[i]} ELSE {})]
          ELSE UNCHANGED <<lists, loaded>>
       /\ remembers' = IF kind = "order" THEN plan.order ELSE remembers
       /\ report' = IF kind = "report" THEN [open |-> plan.open, excepts |-> plan.excepts] ELSE report
    /\ doing' = doing + 1
    /\ UNCHANGED <<design, excepts, verified, listed, marked, plan, said>>
Finish ==
    /\ doing = 6
    /\ doing' = 0
    /\ plan' = NoPlan
    /\ marked' = FALSE
    /\ said' = "done"
    /\ UNCHANGED <<design, excepts, verified, file, lists, remembers, report, listed, loaded>>
Kill ==
    /\ MayKill
    /\ doing \in 1..6
    /\ doing' = 0
    /\ plan' = NoPlan
    /\ said' = IF plan.anew THEN "killed anew" ELSE "killed"
    /\ UNCHANGED <<design, excepts, verified, folder>>

(* `files_in` says whether the files in the folder are of the design. Without a report, which is the last file, nobody can tell *)
IsEmptyFolder == \A k \in Kinds : file[k] = NoFile
Differs(d) ==
    \/ Fault = "layout counts" /\ file["report"][2] = "later"
    \/ Digest(file["report"][1]) # Digest(d)
    \/ (Fault # "digest alone" /\ \E k \in Kinds : file[k] # file["report"])
Check ==
    /\ doing = 0
    /\ said' = IF IsEmptyFolder /\ ~marked THEN "nothing" ELSE IF Fault # "digest alone" /\ (marked \/ file["report"] = NoFile) THEN "cannot tell" ELSE IF Differs(design) THEN "stale" ELSE "same"
    /\ UNCHANGED <<design, excepts, verified, folder, doing, plan>>

Next == Change \/ Verify \/ Export \/ ExportAnew \/ List \/ Move \/ Finish \/ Kill \/ Check

-----------------------------------------------------------------------------
IsWhole == \A k \in Kinds : file[k] = file["3mf"]

(* What goes into a folder is the design that was verified last, and never one that changed since *)
OnlyVerified == doing # 0 => plan.file[1] = verified /\ plan.file[1] = design

(* The files of an export that said that it is done are all of one design *)
DoneIsWhole == said = "done" => IsWhole /\ file["3mf"][1] = design

(* A folder that a command does not call stale has only files of this design *)
SameIsSame == said = "same" => \A k \in Kinds : IsWhole /\ file[k][1] = design

(* and it does not call the files of a finished export of this design stale *)
StaleIsStale == said = "stale" => ~IsWhole \/ file["3mf"][1] # design

(* The report has every answer that does not hold on the layout beside it, and an exception for each of them by its name *)
ReportFits == said \in {"done", "same"} =>
    /\ report.open = OpenOn(file["3mf"][1], file["3mf"][2] = "first")
    /\ report.open \subseteq report.excepts

(* A strict exception is always about an answer, so no slip in a name goes on unseen *)
NamedIsKnown == Strict /\ verified # None => excepts \subseteq AnswersOn(verified, TRUE)

(* No file holds a design with an open answer that nobody excepted by name *)
OnlyExcepted == doing # 0 => OpenOn(plan.file[1], plan.file[2] = "first") \subseteq plan.excepts

(* The place of a part in the project files of a folder is never that of another part, until it is laid out anew *)
PlaceStays == \A i \in 1..3 : Cardinality(loaded[i]) <= 1

(* After a kill the same export is not refused, or it was one that lays everything out anew, which never is, and then a mark
   that keeps the others out is there unless nothing has changed *)
AgainWorks == said = "killed" => Agree(IF file["order"] # NoFile THEN remembers ELSE lists, PartsOf(design))

-----------------------------------------------------------------------------
(* Files of two designs under one order of parts are only where another export anew is all that is taken *)
KnowsParts == LET now == lists IN marked \/ (Len(now) <= Len(remembers) /\ \A i \in 1..Len(now) : now[i] = remembers[i])

(* What can happen *)
NeverCannotTell == said # "cannot tell"
NeverMarked == ~(doing = 0 /\ marked)
NeverStaleAfterKill == ~(said = "stale" /\ ~IsWhole)
NeverSame == said # "same"
NeverOrderChanged == said # "order changed"
NeverNotVerified == said # "not verified"
NeverExcepted == ~(said = "done" /\ report.open # {})
NeverAnewOrder == ~(said = "done" /\ file["3mf"][1] = "turned" /\ remembers = <<"lid", "base">>)
NeverRemembersMore == Len(remembers) <= Len(lists) \/ said # "done"
=============================================================================
