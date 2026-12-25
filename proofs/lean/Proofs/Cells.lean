/-!
The surface through the cells of a grid, as `kernel/field/pattern.rs` finds it

A cell has 8 corners, each full or empty, which makes 256 patterns. All that is said here is worked out for every one of them by the
kernel of Lean, over whole numbers, which are the same in the program
-/

namespace Proofs.Cells

abbrev Tri := Nat × Nat × Nat

/-- `CELL_EDGES`: the corners of an edge, from low to high -/
def cellEdge (e : Nat) : Nat × Nat :=
  let d := e / 4
  let low := e % 2
  let high := e / 2 % 2
  let start := if d = 0 then low <<< 1 ||| high <<< 2 else if d = 1 then low ||| high <<< 2 else low ||| high <<< 1
  (start, start ||| 1 <<< d)

/-- `edge_between`: the edge between two neighboring corners -/
def edgeBetween (a b : Nat) : Nat :=
  let start := a &&& b
  let along := a ^^^ b
  if along = 1 then start >>> 1 &&& 3 else if along = 2 then 4 + (start &&& 1 ||| start >>> 1 &&& 2) else 8 + (start &&& 3)

/-- Whether a corner is full -/
def full (pattern corner : Nat) : Bool := pattern >>> corner &&& 1 == 1

/-- `edge_faces`: the two faces of the cell that an edge lies on, as bits. Face `2 d + s` lies at side `s` of direction `d` -/
def edgeFaces (e : Nat) : Nat :=
  let at_ (d : Nat) : Nat :=
    if (cellEdge e).1 >>> d &&& 1 = (cellEdge e).2 >>> d &&& 1 then 1 <<< (2 * d + ((cellEdge e).1 >>> d &&& 1)) else 0
  at_ 0 ||| at_ 1 ||| at_ 2
def shareFace (e f : Nat) : Bool := !Nat.beq (edgeFaces e &&& edgeFaces f) 0

/-- The corners around a face, counterclockwise seen from outside of the cell -/
def ring (d side : Nat) : List Nat :=
  let u := 1 <<< ((d + 1) % 3)
  let v := 1 <<< ((d + 2) % 3)
  let base := side <<< d
  if side = 1 then [base, base ||| u, base ||| u ||| v, base ||| v] else [base, base ||| v, base ||| u ||| v, base ||| u]

/-- Goes back over a run of full corners -/
def runStart (pattern : Nat) (r : List Nat) : Nat → Nat → Nat
  | 0, k => k
  | more + 1, k => if full pattern (r.getD ((k + 3) % 4) 0) then runStart pattern r more ((k + 3) % 4) else k

/-- The lines that the surface draws on one face, as pairs of edges -/
def onOneFace (pattern d side : Nat) : List (Nat × Nat) :=
  let r := ring d side
  (List.range 4).filterMap fun i =>
    let here := r.getD i 0
    let next := r.getD ((i + 1) % 4) 0
    if !full pattern here || full pattern next then none else
      let k := runStart pattern r 4 i
      some (edgeBetween (r.getD k 0) (r.getD ((k + 3) % 4) 0), edgeBetween here next)

/-- All of them -/
def lines (pattern : Nat) : List (Nat × Nat) :=
  (List.range 3).flatMap fun d => (List.range 2).flatMap fun side => onOneFace pattern d side

def follow (all : List (Nat × Nat)) (start : Nat) : Nat → Nat → List Nat
  | 0, _ => []
  | more + 1, at_ => at_ :: match all.lookup at_ with
    | some next => if next = start then [] else follow all start more next
    | none => []

/-- `cell_loops`: the closed loops in which the surface crosses the faces of the cell -/
def loops (pattern : Nat) : List (List Nat) :=
  let all := lines pattern
  (List.range 12).foldl (init := []) fun out e =>
    if (all.lookup e).isNone || out.any (·.contains e) then out else out ++ [follow all e 12 e]

/-- `loop_ways`: every way to split a loop into triangles without an edge inside a face of the cell. The number is a limit on
how deep it goes -/
def loopWays : Nat → List Nat → List (List Tri)
  | 0, _ => []
  | more + 1, r =>
    let n := r.length
    let nth (i : Nat) := r.getD i 0
    if n = 3 then [[(nth 0, nth 1, nth 2)]] else
      (List.range (n - 2)).flatMap fun j =>
        let k := j + 1
        if !(k = 1 || !shareFace (nth 0) (nth k)) || !(k + 2 = n || !shareFace (nth k) (nth (n - 1))) then [] else
          let left := if k = 1 then [[]] else loopWays more (r.take (k + 1))
          let right := if k + 2 = n then [[]] else loopWays more (r.drop k)
          left.flatMap fun a => right.map fun b => (nth 0, nth k, nth (n - 1)) :: (a ++ b)

/-- `CellPattern::new`: every way to fill a cell with triangles -/
def ways (pattern : Nat) : List (List Tri) :=
  (loops pattern).foldl (init := [[]]) fun out r => out.flatMap fun a => (loopWays 12 r).map fun b => a ++ b

def sides (way : List Tri) : List (Nat × Nat) := way.flatMap fun (a, b, c) => [(a, b), (b, c), (c, a)]
def back (s : Nat × Nat) : Nat × Nat := (s.2, s.1)

/-- The edges between a full corner and an empty one, where the surface has its points -/
def crossed (pattern : Nat) : List Nat :=
  (List.range 12).filter fun e => full pattern (cellEdge e).1 != full pattern (cellEdge e).2

/-- The surface goes once through every point of the cell: one line comes in on one face and one goes out on another -/
def goesThrough (pattern : Nat) : Bool :=
  (crossed pattern).all (fun e => (lines pattern).countP (·.1 == e) == 1 && (lines pattern).countP (·.2 == e) == 1)
    && (lines pattern).length == (crossed pattern).length

/-- The loops hold every point once, in the order of the lines, and each has at least three -/
def loopsWhole (pattern : Nat) : Bool :=
  let all := loops pattern
  (crossed pattern).all (fun e => all.flatten.count e == 1) && all.flatten.length == (crossed pattern).length
    && all.all fun r => r.length ≥ 3
      && (List.range r.length).all fun i => (lines pattern).contains (r.getD i 0, r.getD ((i + 1) % r.length) 0)

/-- Sides as bits of one number, `none` when one is there twice -/
def bits : List (Nat × Nat) → Option Nat
  | [] => some 0
  | s :: rest => match bits rest with
    | none => none
    | some all => let bit := 1 <<< (16 * s.1 + s.2); if Nat.beq (all &&& bit) 0 then some (all ||| bit) else none

/-- Two edges that lie on one face, as such bits -/
def faceBits : Nat :=
  (List.range 12).foldl (init := 0) fun out a => (List.range 12).foldl (init := out) fun out b =>
    if shareFace a b then out ||| 1 <<< (16 * a + b) else out

/-- Every way to fill the cell gives triangles with these sides, each once: the lines on its faces, whose partners are not in the cell,
and lines through the inside, which are on no face and come once in each direction -/
def closesInside (onFaces : Option Nat) (way : List Tri) : Bool :=
  match onFaces, bits (sides way), bits ((sides way).map back) with
  | some lines, some all, some turned =>
    let inner := all ^^^ lines
    Nat.beq (all &&& lines) lines && Nat.beq (turned &&& lines) 0 && Nat.beq (inner &&& turned) inner
      && Nat.beq (inner &&& faceBits) 0
  | _, _, _ => false

/-- The number that an edge on face `2 d + 1` has in the next cell along `d`, where it lies on face `2 d` -/
def nextDoor (d e : Nat) : Nat := edgeBetween ((cellEdge e).1 ^^^ 1 <<< d) ((cellEdge e).2 ^^^ 1 <<< d)

/-- The corners of face `2 d + s` alone, with all others empty -/
def faceOnly (d s pattern : Nat) : Nat := pattern &&& if s = 1 then [0xAA, 0xCC, 0xF0].getD d 0 else [0x55, 0x33, 0x0F].getD d 0

/-- Whether two cells next to each other along `d` agree about the four corners between them -/
def agree (d one next : Nat) : Prop := faceOnly d 0 next = faceOnly d 1 one >>> (1 <<< d)

/-- The lines on the face between them, seen from both sides: each cell draws those of the other one, the other way -/
def meet (d one next : Nat) : Bool :=
  let mine := (onOneFace one d 1).map fun s => back (nextDoor d s.1, nextDoor d s.2)
  let other := onOneFace next d 0
  mine.length == other.length && mine.all other.contains && other.all mine.contains

/-- There is a way to fill the cell, and every way closes -/
abbrev Close (p : Nat) : Prop := (ways p).length > 0 ∧ (ways p).all (closesInside (bits (lines p))) = true

end Proofs.Cells
