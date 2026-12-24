/-!
The bent arm of `snap_fit` in `cad/joint_snap.blood` and `snap_latch` in `cad/joint_latch.blood`: a straight beam that is held at one
end and pushed at one place

Lengths are in mm and forces in N, so a stress is in N/mm², which is MPa. Every number has its unit in its type, and a sum of a length
and a force does not compile. `α` is any ordered field, such as the real numbers or the rationals
-/

open Lean.Grind

namespace Proofs.Beam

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

/-! ### The formulas of the program -/

/-- `strain` in `snap_fit` and `snap_latch`: 1.5 thickness times way over length squared -/
def strain (thick out long : Length α) : Share α :=
  (num (3 : α) / num (2 : α) * thick * out / (long * long)).as
/-- `force` in `snap_latch` -/
def force (b : Bar α) (out long : Length α) : Force α :=
  (b.modulus * b.wide * b.thick * b.thick * b.thick * out / (num (4 : α) * long * long * long)).as
/-- `tab_force` there, for a push at `to` -/
def tabForce (b : Bar α) (out long to : Length α) : Force α :=
  (force b out long * num (2 : α) * long / ((num (3 : α) * to).as - long : Length α)).as
/-- `swing` there, for a push at `to` -/
def swing (out long to : Length α) : Length α :=
  (num (2 : α) * out * to * to * to / (long * long * ((num (3 : α) * to).as - long : Length α))).as
/-- How far `SnapBend.at` moves the middle of the beam at `x`, up to the push at `to` -/
def snapBend (out long to x : Length α) : Length α :=
  (out / (long * long * ((num (3 : α) * to).as - long : Length α)) * x * x * ((num (3 : α) * to).as - x : Length α)).as
/-- And past `to` -/
def snapBendPast (out long to x : Length α) : Length α :=
  snapBend out long to to
    + (num (3 : α) * (out / (long * long * ((num (3 : α) * to).as - long : Length α))) * to * to * (x - to)).as

/-! ### The curve is the one of a beam -/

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
  simp only [Bar.gives, Bar.gives_past, Bar.stress, moment, Bar.inertia, strain, force, tabForce, swing, snapBend, snapBendPast,
    add_n, sub_n, mul_n, div_n, num_n, as_n] at *)

/-- What a fraction is, for each number that a formula divides by -/
theorem inverses (b : Bar α) (hb : b.Real) (long : Length α) (hl : 0 < long.n) :
    b.thick.n * b.thick.n⁻¹ = 1 ∧ b.wide.n * b.wide.n⁻¹ = 1 ∧ b.modulus.n * b.modulus.n⁻¹ = 1 ∧ long.n * long.n⁻¹ = 1
    ∧ (2 : α) * 2⁻¹ = 1 ∧ (4 : α) * 4⁻¹ = 1 ∧ (6 : α) * 6⁻¹ = 1 ∧ (12 : α) * 12⁻¹ = 1 := by
  obtain ⟨ht, hw, hm⟩ := hb
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> apply Field.mul_inv_cancel <;> grind

/-- Turns every fraction into a product -/
macro "products" : tactic => `(tactic|
  simp only [Field.div_eq_mul_inv, Field.inv_mul, Field.inv_inv] at *)

/-- **7.** The curve follows the law of a beam: it starts level at the held end, and its second derivative times stiffness is
the moment. It leaves the place of the push at the angle that the straight rest goes on with -/
theorem bends (b : Bar α) (hb : b.Real) (f : Force α) (to : Length α) : ∃ curve : List α,
    (∀ x : Length α, value curve x.n = (b.gives f to x).n)
    ∧ value curve 0 = 0 ∧ value (derived curve) 0 = 0
    ∧ (∀ x : Length α, b.modulus.n * b.inertia.n * value (derived (derived curve)) x.n = (moment f to x).n)
    ∧ (∀ x : Length α, (b.gives_past f to x).n = (b.gives f to to).n + value (derived curve) to.n * (x.n - to.n)) := by
  obtain ⟨t, w, m, _, two, four, sixth, twelve⟩ := inverses b hb ⟨1⟩ (by grind)
  refine ⟨[0, 0, 3 * to.n * (f.n / (6 * b.modulus.n * b.inertia.n)), -(f.n / (6 * b.modulus.n * b.inertia.n))], ?_, ?_, ?_, ?_, ?_⟩ <;>
    (try intro x) <;> simp only [value, derived, derived.go] <;> plain <;> products <;> grind

/-- **7.** The force of `snap_latch` moves the nose out by just as much as asked -/
theorem force_right (b : Bar α) (hb : b.Real) (out long : Length α) (hl : 0 < long.n) :
    b.gives (force b out long) long long = out := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  ext; plain; products; grind

/-- **7.** `strain` is the strain in the outer fiber at the held end, by Hooke's law -/
theorem strain_right (b : Bar α) (hb : b.Real) (out long : Length α) (hl : 0 < long.n) :
    (b.stress (force b out long) long ⟨0⟩ / b.modulus).as = strain b.thick out long := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  ext; plain; products; grind

/-! ### A finger that pulls farther out than the nose, at `to` -/

/-- **7.** `tab_force` moves the nose out by as much as asked, from a push at the tab -/
theorem tab_right (b : Bar α) (hb : b.Real) (out long to : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    b.gives (tabForce b out long to) to long = out := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  ext; plain; products; grind

/-- **7.** `SnapBend.at` draws the beam that this force bends, on both sides of the push -/
theorem bend_right (b : Bar α) (hb : b.Real) (out long to x : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    b.gives (tabForce b out long to) to x = snapBend out long to x
    ∧ b.gives_past (tabForce b out long to) to x = snapBendPast out long to x := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  constructor <;> ext <;> plain <;> products <;> grind

/-- **7.** `swing` is how far the place of that push goes out -/
theorem swing_right (b : Bar α) (hb : b.Real) (out long to : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    b.gives (tabForce b out long to) to to = swing out long to := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  ext; plain; products; grind

/-- The strain at the held end from that push -/
def tabStrain (b : Bar α) (out long to : Length α) : Share α := (b.stress (tabForce b out long to) to ⟨0⟩ / b.modulus).as

/-- What that strain is, compared with the one that the program reports -/
theorem tab_strain (b : Bar α) (hb : b.Real) (out long to : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    (tabStrain b out long to).n * (3 * to.n - long.n) = (strain b.thick out long).n * (2 * to.n) := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  simp only [tabStrain]; plain; products; grind

/-- What is left of an order after a division -/
theorem le_of_times {a c k : α} (hk : 0 < k) (h : a * k ≤ c * k) : a ≤ c := by
  apply Classical.byContradiction
  intro n
  have : 0 < (a - c) * k := OrderedRing.mul_pos (by grind) hk
  grind

theorem strain_pos (thick out long : Length α) (ht : 0 < thick.n) (ho : 0 < out.n) (hl : 0 < long.n) :
    0 < (strain thick out long).n := by
  have l : 0 < long.n⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr hl
  have two : 0 < (2 : α)⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr (by grind)
  plain; products
  have a := OrderedRing.mul_pos (OrderedRing.mul_pos ht ho) (OrderedRing.mul_pos l l)
  have := OrderedRing.mul_pos a two
  grind

/-- **7.** A finger at the nose, at the end of the tab or anywhere between never strains the arm more than `Joint.strain` says -/
theorem never_more_strain (b : Bar α) (hb : b.Real) (out long to : Length α) (ho : 0 < out.n) (hl : 0 < long.n)
    (far : long.n ≤ to.n) : (tabStrain b out long to).n ≤ (strain b.thick out long).n := by
  have p := strain_pos b.thick out long hb.thick ho hl
  have e := tab_strain b hb out long to hl far
  apply le_of_times (k := 3 * to.n - long.n) (by grind)
  rw [e]
  have : 0 ≤ (strain b.thick out long).n * (to.n - long.n) := OrderedRing.mul_nonneg (by grind) (by grind)
  grind

/-- **7.** A pull right behind the nose needs `force` -/
theorem force_at_nose (b : Bar α) (hb : b.Real) (out long : Length α) (hl : 0 < long.n) :
    tabForce b out long long = force b out long := by
  obtain ⟨t, w, m, l, two, four, sixth, twelve⟩ := inverses b hb long hl
  have r : (3 * long.n - long.n) * (3 * long.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  ext; plain; products; grind

/-- **7.** Farther out it needs less, so a finger between nose and tab needs a force between `tab_force` and `force` -/
theorem force_falls (b : Bar α) (hb : b.Real) (out long near to : Length α) (ho : 0 < out.n) (hl : 0 < long.n)
    (far : long.n ≤ near.n) (farther : near.n ≤ to.n) :
    (tabForce b out long to).n ≤ (tabForce b out long near).n := by
  have f : 0 < (force b out long).n := by
    obtain ⟨ht, hw, hm⟩ := hb
    have l : 0 < long.n⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr hl
    have four : 0 < (4 : α)⁻¹ := (Field.IsOrdered.inv_pos_iff).mpr (by grind)
    plain; products
    exact OrderedRing.mul_pos (OrderedRing.mul_pos (OrderedRing.mul_pos (OrderedRing.mul_pos (OrderedRing.mul_pos hm hw) ht) ht) ht |>
      fun h => OrderedRing.mul_pos h ho) (OrderedRing.mul_pos (OrderedRing.mul_pos (OrderedRing.mul_pos four l) l) l)
  have product (to : Length α) (h : long.n ≤ to.n) :
      (tabForce b out long to).n * (3 * to.n - long.n) = (force b out long).n * 2 * long.n := by
    have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
    simp only [tabForce, mul_n, div_n, sub_n, as_n, num_n, Field.div_eq_mul_inv]; grind
  have a := product near far
  have c := product to (by grind)
  have pos : 0 < (force b out long).n * 2 * long.n := OrderedRing.mul_pos (OrderedRing.mul_pos f (by grind)) hl
  have near_pos : 0 ≤ (tabForce b out long near).n := by
    apply le_of_times (k := 3 * near.n - long.n) (by grind)
    grind
  apply le_of_times (k := 3 * to.n - long.n) (by grind)
  have : 0 ≤ (tabForce b out long near).n * (to.n - near.n) := OrderedRing.mul_nonneg near_pos (by grind)
  grind

/-! ### Where the arm goes for a push at any place of the tab

`JointLatch.check_way` moves the arm for a push at its nose and for one at the end of its tab. These two leave out nothing -/

/-- `snapBend` times what it is divided by -/
theorem bend_product (out long to x : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    (snapBend out long to x).n * (long.n * long.n * (3 * to.n - long.n)) = out.n * (x.n * x.n) * (3 * to.n - x.n) := by
  have l : long.n * long.n⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  plain; products; grind
theorem past_product (out long to x : Length α) (hl : 0 < long.n) (far : long.n ≤ to.n) :
    (snapBendPast out long to x).n * (long.n * long.n * (3 * to.n - long.n)) = out.n * (to.n * to.n) * (3 * x.n - to.n) := by
  have l : long.n * long.n⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  have r : (3 * to.n - long.n) * (3 * to.n - long.n)⁻¹ = 1 := Field.mul_inv_cancel (by grind)
  plain; products; grind

/-- What is left of an order between two fractions -/
theorem le_of_cross {p q u v k d e : α} (hk : 0 < k) (hd : 0 < d) (he : 0 < e) (hp : p * (k * d) = u) (hq : q * (k * e) = v)
    (h : u * e ≤ v * d) : p ≤ q := by
  apply le_of_times (OrderedRing.mul_pos hk (OrderedRing.mul_pos hd he))
  have a : p * (k * (d * e)) = u * e := by rw [← hp]; grind
  have b : q * (k * (d * e)) = v * d := by rw [← hq]; grind
  rw [a, b]; exact h

/-- **7.** Between wall and nose, no push at the tab moves the arm out farther than the push at the nose -/
theorem arm_covered (out long to x : Length α) (ho : 0 < out.n) (hl : 0 < long.n) (far : long.n ≤ to.n) (upto : x.n ≤ long.n) :
    (snapBend out long to x).n ≤ (snapBend out long long x).n := by
  refine le_of_cross (OrderedRing.mul_pos hl hl) (by grind) (by grind) (bend_product out long to x hl far)
    (bend_product out long long x hl (by grind)) ?_
  have sq : 0 ≤ x.n * x.n := by
    rcases (show 0 ≤ x.n ∨ 0 ≤ -x.n by grind) with h | h
    · exact OrderedRing.mul_nonneg h h
    · have := OrderedRing.mul_nonneg h h; grind
  have : 0 ≤ out.n * (x.n * x.n) * ((to.n - long.n) * (long.n - x.n)) :=
    OrderedRing.mul_nonneg (OrderedRing.mul_nonneg (by grind) sq) (OrderedRing.mul_nonneg (by grind) (by grind))
  grind

/-- **7.** Past the nose, a push farther out moves the arm out farther, wherever one looks before that push -/
theorem tab_covered (out long to far x : Length α) (ho : 0 < out.n) (hl : 0 < long.n) (near : long.n ≤ to.n) (farther : to.n ≤ far.n)
    (from_nose : long.n ≤ x.n) :
    (snapBend out long to x).n ≤ (snapBend out long far x).n := by
  refine le_of_cross (OrderedRing.mul_pos hl hl) (by grind) (by grind) (bend_product out long to x hl near)
    (bend_product out long far x hl (by grind)) ?_
  have : 0 ≤ out.n * (x.n * x.n) * ((far.n - to.n) * (x.n - long.n)) :=
    OrderedRing.mul_nonneg (OrderedRing.mul_nonneg (by grind) (OrderedRing.mul_nonneg (by grind) (by grind)))
      (OrderedRing.mul_nonneg (by grind) (by grind))
  grind

/-- **7.** And also where the arm goes on straight past the nearer push -/
theorem tab_covered_past (out long to far x : Length α) (ho : 0 < out.n) (hl : 0 < long.n) (near : long.n ≤ to.n) (past : to.n ≤ x.n)
    (inside : x.n ≤ far.n) :
    (snapBendPast out long to x).n ≤ (snapBend out long far x).n := by
  have here : (snapBendPast out long to x).n ≤ (snapBend out long x x).n := by
    refine le_of_cross (OrderedRing.mul_pos hl hl) (by grind) (by grind) (past_product out long to x hl near)
      (bend_product out long x x hl (by grind)) ?_
    -- twice the way of `x`, less that of `to`, has `x - to` in it, and what is left falls with `long`, which is at most `to`
    have a : 0 ≤ (x.n - to.n) * (to.n - long.n) * (2 * x.n * x.n + 2 * to.n * x.n - to.n * to.n) := by
      refine OrderedRing.mul_nonneg (OrderedRing.mul_nonneg (by grind) (by grind)) ?_
      have := OrderedRing.mul_nonneg (show 0 ≤ to.n by grind) (show 0 ≤ x.n - to.n by grind)
      have := OrderedRing.mul_nonneg (show 0 ≤ x.n by grind) (show 0 ≤ x.n by grind)
      have := OrderedRing.mul_nonneg (show 0 ≤ to.n by grind) (show 0 ≤ to.n by grind)
      grind
    have c : 0 ≤ (x.n - to.n) * (x.n - to.n) * (to.n * (4 * x.n - to.n)) :=
      OrderedRing.mul_nonneg (OrderedRing.mul_nonneg (by grind) (by grind)) (OrderedRing.mul_nonneg (by grind) (by grind))
    have := OrderedRing.mul_nonneg (show 0 ≤ out.n by grind) (show 0 ≤ (x.n - to.n) * (to.n - long.n) * (2 * x.n * x.n + 2 * to.n * x.n - to.n * to.n)
      + (x.n - to.n) * (x.n - to.n) * (to.n * (4 * x.n - to.n)) by grind)
    grind
  have there := tab_covered out long x far x ho hl (by grind) inside (by grind)
  grind

end Order
end Proofs.Beam
