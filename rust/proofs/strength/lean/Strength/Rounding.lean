import Strength.Decision

/-!
The rule as a machine works it out: every product is rounded, and any of the numbers may be infinite or no number at all

Two things about rounding are enough. It keeps the order, and it leaves a number alone that the machine can hold. Both are true of
IEEE 754 in every one of its directions, with overflow and with numbers close to zero. The strict comparison with a number that the
machine holds is then exact on the side that matters, so no margin is needed there. With `≤` it would not be, as `le_is_wrong` shows
-/

namespace Strength

/-- The order of the machine's numbers, without the one that is not a number -/
def Num.le : Num → Num → Prop
  | .nan, _ | _, .nan => False
  | .below, _ => True
  | _, .above => True
  | .at a, .at b => a ≤ b
  | _, _ => False

/-- The numbers of a machine and how it rounds -/
structure Machine where
  has : Rat → Prop
  round : Rat → Num
  keeps : ∀ q, has q → round q = .at q
  gives : ∀ q p, round q = .at p → has p
  mono : ∀ a b, a ≤ b → (round a).le (round b)
  zero : has 0

/-- A product of the machine -/
def Machine.mul (m : Machine) : Num → Num → Num
  | .nan, _ | _, .nan => .nan
  | .at a, .at b => m.round (a * b)
  | .above, .at b | .at b, .above => if b = 0 then .nan else if 0 < b then .above else .below
  | .below, .at b | .at b, .below => if b = 0 then .nan else if 0 < b then .below else .above
  | .above, .above | .below, .below => .above
  | .above, .below | .below, .above => .below

/-- A rounded number below one that the machine holds was below it before it was rounded -/
theorem Machine.below_is_below (m : Machine) (q c : Rat) (hc : m.has c) (h : (m.round q).lt (.at c) = true) : q < c := by
  apply Classical.byContradiction
  intro n
  have o := m.mono c q (Rat.not_lt.mp n)
  rw [m.keeps c hc] at o
  revert o h
  cases m.round q <;> simp only [Num.lt, Num.le] <;> grind

/-- And one above it was above it -/
theorem Machine.above_is_above (m : Machine) (q c : Rat) (hc : m.has c) (h : (Num.at c).lt (m.round q) = true) : c < q := by
  apply Classical.byContradiction
  intro n
  have o := m.mono q c (Rat.not_lt.mp n)
  rw [m.keeps c hc] at o
  revert o h
  cases m.round q <;> simp only [Num.lt, Num.le] <;> grind

/-- What the program is given: any five numbers -/
structure Raw where
  low : Num
  high : Num
  careful : Num
  average : Num
  safety : Num

/-- What the check at the border asks of them. Every comparison is the one of the machine -/
def Raw.passes (x : Raw) : Bool :=
  !(x.low.lt (.at 0)) && x.low.lt .above && !(x.high.lt x.low) && x.high.lt .above && (Num.at 0).lt x.careful
    && !(x.average.lt x.careful) && x.average.lt .above && !(x.safety.lt (.at 1)) && x.safety.lt .above

/-- The rule as the program works it out -/
def Machine.decide (m : Machine) (x : Raw) : Verdict :=
  if !x.passes then .notSupported
  else if (m.mul x.high x.safety).lt x.careful then .holds
  else if x.average.lt (m.mul x.low x.safety) then .fails
  else .notClear

/-- Numbers that the machine holds, or infinite, or no number -/
def Machine.Held (m : Machine) (x : Num) : Prop := ∀ q, x = .at q → m.has q

/-- What passes the check is finite and in order, though the check has only the comparisons of the machine, all of them false for
what is no number -/
theorem Raw.passed (x : Raw) (h : x.passes = true) : ∃ (r : Range) (l : Limit) (s : Safety),
    x = ⟨.at r.low, .at r.high, .at l.careful, .at l.average, .at s.times⟩ := by
  obtain ⟨low, high, careful, average, safety⟩ := x
  cases low <;> cases high <;> cases careful <;> cases average <;> cases safety <;>
    simp [Raw.passes, Num.lt] at h
  next a b c d e =>
    refine ⟨⟨a, b, ?_, ?_⟩, ⟨c, d, ?_, ?_⟩, ⟨e, ?_⟩, rfl⟩ <;> grind

/-- **Whatever the numbers are, the program says `Holds` or `Fails` only when that is right.** -/
theorem Machine.decide_safe (m : Machine) (x : Raw) (hc : m.Held x.careful) (ha : m.Held x.average) :
    (m.decide x = .holds → ∃ (r : Range) (l : Limit) (s : Safety),
      x = ⟨.at r.low, .at r.high, .at l.careful, .at l.average, .at s.times⟩ ∧ Right r l s .holds)
    ∧ (m.decide x = .fails → ∃ (r : Range) (l : Limit) (s : Safety),
      x = ⟨.at r.low, .at r.high, .at l.careful, .at l.average, .at s.times⟩ ∧ Right r l s .fails) := by
  by_cases p : x.passes = true
  · obtain ⟨r, l, s, e⟩ := x.passed p
    subst e
    have right := decide_right r l s
    constructor <;> intro h <;> refine ⟨r, l, s, rfl, ?_⟩ <;> simp only [Machine.decide, p, Machine.mul] at h
    · have b : (m.round (r.high * s.times)).lt (.at l.careful) = true := by grind
      have := m.below_is_below _ _ (hc _ rfl) b
      simpa [Strength.decide, this] using right
    · have b : (Num.at l.average).lt (m.round (r.low * s.times)) = true := by grind
      have := m.above_is_above _ _ (ha _ rfl) b
      have o := times_mono r.ordered (Rat.le_of_lt s.pos)
      have := l.ordered
      have e : Strength.decide r l s = .fails := by unfold Strength.decide; grind
      rwa [e] at right
  · constructor <;> intro h <;> simp [Machine.decide, p] at h

/-! ### Numbers that were rounded on the way

A limit that is divided, or a strain that takes another unit, is rounded before it gets here. One step outward makes up for it -/

/-- `down` is the next number below one of the machine -/
structure Machine.Down (m : Machine) (down : Rat → Rat) : Prop where
  less : ∀ q, m.has q → down q < q
  next : ∀ q p, m.has q → m.has p → p < q → p ≤ down q

/-- Rounded to one of its two neighbors, and then one step down: never above the true value -/
theorem Machine.pushed_down (m : Machine) (down : Rat → Rat) (d : m.Down down) (q p : Rat) (h : m.round q = .at p)
    (near : ∀ c, m.has c → c ≤ q ∨ p ≤ c) (lower : m.has (down p)) : down p ≤ q := by
  have hp := m.gives q p h
  rcases near _ lower with a | a
  · exact a
  · have := d.less p hp; grind

/-! ### The laws are those of a machine that exists, and the strict comparison is needed -/

/-- A small machine: whole numbers from -100 to 100, rounded down -/
def small : Machine where
  has q := ∃ z : Int, q = z ∧ -100 ≤ z ∧ z ≤ 100
  round q := if 100 < q.floor then .above else if q.floor < -100 then .below else .at (q.floor : Rat)
  keeps := by
    rintro q ⟨z, rfl, a, b⟩
    rw [Rat.floor_intCast]; grind
  gives := by
    intro q p h
    split at h
    · cases h
    · split at h
      · cases h
      · injection h with e
        exact ⟨q.floor, e.symm, by omega, by omega⟩
  mono := by
    intro a b h
    have o : a.floor ≤ b.floor := Rat.floor_monotone h
    have := Rat.intCast_le_intCast.mpr o
    by_cases p : 100 < a.floor <;> by_cases q : a.floor < -100 <;> by_cases r : 100 < b.floor <;> by_cases s : b.floor < -100 <;>
      simp only [p, q, r, s, ite_true, ite_false, Num.le] <;> first | trivial | assumption | omega
  zero := ⟨0, by decide, by decide, by decide⟩

/-- With `≤` in place of `<`, rounding alone can turn a load that is too much into `Holds`: 5.5 becomes 5, which is not above 5 -/
theorem le_is_wrong : ∃ (m : Machine) (demand careful : Rat), m.has careful ∧ careful < demand ∧
    ¬ (Num.at careful).lt (m.round demand) = true := by
  refine ⟨small, 11 / 2, 5, ⟨5, by decide, by decide, by decide⟩, by grind, by decide +kernel⟩

/-- There are questions that this machine answers with `Holds`, with `Fails` and with `NotClear`, so nothing above is said about
an empty set -/
theorem all_answers : small.decide ⟨.at 1, .at 2, .at 10, .at 15, .at 2⟩ = .holds
    ∧ small.decide ⟨.at 20, .at 30, .at 10, .at 15, .at 2⟩ = .fails
    ∧ small.decide ⟨.at 1, .at 6, .at 10, .at 15, .at 2⟩ = .notClear
    ∧ small.decide ⟨.at 1, .nan, .at 10, .at 15, .at 2⟩ = .notSupported := by decide +kernel

end Strength
