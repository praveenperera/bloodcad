import Strength

/-!
Works out examples from the definitions that the theorems are about, for the Rust tests that compare them with the program. Every number
is a fraction whose denominator is a power of two, or `nan`, `inf` and `-inf`, so a program that reads one has it exactly
-/

open Strength

def _root_.Strength.Num.show : Num → String
  | .nan => "nan" | .below => "-inf" | .above => "inf"
  | .at q => if q.den = 1 then s!"{q.num}" else s!"{q.num}/{q.den}"

def _root_.Strength.Verdict.show : Verdict → String
  | .holds => "holds" | .fails => "fails" | .notClear => "not_clear" | .notSupported => "not_supported"

/-- A machine that does not round, for numbers so short that no rounding is needed -/
def exact : Machine where
  has _ := True
  round q := .at q
  keeps _ _ := rfl
  gives _ _ _ := trivial
  mono _ _ h := h
  zero := trivial

/-- Good numbers, and every kind of odd one -/
def numbers : List Num := [.nan, .below, .at (-1), .at 0, .at (1 / 2), .at 1, .at (3 / 2), .at 5, .at (41 / 8), .at 10, .at 15, .above]

/-- Rows of `low high careful average safety verdict` -/
def decisions : List String := Id.run do
  let mut out := []
  for low in [Num.nan, .at (-1), .at 0, .at 1, .at (15 / 2), .at (61 / 8), .above] do
    for high in numbers do
      for (careful, average) in [(Num.at 10, Num.at 15), (.at 0, .at 15), (.nan, .at 15), (.at 10, .above), (.at 15, .at 10), (.at 10, .at 10)] do
        for safety in [Num.nan, .at (1 / 2), .at 1, .at 2, .above] do
          let v := exact.decide ⟨low, high, careful, average, safety⟩
          out := s!"{low.show} {high.show} {careful.show} {average.show} {safety.show} {v.show}" :: out
  return out.reverse

/-- Tests with a load that stays, as `hours:MPa`, then the hours that are asked, then the most that was carried so long -/
def creeps : List String := Id.run do
  let mut out := []
  for tests in [[], [⟨10, 6⟩], [⟨10, 6⟩, ⟨100, 8⟩], [⟨100, 8⟩, ⟨10, 6⟩], [⟨10, 9⟩, ⟨100, 3⟩, ⟨1000, 2⟩], [⟨1, 12⟩, ⟨24, 12⟩, ⟨168, 5⟩]] do
    for hours in [(1 / 2 : Rat), 1, 10, 81 / 8, 24, 99, 100, 801 / 8, 168, 1000, 1001] do
      let shown := String.intercalate "," (tests.map fun (t : Creep) => s!"{(Num.at t.hours).show}:{(Num.at t.carried).show}")
      let most := match carriedFor tests hours with | none => "none" | some c => (Num.at c).show
      out := s!"{if shown = "" then "-" else shown} {(Num.at hours).show} {most}" :: out
  return out.reverse

/-- The cut of a bent bar: `moment width height floor formula`, in N mm, mm and MPa. The largest stress is at least `floor`, by balance alone -/
def cuts : List String := Id.run do
  let mut out := []
  for moment in [(96 : Rat), 768, 1536] do
    for width in [(4 : Rat), 8] do
      for height in [(1 : Rat), 2, 4] do
        let floor := 4 * moment / (width * height * height)
        out := s!"{(Num.at moment).show} {(Num.at width).show} {(Num.at height).show} {(Num.at floor).show} {(Num.at (Beam.grooved moment width height)).show}" :: out
  return out.reverse

def main : List String → IO UInt32
  | [folder] => do
    for (name, head, rows) in [("decisions", "low high careful average safety verdict", decisions),
        ("creeps", "hours:carried,... asked most", creeps), ("cuts", "moment width height floor formula", cuts)] do
      IO.FS.writeFile s!"{folder}/{name}.txt" (String.intercalate "\n" (s!"# {head}" :: rows) ++ "\n")
    return 0
  | _ => do IO.eprintln "one folder for the examples"; return 1
