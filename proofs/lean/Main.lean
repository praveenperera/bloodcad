import Proofs

/-!
Works out the examples that tie the proofs to the program, one file for each group. The tests of the kernel read them

A line has the name of a function, its numbers, and after `=` what Lean works out for it. In `exact.txt` a number is the bits of an
`f64`, and the rounding is that of `Proofs/Float/Even.lean`. In the others it is a fraction such as `-3/5`, so nothing is rounded here
-/

open Proofs

def said (q : Rat) : String := if q.den = 1 then s!"{q.num}" else s!"{q.num}/{q.den}"
def words (l : List String) : String := " ".intercalate l
def all (l : List Rat) : String := words (l.map said)
def V3.list (v : V3 Rat) : List Rat := [v.x, v.y, v.z]
def Map.list (m : Map Rat) : List Rat := V3.list m.x ++ V3.list m.y ++ V3.list m.z ++ V3.list m.origin
def line (name : String) (numbers answer : List Rat) : String := s!"{name} {all numbers} = {all answer}"

namespace Exact
open Proofs.Float Proofs.Nudge Proofs.Quick Proofs.Sides Proofs.Program

/-- The bits of the `f64` with this value, with one zero -/
def bits (x : Rat) : Nat :=
  if x = 0 then 0 else
    let e := reach x.abs (start x.abs) 2100
    -- 53 bits with the first one set, or the smallest step
    let e := if x.abs = 2 ^ 53 * two e then e + 1 else e
    let m := (x.abs * two (-e)).num.natAbs
    let there := if m < 2 ^ 52 then m else (e + 1075).toNat * 2 ^ 52 + (m - 2 ^ 52)
    if x < 0 then 2 ^ 63 + there else there

/-- Random numbers that are the same every time -/
abbrev Dice := StateM UInt64

def next : Dice Nat := do
  let s := (← get) + 0x9e3779b97f4a7c15
  set s
  let x := (s ^^^ (s >>> 30)) * 0xbf58476d1ce4e5b9
  let x := (x ^^^ (x >>> 27)) * 0x94d049bb133111eb
  return (x ^^^ (x >>> 31)).toNat
def below (n : Nat) : Dice Nat := return (← next) % n
def signed (m : Nat) : Dice Int := return if (← below 2) = 0 then (m : Int) else -m

/-- Up to 53 bits times `2 ^ e`, for an `e` between the two -/
def float (low high : Int) : Dice Rat := do
  let m ← signed ((← next) % 2 ^ ((← below 53) + 1))
  return m * two (low + (← below (high - low + 1).toNat))

/-- What a coordinate can be: often a small whole number, so that many corners lie in one plane, and sometimes just beside it. Kinds 5 to 7
have all corners in one plane, on one line or in one place, so that the later terms settle them. Kind 8 has numbers
that count as zero, and ones that just do not. Kind 9 has the least and the largest numbers there are in an answer, and those just below the
least. In kind 10 many corners settle onto each other -/
def coordinate (kind axis : Nat) : Dice Rat := do
  let whole : Rat := ((← signed (← below 2)) : Int)
  match kind with
  | 0 => return whole
  | 1 => return (even (whole + (← float (-90) (-50)))).getD 0
  | 2 => float (-60) (-34)
  | 3 => if (← below 2) = 0 then return whole else float (-358) (-300)
  | 4 => if (← below 2) = 0 then return whole else return (even ((← signed (← below 20)) * two (-(532 + (← below 12) : Nat)) / 3)).getD 0
  | 8 => match ← below 5 with
    | 0 => float (-1074) (-900)
    | 1 => float (-370) (-300)
    | 2 => float (-306) (-304)
    | _ => return whole
  | 9 => match ← below 5 with
    | 0 => return (← signed (2 ^ 52 + (← below 4))) * two (-357)
    | 1 => return (← signed (2 ^ 53 - 1 - (← below 4))) * two (-358)
    | 2 | 3 => return (← signed (2 ^ 53 - (← below 4))) * two (-33)
    | _ => return whole
  | 10 => if whole.num = 0 then float (-1074) (-360) else return whole
  | _ => return if axis + kind < 7 then whole else 1
def place (kind : Nat) : Dice (V3 Rat) := return ⟨← coordinate kind 0, ← coordinate kind 1, ← coordinate kind 2⟩
def corner (kind : Nat) : Dice Corner := do
  let moves := (← below 2) = 0
  let which ← below 3
  let push ← match if moves then which else 0 with
    | 0 => pure ⟨0, 0, 0⟩
    | 1 => place (if kind = 7 then 0 else kind)
    | _ => place (if kind > 4 then 5 else 0)
  return ⟨← place kind, push, moves⟩

def numbers (l : List Rat) : String := words (l.map fun x => s!"{bits x}")
def Corner.said (p : Corner) : String := s!"{numbers (V3.list p.at_ ++ V3.list p.push)} {if p.moves then 1 else 0}"
def one [ToString α] (x : Option α) : String := match x with | some x => toString x | none => "none"

/-- How many parts a sum has, and one number made of all their bits -/
def digest (l : Option (List Rat)) : Option String := do
  let l ← l
  s!"{l.length}:{l.foldl (init := 0) fun d x => (d * 1099511628211 + bits x) % 2 ^ 64}"

/-- All seven terms of `volume_term` -/
def terms (a b c d : Corner) : List String := ((List.range 7).map fun t => one do
  digest (termed even (← Arms.between even a.nudged d.nudged) (← Arms.between even b.nudged d.nudged) (← Arms.between even c.nudged d.nudged)
    [] (picks t)))

def many (n : Nat) (one : Dice String) : Dice (List String) := (List.range n).mapM fun _ => one

def lines : Dice (List String) := do
  let sums ← many 200 do
    let (a, b) := (← float (-20) 8, ← float (-20) 8)
    let far ← float (-1074) (-900)
    let a := if (← below 6) = 0 then far else a
    let (x, y) := (twoSum even a b).getD (0, 0)
    return s!"sum {numbers [a, b]} = {numbers [x, y]}"
  let products ← many 200 do
    let low := (← below 6) = 0
    let (a, b) := (← float (if low then -560 else -40) (if low then -520 else 20), ← float (if low then -560 else -40) (if low then -500 else 20))
    let (x, y) := (twoProduct even a b).getD (0, 0)
    return s!"product {numbers [a, b]} = {numbers [x, y]}"
  let mut out := sums ++ products ++ [s!"written = {numbers (V3.list ASIDE)}"]
  for kind in List.range 11 do
    out := out ++ (← many 40 do
      let (a, b, c, d) := (← corner kind, ← corner kind, ← corner kind, ← corner kind)
      let (det, slack) := (volumeNear even planeSlack a.nudged.at_ b.nudged.at_ c.nudged.at_ d.nudged.at_).getD (0, 0)
      return s!"plane {words ([a, b, c, d].map Corner.said)} = {numbers [det, slack]} {one ((Call.plane a b c d).answer even)} {words (terms a b c d)}")
    out := out ++ (← many 30 do
      let (a, b, p) := (← corner kind, ← corner kind, ← corner kind)
      return s!"line {words ([a, b, p].map Corner.said)} = {one ((Call.line a b p).answer even)} {one ((Call.before a b).answer even)} {one (clearSide even clearSlack a.nudged.at_ b.nudged.at_ p.nudged.at_)}")
  return out

end Exact

/-- Directions of length one, and sines with their cosines, that are fractions -/
def ways : List (V3 Rat) :=
  [⟨0, 0, 1⟩, ⟨1, 0, 0⟩, ⟨0, -1, 0⟩, ⟨3/5, 4/5, 0⟩, ⟨2/3, 2/3, 1/3⟩, ⟨-2/7, 3/7, 6/7⟩, ⟨1/9, -4/9, 8/9⟩, ⟨-12/25, -3/5, 16/25⟩]
def angles : List (Rat × Rat) :=
  [(0, 1), (1, 0), (0, -1), (-1, 0), (3/5, 4/5), (-4/5, 3/5), (5/13, -12/13), (-7/25, -24/25), (20/29, 21/29), (9/41, 40/41)]
def places : List (V3 Rat) := [⟨0, 0, 0⟩, ⟨10, -5/2, 7⟩, ⟨-125, 40, 3/4⟩]

def maps : List String :=
  (ways.flatMap fun d => angles.flatMap fun (s, c) => places.map fun o =>
    line "turn" ([s, c] ++ V3.list d ++ V3.list o) (Map.list (turn s c d o) ++ [(turn s c d o).det]))
  ++ (ways.flatMap fun n => places.map fun o =>
    line "mirror" (V3.list n ++ V3.list o) (Map.list (mirror n o) ++ [(mirror n o).det]))
  ++ (ways.flatMap fun d => places.map fun o =>
    let one := turn (3/5) (4/5) d o
    let two := (mirror ⟨2/3, 2/3, 1/3⟩ ⟨1, 2, 3⟩).next ⟨⟨2, 0, 0⟩, ⟨1/2, 1, 0⟩, ⟨0, 0, 3⟩, ⟨-4, 0, 9⟩⟩
    line "then" (Map.list one ++ Map.list two) (Map.list (one.next two) ++ [(one.next two).det]))

/-- A pyramid with a square foot, whose triangles share corners as in a solid -/
def points : List (V3 Rat) := [⟨0, 0, 0⟩, ⟨4, 3, 0⟩, ⟨4, 0, 0⟩, ⟨0, 3, 0⟩, ⟨1, 1, 5⟩]
def corners : List Nat := [0, 1, 2, 0, 3, 1, 0, 2, 4, 2, 1, 4, 1, 3, 4, 3, 0, 4]
def corner (m : Map Rat) (h : Nat) : V3 Rat := m.point (points.getD (corners.getD h 0) V3.zero)
/-- The side that runs the other way -/
def pair (h : Nat) : Nat :=
  let at_ (h : Nat) := corners.getD h 0
  ((List.range 18).find? fun k => at_ k == at_ (after h) && at_ (after k) == at_ h).getD 99

def solids : List String :=
  let whole (l : List Nat) := words (l.map toString)
  let sides := List.range 18
  s!"pairs {whole corners} = {whole (sides.map pair)}"
  :: s!"mirrored {whole corners} = {whole (sides.map (swapped fun h => corners.getD h 0))} {whole (sides.map (swappedPair pair))}"
  :: (([Map.still] ++ ways.flatMap fun d => [turn (3/5) (4/5) d ⟨1, 2, 3⟩, mirror d ⟨1, 2, 3⟩,
      (mirror d ⟨1, 2, 3⟩).next ⟨⟨2, 0, 0⟩, ⟨1/2, 1, 0⟩, ⟨0, 0, 3⟩, ⟨-4, 0, 9⟩⟩]).flatMap fun m =>
    let there := corner m
    let c := if m.det < 0 then swapped there else there
    places.map fun o => line "volume" (Map.list m ++ V3.list o) [volume6 6 c o / 6])

/-- Every pattern with the corners and the faces of the edges, its loops, and the triangles of every way -/
def cells : List String :=
  open Cells in
  ((List.range 12).map fun e => s!"edge {e} = {(cellEdge e).1} {(cellEdge e).2} {edgeFaces e}")
  ++ (List.range 256).flatMap fun p =>
    [s!"loops {p} = {" | ".intercalate ((loops p).map fun r => words (r.map toString))}",
     s!"ways {p} = {" | ".intercalate ((Cells.ways p).map fun w => words (w.map fun (a, b, c) => s!"{a} {b} {c}"))}"]

/-- Triangles and places on a small lattice, so that many are parallel, lie in one plane, touch, or go through each other -/
def small (wide : Nat) : Exact.Dice (V3 Rat) := do
  let one : Exact.Dice Rat := return ((← Exact.below (2 * wide + 1) : Nat) : Rat) - wide
  return ⟨← one, ← one, ← one⟩

def gaps : Exact.Dice (List String) := do
  let thin := (1 : Rat) / 100000000000000
  let mut out := []
  for i in List.range 600 do
    let wide := [1, 2, 4, 9].getD (i % 4) 1
    let l ← (List.range 6).mapM fun _ => small wide
    let at_ (k : Nat) : V3 Rat := l.getD k V3.zero
    let n := ((at_ 1).minus (at_ 0)).cross ((at_ 2).minus (at_ 0))
    let m := ((at_ 4).minus (at_ 3)).cross ((at_ 5).minus (at_ 3))
    let said := l.flatMap V3.list
    out := line "edges" (said.take 12) [Triangles.segmentGap thin (at_ 0) (at_ 1) (at_ 2) (at_ 3)] :: out
    out := line "spot" (said.take 12) [Triangles.pointGap thin (at_ 3) (at_ 0) (at_ 1) (at_ 2)] :: out
    -- the judge asks for the place itself. A triangle without area goes another way there
    if n.dot n ≠ 0 then
      if let some x := Spot.nearest (at_ 0) (at_ 1) (at_ 2) (at_ 3) then
        out := line "nearest" (said.take 12) (V3.list x) :: out
    if n.dot n ≠ 0 ∧ m.dot m ≠ 0 then
      out := line "gap" said [Triangles.triangleGap thin (at_ 0) (at_ 1) (at_ 2) (at_ 3) (at_ 4) (at_ 5)] :: out
  return out.reverse

def pocket : Exact.Dice (List String) := do
  let mut out := []
  for _ in List.range 200 do
    let a ← Exact.float (-20) 8
    let b ← Exact.float (-20) 8
    let far ← Exact.float (-1074) (-900)
    let a := if (← Exact.below 6) = 0 then far else a
    let (hi, lo) := if a.abs < b.abs then (b, a) else (a, b)
    let (fx, fy) := (Float.fastTwoSum Float.even hi lo).getD (0, 0)
    let (sx, sy) := (Float.twoSum Float.even a b).getD (0, 0)
    out := s!"fast {Exact.numbers [hi, lo]} = {Exact.numbers [fx, fy]}" :: out
    out := s!"sum {Exact.numbers [a, b]} = {Exact.numbers [sx, sy]}" :: out
  for i in List.range 260 do
    let wide := [2, 3, 5, 7].getD (i % 4) 3
    let n0 ← small wide
    let n1 ← small wide
    let n2 ← small wide
    let n3 ← small wide
    let l0 : Rat := ((← Exact.below 19 : Nat) : Rat) - 9
    let l1 : Rat := ((← Exact.below 19 : Nat) : Rat) - 9
    let l2 : Rat := ((← Exact.below 19 : Nat) : Rat) - 9
    let l3 : Rat := ((← Exact.below 19 : Nat) : Rat) - 9
    let way ← small wide
    if Pocket.span n0 n1 n2 n3 ≠ 0 then
      let s0 : Pocket.Plane := ⟨n0, l0⟩
      let s1 : Pocket.Plane := ⟨n1, l1⟩
      let s2 : Pocket.Plane := ⟨n2, l2⟩
      let s3 : Pocket.Plane := ⟨n3, l3⟩
      if let some (p, r) := Pocket.touching s0 s1 s2 s3 then
        let planes := V3.list n0 ++ [l0] ++ V3.list n1 ++ [l1] ++ V3.list n2 ++ [l2] ++ V3.list n3 ++ [l3]
        out := line "touching" planes (V3.list p ++ [r]) :: out
      let (w0, w1, w2, w3) := Pocket.taken n0 n1 n2 n3 ⟨0, 0, 0⟩
      let (t0, t1, t2, t3) := Pocket.taken n0 n1 n2 n3 way
      let ways := V3.list n0 ++ V3.list n1 ++ V3.list n2 ++ V3.list n3
      out := line "taken" (ways ++ V3.list ⟨0, 0, 0⟩) [w0, w1, w2, w3] :: out
      out := line "taken" (ways ++ V3.list way) [t0, t1, t2, t3] :: out
  return out.reverse

def main (args : List String) : IO UInt32 := do
  let [folder] := args | do IO.eprintln "usage: examples FOLDER"; return 2
  IO.FS.createDirAll folder
  for (name, lines) in [("exact", (Exact.lines.run 1).1), ("maps", maps), ("solids", solids), ("cells", cells), ("gaps", (gaps.run 7).1), ("pocket", (pocket.run 11).1)] do
    IO.FS.writeFile s!"{folder}/{name}.txt" ("\n".intercalate lines ++ "\n")
  return 0
