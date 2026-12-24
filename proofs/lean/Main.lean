import Proofs

/-!
Writes the examples that tie the statements to the program, and one file for each group. `proofs/tie/` reads them

A line has the name of a function, its numbers, and after `=` what Lean works out for it. Numbers are fractions such as `-3/5`, so
nothing is rounded here
-/

open Proofs

def said (q : Rat) : String := if q.den = 1 then s!"{q.num}" else s!"{q.num}/{q.den}"
def words (l : List String) : String := " ".intercalate l
def all (l : List Rat) : String := words (l.map said)
def V3.list (v : V3 Rat) : List Rat := [v.x, v.y, v.z]
def Map.list (m : Map Rat) : List Rat := V3.list m.x ++ V3.list m.y ++ V3.list m.z ++ V3.list m.origin
def line (name : String) (numbers answer : List Rat) : String := s!"{name} {all numbers} = {all answer}"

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

open Beam in
def arms : List String :=
  -- thickness, height, modulus, way out, length, nose and tab
  [([8/5, 25/2, 2300, 1, 28, 6, 8] : List Rat), [6/5, 10, 3500, 7/10, 20, 4, 5], [2, 15, 1800, 11/10, 40, 6, 12], [1, 8, 2500, 1/2, 15, 5, 3]].flatMap fun l =>
    let nth (i : Nat) := l.getD i 0
    let b : Bar Rat := ⟨⟨nth 0⟩, ⟨nth 1⟩, ⟨nth 2⟩⟩
    let out : Length Rat := ⟨nth 3⟩
    let long : Length Rat := ⟨nth 4⟩
    let to : Length Rat := ⟨nth 4 + nth 5 + nth 6⟩
    line "arm" l [(strain b.thick out long).n, (force b out long).n, (tabForce b out long to).n, (swing out long to).n]
    :: ([long, to].flatMap fun (push : Length Rat) => (List.range 9).map fun (i : Nat) =>
      let x : Length Rat := ⟨push.n * (i : Nat) / 6⟩
      line "bend" [nth 0, nth 3, nth 4, push.n, x.n] [(if i ≤ 6 then snapBend out long push x else snapBendPast out long push x).n])

/-- Every pattern with the corners and the faces of the edges, its loops, and the triangles of every way -/
def cells : List String :=
  open Cells in
  ((List.range 12).map fun e => s!"edge {e} = {(cellEdge e).1} {(cellEdge e).2} {edgeFaces e}")
  ++ (List.range 256).flatMap fun p =>
    [s!"loops {p} = {" | ".intercalate ((loops p).map fun r => words (r.map toString))}",
     s!"ways {p} = {" | ".intercalate ((Cells.ways p).map fun w => words (w.map fun (a, b, c) => s!"{a} {b} {c}"))}"]

def main (args : List String) : IO UInt32 := do
  let [folder] := args | do IO.eprintln "usage: examples FOLDER"; return 2
  IO.FS.createDirAll folder
  for (name, lines) in [("maps", maps), ("solids", solids), ("arms", arms), ("cells", cells)] do
    IO.FS.writeFile s!"{folder}/{name}.txt" ("\n".intercalate lines ++ "\n")
  return 0
