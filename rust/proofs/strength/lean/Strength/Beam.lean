import Strength.Sums

/-!
The formulas that tests of the solver lean on: a straight bar of a rectangle that is held at one end or lies on two supports, and
what a groove leaves of it

Lengths are in mm and forces in N, so a stress is in N/mm², which is MPa. Every number has its unit in its type, and a sum of a length
and a force does not compile. `α` is any ordered field, such as the real numbers or the rationals. The law of the beam itself, which
leaves out shear and holds for thin bars and small movements, is taken and not proven
-/

open Lean.Grind

namespace Strength.Beam

/-- A number with a power of newtons and a power of millimeters -/
@[ext] structure Of (newton mm : Int) (α : Type) where
  n : α
deriving DecidableEq, Repr

abbrev Share := Of 0 0
abbrev Length := Of 0 1
abbrev Force := Of 1 0
abbrev Stress := Of 1 (-2)

variable {α : Type} [Field α]

instance {a b : Int} : Add (Of a b α) := ⟨fun p q => ⟨p.n + q.n⟩⟩
instance {a b : Int} : Sub (Of a b α) := ⟨fun p q => ⟨p.n - q.n⟩⟩
instance {a b c d : Int} : HMul (Of a b α) (Of c d α) (Of (a + c) (b + d) α) := ⟨fun p q => ⟨p.n * q.n⟩⟩
instance {a b c d : Int} : HDiv (Of a b α) (Of c d α) (Of (a - c) (b - d) α) := ⟨fun p q => ⟨p.n / q.n⟩⟩
/-- A plain number has no unit -/
def num (k : α) : Share α := ⟨k⟩
/-- The same number, once Lean has worked out that its unit is the one that is expected -/
def Of.as {a b c d : Int} (p : Of a b α) (_ : a = c := by decide) (_ : b = d := by decide) : Of c d α := ⟨p.n⟩

@[simp] theorem add_n {a b : Int} (p q : Of a b α) : (p + q).n = p.n + q.n := rfl
@[simp] theorem sub_n {a b : Int} (p q : Of a b α) : (p - q).n = p.n - q.n := rfl
@[simp] theorem mul_n {a b c d : Int} (p : Of a b α) (q : Of c d α) : (p * q).n = p.n * q.n := rfl
@[simp] theorem div_n {a b c d : Int} (p : Of a b α) (q : Of c d α) : (p / q).n = p.n / q.n := rfl
omit [Field α] in
@[simp] theorem num_n (k : α) : (num k).n = k := rfl
omit [Field α] in
@[simp] theorem as_n {a b c d : Int} (p : Of a b α) (h : a = c) (k : b = d) : (p.as h k : Of c d α).n = p.n := rfl

/-- The beam: how thick it is in the way that it bends, how wide across that, and how stiff its material is -/
structure Bar (α : Type) where
  thick : Length α
  wide : Length α
  modulus : Stress α

/-- The second moment of a rectangle -/
def Bar.inertia (b : Bar α) : Of 0 4 α := (b.wide * (b.thick * b.thick * b.thick) / num (12 : α)).as

/-- The moment `x` from the held end, for a push at `to` -/
def moment (f : Force α) (to x : Length α) : Of 1 1 α := (f * (to - x)).as

/-- The stress in the outer fiber there -/
def Bar.stress (b : Bar α) (f : Force α) (to x : Length α) : Stress α :=
  (moment f to x * (b.thick / num (2 : α)) / b.inertia).as

/-- How far the beam gives way at `x`, up to the place of the push. `bends` proves that this is the right curve -/
def Bar.gives (b : Bar α) (f : Force α) (to x : Length α) : Length α :=
  (f * (x * x) * ((num (3 : α) * to).as - x) / (num (6 : α) * b.modulus * b.inertia)).as

/-- And past the push, where nothing bends it and it goes on straight -/
def Bar.gives_past (b : Bar α) (f : Force α) (to x : Length α) : Length α :=
  b.gives f to to + (f * (to * to) / (num (2 : α) * b.modulus * b.inertia) * (x - to)).as

/-- A polynomial from its numbers, that of `x ^ 0` first -/
def value (p : List α) (x : α) : α := match p with
  | [] => 0
  | a :: rest => a + x * value rest x
/-- Its derivative, by the rule that `x ^ k` becomes `k x ^ (k - 1)` -/
def derived (p : List α) : List α := match p with
  | [] => []
  | _ :: rest => go 1 rest
where go (k : α) : List α → List α
  | [] => []
  | a :: rest => k * a :: go (k + 1) rest

section Order
variable [LE α] [LT α] [Std.LawfulOrderLT α] [Std.IsLinearOrder α] [OrderedRing α]

/-- A bar with a size and a stiffness -/
structure Bar.Real (b : Bar α) : Prop where
  thick : 0 < b.thick.n
  wide : 0 < b.wide.n
  modulus : 0 < b.modulus.n

macro "plain" : tactic => `(tactic|
  simp only [Bar.gives, Bar.gives_past, Bar.stress, moment, Bar.inertia, add_n, sub_n, mul_n, div_n, num_n, as_n] at *)
/-- Turns every fraction into a product -/
macro "products" : tactic => `(tactic| simp only [Field.div_eq_mul_inv, Field.inv_mul, Field.inv_inv] at *)

/-- What a fraction is, for each number that a formula divides by -/
theorem inverses (b : Bar α) (hb : b.Real) :
    b.thick.n * b.thick.n⁻¹ = 1 ∧ b.wide.n * b.wide.n⁻¹ = 1 ∧ b.modulus.n * b.modulus.n⁻¹ = 1
    ∧ (2 : α) * 2⁻¹ = 1 ∧ (6 : α) * 6⁻¹ = 1 ∧ (12 : α) * 12⁻¹ = 1 := by
  obtain ⟨ht, hw, hm⟩ := hb
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> apply Field.mul_inv_cancel <;> grind

/-- The curve follows the law of a beam: it starts level at the held end, and its second derivative times stiffness is
the moment. It leaves the place of the push at the angle that the straight rest goes on with -/
theorem bends (b : Bar α) (hb : b.Real) (f : Force α) (to : Length α) : ∃ curve : List α,
    (∀ x : Length α, value curve x.n = (b.gives f to x).n)
    ∧ value curve 0 = 0 ∧ value (derived curve) 0 = 0
    ∧ (∀ x : Length α, b.modulus.n * b.inertia.n * value (derived (derived curve)) x.n = (moment f to x).n)
    ∧ (∀ x : Length α, (b.gives_past f to x).n = (b.gives f to to).n + value (derived curve) to.n * (x.n - to.n)) := by
  obtain ⟨t, w, m, two, sixth, twelve⟩ := inverses b hb
  refine ⟨[0, 0, 3 * to.n * (f.n / (6 * b.modulus.n * b.inertia.n)), -(f.n / (6 * b.modulus.n * b.inertia.n))], ?_, ?_, ?_, ?_, ?_⟩ <;>
    (try intro x) <;> simp only [value, derived, derived.go] <;> plain <;> products <;> grind

/-- The stress in the outer fiber at the held end is `6 F L / (w h²)` -/
theorem stress_at_hold (b : Bar α) (hb : b.Real) (f : Force α) (long : Length α) :
    (b.stress f long ⟨0⟩).n = 6 * (f.n * long.n) / (b.wide.n * b.thick.n * b.thick.n) := by
  obtain ⟨t, w, m, two, sixth, twelve⟩ := inverses b hb
  plain; products; grind

/-- The movement of the end is `F L³ / (3 E I)` -/
theorem end_moves (b : Bar α) (hb : b.Real) (f : Force α) (long : Length α) :
    3 * b.modulus.n * b.inertia.n * (b.gives f long long).n = f.n * (long.n * long.n * long.n) := by
  obtain ⟨t, w, m, two, sixth, twelve⟩ := inverses b hb
  plain; products; grind

/-- A bar that lies on two supports and is pushed in the middle is two such arms, back to back: `F L³ / (48 E I)`, and the
stress `3 F L / (2 w h²)` -/
theorem on_two_supports (b : Bar α) (hb : b.Real) (f : Force α) (long : Length α) :
    48 * b.modulus.n * b.inertia.n * (b.gives ⟨f.n / 2⟩ ⟨long.n / 2⟩ ⟨long.n / 2⟩).n = f.n * (long.n * long.n * long.n)
    ∧ (b.stress ⟨f.n / 2⟩ ⟨long.n / 2⟩ ⟨0⟩).n * (2 * (b.wide.n * b.thick.n * b.thick.n)) = 3 * f.n * long.n := by
  obtain ⟨t, w, m, two, sixth, twelve⟩ := inverses b hb
  constructor <;> plain <;> products <;> grind

/-! ### Grooves

A groove leaves `left` of the thickness. The formulas take what is left as a bar of its own. A real groove has more stress at its
bottom than that, so they are a lower bound that a solver has to reach, and not the answer -/

/-- The bending stress of what is left -/
def grooved (moment wide left : α) : α := 6 * moment / (wide * left * left)

theorem grooved_grows (moment wide thick left : α) (hw : wide ≠ 0) (ht : thick ≠ 0) (hl : left ≠ 0) :
    grooved moment wide left = grooved moment wide thick * ((thick / left) * (thick / left)) := by
  have a := Field.mul_inv_cancel hw; have b := Field.mul_inv_cancel ht; have c := Field.mul_inv_cancel hl
  unfold grooved; products; grind

/-- A plate that is pulled in its middle, with a groove from one side: what is left lies off the line of the pull, so it bends as
well. The largest stress is the pull over what is left, times `1 + 3 (thick - left) / left` -/
theorem pulled_beside_a_groove (pull wide thick left : α) (hw : wide ≠ 0) (hl : left ≠ 0) (two : (2 : α) ≠ 0) :
    pull / (wide * left) + grooved (pull * ((thick - left) / 2)) wide left
      = pull / (wide * left) * (1 + 3 * (thick - left) / left) := by
  have a := Field.mul_inv_cancel hw; have b := Field.mul_inv_cancel hl; have c := Field.mul_inv_cancel two
  unfold grooved; products; grind

/-- With half of the plate left that is eight times the pull over the whole, not two -/
theorem half_left (pull wide thick : α) (hw : wide ≠ 0) (ht : thick ≠ 0) :
    pull / (wide * (thick / 2)) * (1 + 3 * (thick - thick / 2) / (thick / 2)) = 8 * (pull / (wide * thick)) := by
  have a := Field.mul_inv_cancel hw; have b := Field.mul_inv_cancel ht
  have c : (2 : α) * 2⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  products; grind

/-- A stress that grows evenly from the middle, `M y / I`, adds up to the moment `M`, for a cut of any shape in any number of strips -/
theorem even_stress_balances (cut : List ι) (area place : ι → α) (M I : α) (hI : I ≠ 0) (is : I = sum cut fun i => area i * place i * place i) :
    sum cut (fun i => area i * (M * place i / I) * place i) = M := by
  have i := Field.mul_inv_cancel hI
  have e : ∀ s, area s * (M * place s / I) * place s = M * I⁻¹ * (area s * place s * place s) := by intro s; products; grind
  rw [sum_congr _ _ _ fun s _ => e s, sum_times, ← is]; grind

end Order
end Strength.Beam
