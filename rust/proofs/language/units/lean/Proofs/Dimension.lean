/-!
Dimensions with whole powers of any size, and what products, quotients, powers and roots make of them

These are the formulas of `Dimension::times`, `over`, `power` and `root` in `crates/units/src/dimension.rs`, without the limit of 12 on
each power. `Proofs/Bounded.lean` puts it back
-/

namespace Units

/-- The powers of length, mass, time, temperature and angle -/
@[ext] structure Dim where
  length : Int
  mass : Int
  time : Int
  temperature : Int
  angle : Int
deriving DecidableEq

namespace Dim

def none : Dim := ⟨0, 0, 0, 0, 0⟩
def times (a b : Dim) : Dim :=
  ⟨a.length + b.length, a.mass + b.mass, a.time + b.time, a.temperature + b.temperature, a.angle + b.angle⟩
def over (a b : Dim) : Dim :=
  ⟨a.length - b.length, a.mass - b.mass, a.time - b.time, a.temperature - b.temperature, a.angle - b.angle⟩
def power (a : Dim) (n : Int) : Dim :=
  ⟨a.length * n, a.mass * n, a.time * n, a.temperature * n, a.angle * n⟩

/-- `Dimension::root`: half of each power, where all of them are even -/
def root (a : Dim) : Option Dim :=
  if a.length % 2 = 0 ∧ a.mass % 2 = 0 ∧ a.time % 2 = 0 ∧ a.temperature % 2 = 0 ∧ a.angle % 2 = 0 then
    some ⟨a.length / 2, a.mass / 2, a.time / 2, a.temperature / 2, a.angle / 2⟩
  else
    .none

/-! ### Products are a commutative group -/

theorem times_assoc (a b c : Dim) : (a.times b).times c = a.times (b.times c) := by
  ext <;> simp only [times] <;> omega

theorem times_comm (a b : Dim) : a.times b = b.times a := by
  ext <;> simp only [times] <;> omega

theorem times_none (a : Dim) : a.times none = a := by
  ext <;> simp [times, none]

/-- What `none.over a` gives is the other way round of `a` -/
theorem times_inverse (a : Dim) : a.times (none.over a) = none := by
  ext <;> simp only [times, over, none] <;> omega

theorem over_is (a b : Dim) : a.over b = a.times (none.over b) := by
  ext <;> simp only [times, over, none] <;> omega

/-- A quotient takes back what a product did, and nothing else does -/
theorem over_undoes (a b c : Dim) : a.over b = c ↔ a = c.times b := by
  simp only [Dim.ext_iff, times, over]; omega

/-! ### Powers and roots -/

theorem power_zero (a : Dim) : a.power 0 = none := by ext <;> simp [power, none]
theorem power_one (a : Dim) : a.power 1 = a := by ext <;> simp [power]

theorem power_minus_one (a : Dim) : a.power (-1) = none.over a := by
  ext <;> simp only [power, over, none] <;> omega

theorem power_add (a : Dim) (n m : Int) : a.power (n + m) = (a.power n).times (a.power m) := by
  ext <;> simp only [power, times, Int.mul_add]

theorem power_mul (a : Dim) (n m : Int) : a.power (n * m) = (a.power n).power m := by
  ext <;> simp only [power, Int.mul_assoc]

theorem times_power (a b : Dim) (n : Int) : (a.times b).power n = (a.power n).times (b.power n) := by
  ext <;> simp only [power, times, Int.add_mul]

/-- A root exists just when something times itself is the dimension, and then it is that -/
theorem root_iff (a r : Dim) : a.root = some r ↔ r.times r = a := by
  unfold root
  split
  · simp only [Option.some.injEq, Dim.ext_iff, times]; omega
  · simp only [reduceCtorEq, false_iff, Dim.ext_iff, times]; omega

/-- So no dimension has two roots -/
theorem root_unique (r s : Dim) (same : r.times r = s.times s) : r = s := by
  simp only [Dim.ext_iff, times] at *; omega

theorem root_of_square (a : Dim) : (a.power 2).root = some a := by
  rw [root_iff]; ext <;> simp only [power, times] <;> omega

/-- The root of a product is the product of the roots, where those exist. `(2mm * 8mm).sqrt()` shows that it can exist without them -/
theorem root_times (a b r s : Dim) (ha : a.root = some r) (hb : b.root = some s) :
    (a.times b).root = some (r.times s) := by
  rw [root_iff] at *; subst ha hb; ext <;> simp only [times] <;> omega

theorem root_of_product_alone : ∃ a b : Dim, a.root = .none ∧ b.root = .none ∧ (a.times b).root ≠ .none :=
  ⟨⟨1, 0, 0, 0, 0⟩, ⟨1, 0, 0, 0, 0⟩, by decide⟩

end Dim

/-! ### Expressions -/

/-- A product or quotient of values, with its brackets -/
inductive Tree where
  | leaf (d : Dim)
  | times (a b : Tree)
  | over (a b : Tree)

namespace Tree

/-- The type of an expression -/
def type : Tree → Dim
  | leaf d => d
  | times a b => a.type.times b.type
  | over a b => a.type.over b.type

/-- The values above and below the line, once all brackets are gone -/
def parts : Tree → List Dim × List Dim
  | leaf d => ([d], [])
  | times a b => (a.parts.1 ++ b.parts.1, a.parts.2 ++ b.parts.2)
  | over a b => (a.parts.1 ++ b.parts.2, a.parts.2 ++ b.parts.1)

end Tree

/-- The product of a list -/
def all (ds : List Dim) : Dim := ds.foldr Dim.times Dim.none

theorem all_append (a b : List Dim) : all (a ++ b) = (all a).times (all b) := by
  induction a with
  | nil => simp only [all, List.nil_append, List.foldr]; ext <;> simp [Dim.times, Dim.none]
  | cons d ds ih =>
    simp only [all, List.cons_append, List.foldr] at *; rw [ih, Dim.times_assoc]

theorem all_perm {a b : List Dim} (same : a.Perm b) : all a = all b := by
  induction same with
  | nil => rfl
  | cons d _ ih => simp only [all, List.foldr] at *; rw [ih]
  | swap d e ds =>
    simp only [all, List.foldr]; rw [← Dim.times_assoc, ← Dim.times_assoc, Dim.times_comm e d]
  | trans _ _ first second => rw [first, second]

theorem type_is (t : Tree) : t.type = (all t.parts.1).over (all t.parts.2) := by
  induction t with
  | leaf d => simp only [Tree.type, Tree.parts, all, List.foldr]; ext <;> simp [Dim.times, Dim.over, Dim.none]
  | times a b ha hb =>
    simp only [Tree.type, Tree.parts, all_append, ha, hb]; ext <;> simp only [Dim.times, Dim.over] <;> omega
  | over a b ha hb =>
    simp only [Tree.type, Tree.parts, all_append, ha, hb]; ext <;> simp only [Dim.times, Dim.over] <;> omega

/-- **Brackets and the order of factors do not change the type.** Two expressions with the same values above and below the line have one type -/
theorem brackets_do_not_matter (s t : Tree)
    (above : s.parts.1.Perm t.parts.1) (below : s.parts.2.Perm t.parts.2) : s.type = t.type := by
  rw [type_is, type_is, all_perm above, all_perm below]

/-! ### Angles -/

/-- An angle, and what has no angle in it -/
def angle : Dim := ⟨0, 0, 0, 0, 1⟩

/-- **An angle never turns into a number on the way.** Values without an angle give one without, by any products and quotients, so
`2mm * 90deg` is no length -/
theorem no_angle_from_none (t : Tree) (above : ∀ d ∈ t.parts.1, d.angle = 0) (below : ∀ d ∈ t.parts.2, d.angle = 0) :
    t.type.angle = 0 := by
  have none_of (ds : List Dim) (h : ∀ d ∈ ds, d.angle = 0) : (all ds).angle = 0 := by
    induction ds with
    | nil => rfl
    | cons d ds ih =>
      simp only [all, List.foldr, Dim.times] at *
      have := h d (by simp); have := ih fun e he => h e (by simp [he]); omega
  rw [type_is]; simp only [Dim.over, none_of _ above, none_of _ below]; omega

/-- A power of an angle beside anything without one is free of angles only for the power zero -/
theorem angle_stays (d : Dim) (n : Int) (plain : d.angle = 0) : (d.times (angle.power n)).angle = 0 ↔ n = 0 := by
  simp only [Dim.times, Dim.power, angle, plain]; omega

/-- A root of a dimension with an angle has one too, and one without has none -/
theorem angle_of_root (a r : Dim) (h : a.root = some r) : r.angle = 0 ↔ a.angle = 0 := by
  rw [Dim.root_iff] at h; subst h; simp only [Dim.times]; omega

end Units
