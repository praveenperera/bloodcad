-------------------------------- MODULE Save --------------------------------
(***************************************************************************)
(* `Lock::on` and `Lock::save` in crates/feruscad/src/print/save.rs, which *)
(* put the files of an export into a folder. Every action is one change of *)
(* the disk, or one look at it. Between any two of them an export may be   *)
(* killed, the disk may refuse, another export may go on, and a person may *)
(* save work of their own.                                                 *)
(*                                                                         *)
(* A file holds <<design, path that it was made for>>. In .print-staging a *)
(* new file has the number of its place in the list of the export, and the *)
(* copy of the old one has the same number.                                *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    Runs,        \* the exports, by name
    Last,        \* the one of them that starts when all others have ended, and that nothing disturbs
    Many,        \* whether the first design has three files, or two
    Pictures,    \* whether the third of them is a picture, which nothing needs: it stays out where it cannot be written
    DiskLocks,   \* whether the disk knows locks. `Lock::on` goes on without
    MayKill,     \* whether exports are killed
    MostFails,   \* how often the disk refuses a step
    Edits,       \* when a person works in the folder: "never", "between" exports, or "anytime"
    Fault        \* a mistake put into the steps, or "none"

(* What each export writes, in the order of its list. The first two disagree about the order and about one path. The last one
   writes the same files as the first, so it can find some that are already right. The first file of each list guards the others: it
   goes in first and back last, and stays new when another one does *)
DesignOf(r) == IF r = "r2" THEN "second" ELSE "first"
(* `Leftovers::Remove`, as `export_anew` asks for *)
Removes(r) == r \in {"r2", "fresh"}
(* The folder that they all write into, by the name that the lists of real steps give it *)
Folders == {"x"}
Here(r) == "x"

Paths == {"a", "b", "c"}
Places == 1..3
None == <<"none", "">>
Mine == <<"mine", "">>
Half == <<"half", "">>
Designs == {"old", "first", "second"}
Contents == {<<d, p>> : d \in Designs, p \in Paths} \cup {Mine}
Files == Contents \cup {None}
Copies == Files \cup {Half}
Records == [Paths -> SUBSET Contents]
NoRecord == [p \in Paths |-> {}]
NoFiles == [p \in Paths |-> None]
NoCopies == [i \in Places |-> None]
OldPaths == IF Pictures THEN Paths ELSE {"a", "b"}

VARIABLES
    disk,     \* the file at each path of the folder
    list,     \* what .print-files.json counts as written by an export at each path
    flag,     \* whether it says that an export which lays the folder out anew is not through
    cut,      \* whether such an export has changed files and is not through
    dir,      \* whether .print-staging is there
    mark,     \* whether its mark is there
    new, old, \* the new files in it, and the copies of those that they replace
    next,     \* the next list in it: "no", "half" while it is written, or "yes"
    text,     \* what the next list says once it is whole
    textFlag, \* and whether that says that such an export is not through
    held,     \* the folder of each export that has locked it
    pc,       \* the next step of each export, "killed" or "ended"
    turn,     \* the file of that step, by its place in the list
    seen,     \* the list that each export read
    sawFlag,  \* whether that said that an export is not through
    saw,      \* the files that each export found when it looked whose they are
    tries,    \* 2 while it writes everything once more without the picture, after the disk refused something
    left,     \* the paths that the first try says it changed
    first,    \* the files that it had found
    stuck,    \* old pictures that could not be removed and stay in the list
    mind,     \* what each export is going to say
    told,     \* what it said at its end, or "untrue" when that does not name exactly the files that it changed
    named,    \* the paths that it says are not as they were, after a failure
    changed,  \* whether it changed a file outside of the staging folder
    lost,     \* whether an export wrote over the work of a person
    fails     \* how often the disk refused

outside == <<disk, list, flag, cut>>
staging == <<dir, mark, new, old, next, text, textFlag>>
plans == <<seen, sawFlag, saw, tries, left, first, stuck>>
ends == <<told, mind, named>>
vars == <<outside, staging, held, pc, turn, plans, ends, changed, lost, fails>>

FilesOf(r) == IF r = "r2" THEN <<"b", "a">> ELSE IF tries[r] = 2 THEN <<"a", "b">> ELSE IF Many THEN <<"a", "b", "c">> ELSE <<"a", "c">>
IsPicture(p) == Pictures /\ p = "c"
HasPicture(r) == Pictures /\ DesignOf(r) = "first"

Steps == {"start", "lock", "read", "look", "clear", "make", "mark", "new-half", "new", "old-half", "old", "during-half", "during",
    "during-move", "move", "remove", "after-half", "after", "after-move", "back", "undo-half", "undo", "undo-move", "wipe", "killed", "ended"}
Words == {"", "done", "busy", "refused", "unchanged", "mixed", "unlisted", "not removed", "cut off", "untrue"}

TypeOK ==
    /\ disk \in [Folders -> [Paths -> Files]]
    /\ list \in [Folders -> Records]
    /\ dir \in [Folders -> BOOLEAN]
    /\ mark \in [Folders -> BOOLEAN]
    /\ new \in [Folders -> [Places -> Copies]]
    /\ old \in [Folders -> [Places -> Copies]]
    /\ next \in [Folders -> {"no", "half", "yes"}]
    /\ text \in [Folders -> Records]
    /\ held \in [Runs -> SUBSET Folders]
    /\ pc \in [Runs -> Steps]
    /\ turn \in [Runs -> 1..4]
    /\ flag \in [Folders -> BOOLEAN]
    /\ cut \in [Folders -> BOOLEAN]
    /\ textFlag \in [Folders -> BOOLEAN]
    /\ sawFlag \in [Runs -> [Folders -> BOOLEAN]]
    /\ seen \in [Runs -> [Folders -> Records]]
    /\ saw \in [Runs -> [Folders -> [Paths -> Files]]]
    /\ tries \in [Runs -> 1..2]
    /\ left \in [Runs -> SUBSET Paths]
    /\ first \in [Runs -> [Paths -> Files]]
    /\ stuck \in [Runs -> SUBSET Paths]
    /\ told \in [Runs -> Words]
    /\ mind \in [Runs -> Words]
    /\ named \in [Runs -> SUBSET Paths]
    /\ changed \in [Runs -> BOOLEAN]
    /\ lost \in BOOLEAN
    /\ fails \in 0..MostFails

(* The folders are empty, or an earlier export ended well *)
Init ==
    /\ \E some \in BOOLEAN :
        /\ disk = [f \in Folders |-> [p \in Paths |-> IF some /\ p \in OldPaths THEN <<"old", p>> ELSE None]]
        /\ list = [f \in Folders |-> [p \in Paths |-> IF some /\ p \in OldPaths THEN {<<"old", p>>} ELSE {}]]
    /\ dir = [f \in Folders |-> FALSE]
    /\ mark = [f \in Folders |-> FALSE]
    /\ flag = [f \in Folders |-> FALSE]
    /\ textFlag = [f \in Folders |-> FALSE]
    /\ cut = [f \in Folders |-> FALSE]
    /\ sawFlag = [r \in Runs |-> [f \in Folders |-> FALSE]]
    /\ new = [f \in Folders |-> NoCopies]
    /\ old = [f \in Folders |-> NoCopies]
    /\ next = [f \in Folders |-> "no"]
    /\ text = [f \in Folders |-> NoRecord]
    /\ held = [r \in Runs |-> {}]
    /\ pc = [r \in Runs |-> "start"]
    /\ turn = [r \in Runs |-> 1]
    /\ seen = [r \in Runs |-> [f \in Folders |-> NoRecord]]
    /\ saw = [r \in Runs |-> [f \in Folders |-> NoFiles]]
    /\ tries = [r \in Runs |-> 1]
    /\ left = [r \in Runs |-> {}]
    /\ first = [r \in Runs |-> NoFiles]
    /\ stuck = [r \in Runs |-> {}]
    /\ told = [r \in Runs |-> ""]
    /\ mind = [r \in Runs |-> ""]
    /\ named = [r \in Runs |-> {}]
    /\ changed = [r \in Runs |-> FALSE]
    /\ lost = FALSE
    /\ fails = 0

Over == {"killed", "ended"}
PathOf(r) == FilesOf(r)[turn[r]]
Idle == \A r \in Runs : pc[r] \in Over \cup {"start"}

-----------------------------------------------------------------------------
(* What `Plan::new` makes of what it read *)

Count(r) == Len(FilesOf(r))
HasFile(r, p) == \E i \in 1..Count(r) : FilesOf(r)[i] = p
(* A picture that a person changed stays out alone *)
Skips(r, f, p) == Fault # "takes picture" /\ IsPicture(p) /\ saw[r][f][p] \notin {None, <<DesignOf(r), p>>} \cup seen[r][f][p]
IsNew(r, p) == saw[r][Here(r)][p] # <<DesignOf(r), p>> /\ ~Skips(r, Here(r), p)
(* The first file from a place on that gets new contents, or 4 *)
IsChange(r, i) == i <= Count(r) /\ IsNew(r, FilesOf(r)[i])
NextChange(r, from) ==
    IF from <= 1 /\ IsChange(r, 1) THEN 1 ELSE IF from <= 2 /\ IsChange(r, 2) THEN 2 ELSE IF from <= 3 /\ IsChange(r, 3) THEN 3 ELSE 4
WasThere(r) == saw[r][Here(r)][PathOf(r)] # None
GoesAway(r, f, p) == /\ ~HasFile(r, p)
                     /\ Removes(r)
                     /\ saw[r][f][p] \in seen[r][f][p]
During(r, f) == [p \in Paths |->
    IF HasFile(r, p) /\ ~Skips(r, f, p) THEN {<<DesignOf(r), p>>} \cup (IF saw[r][f][p] = None THEN {} ELSE {saw[r][f][p]}) ELSE seen[r][f][p]]
After(r, f) == [p \in Paths |->
    IF HasFile(r, p) /\ ~Skips(r, f, p) THEN {<<DesignOf(r), p>>}
    ELSE IF (GoesAway(r, f, p) /\ (p \notin stuck[r] \/ Fault = "forgets stuck")) \/ (Removes(r) /\ saw[r][f][p] = None) THEN {}
    ELSE seen[r][f][p]]
(* An export that lays out anew what others left marks the list until it is through *)
Marks(r) == Removes(r) /\ seen[r][Here(r)] # NoRecord
IsForeign(r, f, p) == /\ HasFile(r, p)
                      /\ ~IsPicture(p)
                      /\ disk[f][p] # None
                      /\ disk[f][p] # <<DesignOf(r), p>>
                      /\ disk[f][p] \notin seen[r][f][p]

(* `check_staging`. Copies without their mark are known by their names beside a list of files *)
IsEmpty(f) == /\ ~mark[f]
              /\ next[f] = "no"
              /\ \A i \in Places : new[f][i] = None /\ old[f][i] = None
IsOurs(f) == \/ ~dir[f]
             \/ mark[f]
             \/ IsEmpty(f)
             \/ next[f] = "no" /\ list[f] # NoRecord

-----------------------------------------------------------------------------
Go(r, step) == pc' = [pc EXCEPT ![r] = step]
(* A file that the first try created where nothing was and the second try removed is back as the export found it *)
Canceled(r) ==
    IF Fault = "keeps created removed" \/ tries[r] # 2 THEN {}
    ELSE {p \in left[r] \cap named[r] : first[r][p] = None /\ disk[Here(r)][p] = None}
(* What an error names: the changes of this try, and those of the one before *)
Names(r) == (named[r] \cup (IF Fault = "forgets first try" THEN {} ELSE left[r])) \ Canceled(r)
(* The files that are not as this export found them, whichever try it was. Those of a person are not its own *)
Found(r) == IF tries[r] = 2 THEN first[r] ELSE saw[r][Here(r)]
NotAsFound(r) == {p \in Paths : disk[Here(r)][p] \notin {Found(r)[p], Mine}}
(* The word at the end. That no file was changed can only be said when no try changed any *)
WordOf(r, word) ==
    IF word = "done" THEN word
    ELSE IF {p \in Names(r) : disk[Here(r)][p] # Mine} # NotAsFound(r) THEN "untrue"
    ELSE IF word = "unchanged" /\ Names(r) # {} THEN "mixed"
    ELSE word
(* The system lets go of all locks when the program or the export ends *)
End(r, step, word) ==
    /\ pc' = [pc EXCEPT ![r] = step]
    /\ told' = [told EXCEPT ![r] = word]
    /\ mind' = [mind EXCEPT ![r] = ""]
    /\ held' = [held EXCEPT ![r] = IF Fault \in {"keeps lock", "waits"} THEN @ ELSE {}]
    /\ seen' = [seen EXCEPT ![r] = [f \in Folders |-> NoRecord]]
    /\ saw' = [saw EXCEPT ![r] = [f \in Folders |-> NoFiles]]
    /\ turn' = [turn EXCEPT ![r] = 1]
    /\ sawFlag' = [sawFlag EXCEPT ![r] = [f \in Folders |-> FALSE]]
    /\ tries' = [tries EXCEPT ![r] = 1]
    /\ left' = [left EXCEPT ![r] = {}]
    /\ first' = [first EXCEPT ![r] = NoFiles]
    /\ stuck' = [stuck EXCEPT ![r] = {}]
(* `Unsaved::fault` *)
EndsBadly(r, word) == End(r, "ended", WordOf(r, word)) /\ named' = [named EXCEPT ![r] = Names(r)]
(* `Lock::save`: what the disk refused may be the picture, so all others get a second try from the first look on. It takes the changes
   of the first one along *)
Closes(r, word) ==
    IF word # "done" /\ HasPicture(r) /\ tries[r] = 1
    THEN /\ Go(r, "read")
         /\ mind' = [mind EXCEPT ![r] = ""]
         /\ named' = [named EXCEPT ![r] = {}]
         /\ seen' = [seen EXCEPT ![r] = [f \in Folders |-> NoRecord]]
         /\ saw' = [saw EXCEPT ![r] = [f \in Folders |-> NoFiles]]
         /\ sawFlag' = [sawFlag EXCEPT ![r] = [f \in Folders |-> FALSE]]
         /\ turn' = [turn EXCEPT ![r] = 1]
         /\ tries' = [tries EXCEPT ![r] = 2]
         /\ left' = [left EXCEPT ![r] = named[r]]
         /\ first' = [first EXCEPT ![r] = saw[r][Here(r)]]
         /\ stuck' = [stuck EXCEPT ![r] = {}]
         /\ UNCHANGED <<told, held>>
    ELSE IF word = "done" THEN End(r, "ended", word) /\ UNCHANGED named
    ELSE EndsBadly(r, word)
Say(r, word) == mind' = [mind EXCEPT ![r] = word] /\ UNCHANGED told

Start(r) ==
    /\ pc[r] = "start"
    /\ r = Last => \A s \in Runs \ {r} : pc[s] \in Over
    /\ Go(r, IF Fault = "lock late" THEN "read" ELSE "lock")
    /\ UNCHANGED <<outside, staging, held, turn, plans, ends, changed, lost, fails>>

(* `Lock::on` gives up when another export has the folder *)
Lock(r) ==
    /\ pc[r] = "lock"
    /\ Fault = "waits" => \A s \in Runs \ {r} : Here(r) \notin held[s]
    /\ IF DiskLocks /\ \E s \in Runs \ {r} : Here(r) \in held[s]
       THEN End(r, "ended", "busy")
       ELSE /\ held' = [held EXCEPT ![r] = @ \cup {Here(r)}]
            /\ Go(r, IF Fault = "lock late" THEN "clear" ELSE "read")
            /\ UNCHANGED <<turn, plans, told, mind>>
    /\ UNCHANGED <<outside, staging, named, changed, lost, fails>>

(* Before the first change there is nothing to name, unless this is the second try *)
EndsNow(r, word) == IF tries[r] = 2 THEN EndsBadly(r, word) ELSE End(r, "ended", word) /\ UNCHANGED named
(* `Plan::new`: `Record::read`, `check_staging`, and then `current` and `check_ours` for each file. All of it comes before the first
   change *)
Read(r) ==
    /\ pc[r] = "read"
    /\ IF ~IsOurs(Here(r))
       THEN EndsNow(r, "refused")
       ELSE IF flag[Here(r)] /\ ~Removes(r) /\ Fault # "mark ignored"
       THEN EndsNow(r, "cut off")
       ELSE /\ sawFlag' = [sawFlag EXCEPT ![r][Here(r)] = flag[Here(r)]]
            /\ seen' = [seen EXCEPT ![r][Here(r)] = list[Here(r)]]
            /\ Go(r, "look")
            /\ UNCHANGED <<held, turn, saw, tries, left, first, stuck, ends>>
    /\ UNCHANGED <<outside, staging, changed, lost, fails>>
Look(r) ==
    /\ pc[r] = "look"
    /\ LET f == Here(r)
       IN IF Fault \notin {"no question", "asks late"} /\ \E p \in Paths : IsForeign(r, f, p)
          THEN EndsNow(r, "refused")
          ELSE /\ saw' = [saw EXCEPT ![r][f] = disk[f]]
               /\ Go(r, IF Fault = "lock late" THEN "lock" ELSE "clear")
               /\ UNCHANGED <<held, turn, seen, sawFlag, tries, left, first, stuck, ends>>
    /\ UNCHANGED <<outside, staging, changed, lost, fails>>

-----------------------------------------------------------------------------
(* `remove_staging`, at the start for what a killed export left, and at the end. It takes one thing after the other in the order
   of the file system, then the mark, then the folder *)
HasCopies(f) == next[f] # "no" \/ \E i \in Places : new[f][i] # None \/ old[f][i] # None
TakeCopy(f) ==
    \/ /\ next[f] # "no"
       /\ next' = [next EXCEPT ![f] = "no"]
       /\ text' = [text EXCEPT ![f] = NoRecord]
       /\ textFlag' = [textFlag EXCEPT ![f] = FALSE]
       /\ UNCHANGED <<dir, mark, new, old>>
    \/ \E i \in Places :
        /\ new[f][i] # None
        /\ new' = [new EXCEPT ![f][i] = None]
        /\ UNCHANGED <<dir, mark, old, next, text, textFlag>>
    \/ \E i \in Places :
        /\ old[f][i] # None
        /\ old' = [old EXCEPT ![f][i] = None]
        /\ UNCHANGED <<dir, mark, new, next, text, textFlag>>
TakeMark(f) ==
    /\ mark[f]
    /\ HasCopies(f) => Fault = "mark first"
    /\ mark' = [mark EXCEPT ![f] = FALSE]
    /\ UNCHANGED <<dir, new, old, next, text, textFlag>>
TakeDir(f) ==
    /\ dir[f] /\ ~mark[f] /\ ~HasCopies(f)
    /\ dir' = [dir EXCEPT ![f] = FALSE]
    /\ UNCHANGED <<mark, new, old, next, text, textFlag>>
Take(f) == (TakeCopy(f) /\ (Fault = "mark first" => ~mark[f])) \/ TakeMark(f) \/ TakeDir(f)

Clear(r) ==
    /\ pc[r] = "clear"
    /\ dir[Here(r)]
    /\ Take(Here(r))
    /\ UNCHANGED <<outside, held, pc, turn, plans, ends, changed, lost, fails>>
Wipe(r) ==
    /\ pc[r] = "wipe"
    /\ dir[Here(r)]
    /\ Take(Here(r))
    /\ UNCHANGED <<outside, held, pc, turn, plans, ends, changed, lost, fails>>
Wiped(r) ==
    /\ pc[r] = "wipe"
    /\ ~dir[Here(r)]
    /\ Closes(r, mind[r])
    /\ UNCHANGED <<outside, staging, changed, lost, fails>>

(* `Plan::staged` *)
Make(r) ==
    /\ pc[r] = "clear"
    /\ ~dir[Here(r)]
    /\ dir' = [dir EXCEPT ![Here(r)] = TRUE]
    /\ Go(r, "mark")
    /\ UNCHANGED <<outside, mark, new, old, next, text, textFlag, held, turn, plans, ends, changed, lost, fails>>
(* The step after the copies of one file: those of the next one, or the list *)
ToChange(r, from) ==
    /\ turn' = [turn EXCEPT ![r] = IF NextChange(r, from) = 4 THEN 1 ELSE NextChange(r, from)]
    /\ Go(r, IF NextChange(r, from) # 4 THEN "new-half" ELSE IF Fault = "list late" THEN "move" ELSE "during-half")
Mark(r) ==
    /\ pc[r] = "mark"
    /\ mark' = [mark EXCEPT ![Here(r)] = TRUE]
    /\ ToChange(r, 1)
    /\ UNCHANGED <<outside, dir, new, old, next, text, textFlag, held, plans, ends, changed, lost, fails>>
NewHalf(r) ==
    /\ pc[r] = "new-half"
    /\ dir[Here(r)]
    /\ new' = [new EXCEPT ![Here(r)][turn[r]] = Half]
    /\ Go(r, "new")
    /\ UNCHANGED <<outside, dir, mark, old, next, text, textFlag, held, turn, plans, ends, changed, lost, fails>>
New(r) ==
    /\ pc[r] = "new"
    /\ dir[Here(r)]
    /\ new' = [new EXCEPT ![Here(r)][turn[r]] = <<DesignOf(r), PathOf(r)>>]
    /\ IF WasThere(r) THEN Go(r, "old-half") /\ UNCHANGED turn ELSE ToChange(r, turn[r] + 1)
    /\ UNCHANGED <<outside, dir, mark, old, next, text, textFlag, held, plans, ends, changed, lost, fails>>
OldHalf(r) ==
    /\ pc[r] = "old-half"
    /\ dir[Here(r)] /\ disk[Here(r)][PathOf(r)] # None
    /\ old' = [old EXCEPT ![Here(r)][turn[r]] = Half]
    /\ Go(r, "old")
    /\ UNCHANGED <<outside, dir, mark, new, next, text, textFlag, held, turn, plans, ends, changed, lost, fails>>
Old(r) ==
    /\ pc[r] = "old"
    /\ dir[Here(r)] /\ disk[Here(r)][PathOf(r)] # None
    /\ old' = [old EXCEPT ![Here(r)][turn[r]] = disk[Here(r)][PathOf(r)]]
    /\ ToChange(r, turn[r] + 1)
    /\ UNCHANGED <<outside, dir, mark, new, next, text, textFlag, held, plans, ends, changed, lost, fails>>

(* `Record::write`: written in the staging folder, and then moved over the old list. Before the moves it has the old and the
   new version of each file, after them only the new one, and after a failure it is the old list again *)
Writes(r, step, whole, record, isCut) ==
    /\ pc[r] = step
    /\ dir[Here(r)]
    /\ next' = [next EXCEPT ![Here(r)] = IF whole THEN "yes" ELSE "half"]
    /\ text' = [text EXCEPT ![Here(r)] = IF whole THEN record ELSE NoRecord]
    /\ textFlag' = [textFlag EXCEPT ![Here(r)] = whole /\ isCut]
    /\ UNCHANGED <<outside, dir, mark, new, old, held, turn, plans, ends, changed, lost, fails>>
Lists(r, step) ==
    /\ pc[r] = step
    /\ next[Here(r)] = "yes"
    /\ list' = [list EXCEPT ![Here(r)] = text[Here(r)]]
    /\ flag' = [flag EXCEPT ![Here(r)] = textFlag[Here(r)]]
    /\ textFlag' = [textFlag EXCEPT ![Here(r)] = FALSE]
    /\ next' = [next EXCEPT ![Here(r)] = "no"]
    /\ text' = [text EXCEPT ![Here(r)] = NoRecord]
    /\ UNCHANGED <<disk, dir, mark, new, old, held, plans, named, changed, lost, fails>>

DuringHalf(r) == Writes(r, "during-half", FALSE, NoRecord, FALSE) /\ Go(r, "during")
DuringWhole(r) == Writes(r, "during", TRUE, During(r, Here(r)), Marks(r) /\ Fault # "no mark") /\ Go(r, "during-move")
ToMove(r, from) ==
    /\ turn' = [turn EXCEPT ![r] = IF NextChange(r, from) = 4 THEN 1 ELSE NextChange(r, from)]
    /\ Go(r, IF NextChange(r, from) # 4 /\ (Fault = "stops early" => from = 1) THEN "move" ELSE "remove")
DuringMove(r) == Lists(r, "during-move") /\ ToMove(r, 1) /\ UNCHANGED <<told, mind, cut>>

(* `Plan::move_all` and the rest of `Plan::replace` *)
Move(r) ==
    /\ pc[r] = "move"
    /\ Fault = "asks late" => ~IsForeign(r, Here(r), PathOf(r))
    /\ LET f == Here(r) IN
       /\ new[f][turn[r]] # None
       /\ disk' = [disk EXCEPT ![f][PathOf(r)] = IF Fault = "wrong copy" /\ turn[r] < 3 /\ new[f][turn[r] + 1] # None THEN new[f][turn[r] + 1] ELSE new[f][turn[r]]]
       /\ new' = [new EXCEPT ![f][turn[r]] = None]
       /\ lost' = (lost \/ disk[f][PathOf(r)] = Mine)
       /\ changed' = [changed EXCEPT ![r] = TRUE]
       /\ cut' = [cut EXCEPT ![f] = @ \/ Marks(r)]
    /\ ToMove(r, turn[r] + 1)
    /\ UNCHANGED <<list, flag, dir, mark, old, next, text, textFlag, held, plans, ends, fails>>
(* A mistake: whose a file is comes up only when it is about to be replaced *)
AsksLate(r) ==
    /\ pc[r] = "move"
    /\ Fault = "asks late" /\ IsForeign(r, Here(r), PathOf(r))
    /\ End(r, "ended", "refused")
    /\ UNCHANGED <<outside, staging, named, changed, lost, fails>>
Remove(r) ==
    /\ pc[r] = "remove"
    /\ LET f == Here(r)
           gone == {p \in Paths : GoesAway(r, f, p) /\ disk[f][p] # None /\ p \notin stuck[r]}
       IN IF gone = {}
          THEN /\ Go(r, "after-half")
               /\ UNCHANGED <<disk, lost, changed, cut>>
          ELSE /\ \E p \in gone :
                   /\ disk' = [disk EXCEPT ![f][p] = None]
                   /\ lost' = (lost \/ disk[f][p] = Mine)
               /\ changed' = [changed EXCEPT ![r] = TRUE]
               /\ cut' = [cut EXCEPT ![f] = @ \/ Marks(r)]
               /\ UNCHANGED pc
    /\ UNCHANGED <<list, flag, staging, held, turn, plans, ends, fails>>
AfterHalf(r) == Writes(r, "after-half", FALSE, NoRecord, FALSE) /\ Go(r, "after")
AfterWhole(r) == Writes(r, "after", TRUE, After(r, Here(r)), FALSE) /\ Go(r, "after-move")
AfterMove(r) ==
    /\ Lists(r, "after-move")
    /\ cut' = [cut EXCEPT ![Here(r)] = FALSE]
    /\ Go(r, "wipe")
    /\ Say(r, "done")
    /\ UNCHANGED turn

-----------------------------------------------------------------------------
(* Failures. A step is refused by the disk, or because something it needs is not there any more *)

Needs(r) ==
    LET f == Here(r) IN
    CASE pc[r] \in {"new-half", "new", "during-half", "during", "after-half", "after", "undo-half", "undo"} -> dir[f]
      [] pc[r] \in {"old-half", "old"} -> dir[f] /\ disk[f][PathOf(r)] # None
      [] pc[r] \in {"during-move", "after-move", "undo-move"} -> next[f] = "yes"
      [] pc[r] = "move" -> new[f][turn[r]] # None
      [] pc[r] = "back" -> ~WasThere(r) \/ old[f][turn[r]] # None
      [] OTHER -> TRUE
(* The disk may refuse any step that changes it, but not to export `Last` *)
Refuses(r) == \/ ~Needs(r) /\ fails' = fails
              \/ Needs(r) /\ r # Last /\ fails < MostFails /\ fails' = fails + 1

(* While the copies are made, no file of the caller has changed. A failure in the first `remove_staging` ends at once *)
ClearFails(r) ==
    /\ pc[r] = "clear"
    /\ Refuses(r)
    /\ Closes(r, "unchanged")
    /\ UNCHANGED <<outside, staging, changed, lost>>
StageFails(r) ==
    /\ pc[r] \in {"mark", "new-half", "new", "old-half", "old", "during-half", "during", "during-move"}
    /\ Refuses(r)
    /\ Go(r, "wipe")
    /\ Say(r, "unchanged")
    /\ turn' = [turn EXCEPT ![r] = 1]
    /\ UNCHANGED <<outside, staging, held, plans, named, changed, lost>>
(* The way back goes from the last file that moved to the first, over those that cannot go back too. The first one guards the
   others and stays new when one of them does. The names are those of files that stay *)
PrevChange(r, from) ==
    IF from >= 3 /\ IsChange(r, 3) THEN 3 ELSE IF from >= 2 /\ IsChange(r, 2) THEN 2 ELSE IF from >= 1 /\ IsChange(r, 1) THEN 1 ELSE 0
ToBack(r, from, names) ==
    LET i == PrevChange(r, from)
        isOver == i = 0 \/ (i = 1 /\ names # {} /\ Fault # "guard goes back") \/ Fault = "no way back"
    IN IF ~isOver
       THEN /\ Go(r, "back")
            /\ turn' = [turn EXCEPT ![r] = i]
            /\ named' = [named EXCEPT ![r] = names]
            /\ UNCHANGED <<told, mind, cut>>
       ELSE IF names = {}
       THEN /\ Go(r, "undo-half")
            /\ cut' = [cut EXCEPT ![Here(r)] = sawFlag[r][Here(r)]]
            /\ UNCHANGED <<turn, told, mind, named>>
       ELSE /\ Go(r, "wipe")
            /\ named' = [named EXCEPT ![r] = IF Fault = "names one" THEN names ELSE names \cup (IF i = 1 THEN {FilesOf(r)[1]} ELSE {})]
            /\ Say(r, IF Fault = "hides mix" THEN "unchanged" ELSE "mixed")
            /\ UNCHANGED <<turn, cut>>
(* A file that cannot be moved: those before it go back *)
MoveFails(r) ==
    /\ pc[r] = "move"
    /\ Refuses(r)
    /\ ToBack(r, turn[r] - 1, {})
    /\ UNCHANGED <<disk, list, flag, staging, held, plans, changed, lost>>
Back(r) ==
    /\ pc[r] = "back"
    /\ Needs(r)
    /\ LET f == Here(r) IN
       IF WasThere(r)
       THEN /\ disk' = [disk EXCEPT ![f][PathOf(r)] = old[f][turn[r]]]
            /\ old' = [old EXCEPT ![f][turn[r]] = None]
       ELSE /\ disk' = [disk EXCEPT ![f][PathOf(r)] = None]
            /\ UNCHANGED old
    /\ ToBack(r, turn[r] - 1, named[r])
    /\ lost' = (lost \/ disk[Here(r)][PathOf(r)] = Mine)
    /\ UNCHANGED <<list, flag, dir, mark, new, next, text, textFlag, held, plans, changed, fails>>
BackFails(r) ==
    /\ pc[r] = "back"
    /\ Refuses(r)
    /\ ToBack(r, turn[r] - 1, named[r] \cup {PathOf(r)})
    /\ UNCHANGED <<disk, list, flag, staging, held, plans, changed, lost>>
UndoHalf(r) == Writes(r, "undo-half", FALSE, NoRecord, FALSE) /\ Go(r, "undo")
UndoWhole(r) == Writes(r, "undo", TRUE, seen[r][Here(r)], sawFlag[r][Here(r)]) /\ Go(r, "undo-move")
UndoMove(r) == Lists(r, "undo-move") /\ Go(r, "wipe") /\ Say(r, "unchanged") /\ UNCHANGED <<turn, cut>>
(* Once every file is in place, an error names all that are new, and those that are gone *)
NamesAll(r) == named' = [named EXCEPT ![r] =
    {p \in Paths : HasFile(r, p) /\ IsNew(r, p)} \cup {p \in Paths : GoesAway(r, Here(r), p) /\ disk[Here(r)][p] = None}]
UndoFails(r) ==
    /\ pc[r] \in {"undo-half", "undo", "undo-move"}
    /\ Refuses(r)
    /\ Go(r, "wipe")
    /\ Say(r, "unchanged")
    /\ UNCHANGED <<outside, staging, held, turn, plans, named, changed, lost>>
RemoveFails(r) ==
    /\ pc[r] = "remove"
    /\ \E p \in Paths :
        /\ GoesAway(r, Here(r), p) /\ disk[Here(r)][p] # None /\ p \notin stuck[r]
        /\ Refuses(r)
        /\ IF IsPicture(p)
           THEN /\ stuck' = [stuck EXCEPT ![r] = @ \cup {p}]
                /\ UNCHANGED <<pc, seen, sawFlag, saw, tries, left, first, ends>>
           ELSE /\ Go(r, "wipe")
                /\ Say(r, "not removed")
                /\ NamesAll(r)
                /\ UNCHANGED plans
    /\ UNCHANGED <<outside, staging, held, turn, changed, lost>>
AfterFails(r) ==
    /\ pc[r] \in {"after-half", "after", "after-move"}
    /\ Refuses(r)
    /\ Go(r, "wipe")
    /\ Say(r, "unlisted")
    /\ NamesAll(r)
    /\ UNCHANGED <<outside, staging, held, turn, plans, changed, lost>>
(* The last `remove_staging` ends quietly, and the next export goes on with it *)
WipeFails(r) ==
    /\ pc[r] = "wipe"
    /\ dir[Here(r)]
    /\ Refuses(r)
    /\ Closes(r, mind[r])
    /\ UNCHANGED <<outside, staging, changed, lost>>
Fails(r) == \/ ClearFails(r) \/ StageFails(r) \/ MoveFails(r) \/ BackFails(r) \/ UndoFails(r)
            \/ RemoveFails(r) \/ AfterFails(r) \/ WipeFails(r)

-----------------------------------------------------------------------------
Kill(r) ==
    /\ MayKill
    /\ r # Last
    /\ pc[r] \notin Over \cup {"start"}
    /\ End(r, "killed", "")
    /\ named' = [named EXCEPT ![r] = {}]
    /\ UNCHANGED <<outside, staging, changed, lost, fails>>

(* A slicer saves the project of a person over a file, or a person puts one there *)
Edit(f, p) ==
    /\ Edits = "anytime" \/ (Edits = "between" /\ Idle)
    /\ \A g \in Folders, q \in Paths : disk[g][q] # Mine
    /\ ~lost
    /\ disk' = [disk EXCEPT ![f][p] = Mine]
    /\ UNCHANGED <<list, flag, cut, staging, held, pc, turn, plans, ends, changed, lost, fails>>

Step(r) ==
    \/ Start(r) \/ Lock(r) \/ Read(r) \/ Look(r) \/ Clear(r) \/ Make(r) \/ Mark(r) \/ NewHalf(r) \/ New(r) \/ OldHalf(r)
    \/ Old(r) \/ DuringHalf(r) \/ DuringWhole(r) \/ DuringMove(r) \/ Move(r) \/ Remove(r) \/ AfterHalf(r) \/ AfterWhole(r)
    \/ AfterMove(r) \/ Back(r) \/ UndoHalf(r) \/ UndoWhole(r) \/ UndoMove(r) \/ Wipe(r) \/ Wiped(r) \/ AsksLate(r)

Finished == (\A r \in Runs : pc[r] \in Over) /\ UNCHANGED vars

Next ==
    \/ \E r \in Runs : Step(r) \/ Fails(r) \/ Kill(r)
    \/ \E f \in Folders, p \in Paths : Edit(f, p)
    \/ Finished

(* Whoever runs an export lets it go on *)
Spec == Init /\ [][Next]_vars /\ \A r \in Runs : WF_vars(Step(r) \/ Fails(r))

-----------------------------------------------------------------------------
(* Under the name of the base is never the lid *)
RightFile == \A f \in Folders, p \in Paths : disk[f][p] \in {None, Mine} \/ disk[f][p][2] = p

(* An export that says that it is done has written all of its files, and still holds the folder. Pictures that it left out are
   named *)
SaysDone == \A r \in Runs : pc[r] = "wipe" /\ mind[r] = "done" =>
    \A f \in Folders, p \in Paths : HasFile(r, p) /\ ~Skips(r, f, p) => disk[f][p] \in {<<DesignOf(r), p>>, Mine}

(* An export that is refused has changed no file *)
SaysRefused == \A r \in Runs : told[r] \in {"busy", "refused"} => ~changed[r]

(* One that says that it changed no file has left every file as it found it, or as its last try did *)
SaysUnchanged == \A r \in Runs : pc[r] = "wipe" /\ mind[r] = "unchanged" =>
    \A p \in Paths : disk[Here(r)][p] \in {saw[r][Here(r)][p], Mine}

(* One that could not put a file back names every file that is still new *)
SaysMixed == \A r \in Runs : pc[r] = "wipe" /\ mind[r] = "mixed" =>
    \A p \in Paths \ named[r] : disk[Here(r)][p] \in {saw[r][Here(r)][p], Mine}

(* and the file that guards the others is new then too, if this export replaced it *)
GuardStays == \A r \in Runs : pc[r] = "wipe" /\ mind[r] = "mixed" /\ IsChange(r, 1) =>
    disk[Here(r)][FilesOf(r)[1]] \in {<<DesignOf(r), FilesOf(r)[1]>>, Mine}

(* An error at the very end names exactly the files that are not as the export found them, also those that only its first try
   changed *)
SaysFirstTry == \A r \in Runs : told[r] # "untrue"

(* An export anew that changed files and is not through has left its mark, which keeps all others out *)
CutIsMarked == Idle => \A f \in Folders : cut[f] => flag[f]

(* The list knows every file that an export wrote, so the next one takes none for the work of a person *)
Knows == Idle => \A f \in Folders, p \in Paths : disk[f][p] \in {None, Mine} \/ disk[f][p] \in list[f][p]

(* The next export knows the staging folder that is left *)
Clears == Idle => \A f \in Folders : IsOurs(f)

(* The next export after all kills and failures says that it is done. Only a file of a person in its way refuses it, and the mark
   of an export anew any but another one of those *)
LastWorks == Last \in Runs =>
    \/ told[Last] \in {"", "done"}
    \/ told[Last] = "cut off" /\ ~Removes(Last) /\ \E f \in Folders : flag[f]
    \/ told[Last] = "refused" /\ \E f \in Folders, p \in Paths : HasFile(Last, p) /\ ~IsPicture(p) /\ disk[f][p] = Mine

(* No export writes over the work of a person *)
KeepsWork == ~lost

(* Every export comes to an end, and the last one ends well *)
AllEnd == \A r \in Runs : <>(pc[r] \in Over)
LastEndsWell == <>[](told[Last] = "done" \/ (told[Last] = "cut off" /\ ~Removes(Last)))

-----------------------------------------------------------------------------
(* What can happen. WarpSpec has to find each of these, or the claims above would say little *)
NeverMixedByKill == ~(\E f \in Folders : disk[f]["a"][1] = "first" /\ disk[f]["b"][1] = "old" /\ Idle)
NeverRepaired == ~(told[Last] = "done" /\ \E r \in Runs \ {Last} : pc[r] = "killed" /\ changed[r])
NeverLeftOut == ~(\E r \in Runs : tries[r] = 2 /\ pc[r] = "wipe" /\ mind[r] = "done")
NeverOnlyFirst == ~(\E r \in Runs : tries[r] = 2 /\ pc[r] = "wipe" /\ mind[r] = "unchanged" /\ left[r] # {})
NeverStays == ~(\E r \in Runs : pc[r] = "wipe" /\ mind[r] = "done" /\ Skips(r, Here(r), "c"))
NeverKeptPicture == ~(\E r \in Runs : pc[r] = "wipe" /\ mind[r] = "done" /\ stuck[r] # {})
NeverBusy == \A r \in Runs : told[r] # "busy"
NeverRefused == \A r \in Runs : told[r] # "refused"
NeverMixed == \A r \in Runs : told[r] # "mixed"
NeverPutBack == \A r \in Runs : ~(pc[r] = "ended" /\ told[r] = "unchanged" /\ changed[r])
NeverUnlisted == \A r \in Runs : told[r] # "unlisted"
NeverNotRemoved == \A r \in Runs : told[r] # "not removed"
NeverCutOff == \A r \in Runs : told[r] # "cut off"
NeverMixedTwice == \A r \in Runs : ~(told[r] = "mixed" /\ Cardinality(named[r]) = 2)
NeverBothDone == Cardinality({r \in Runs : told[r] = "done"}) < 3
=============================================================================
