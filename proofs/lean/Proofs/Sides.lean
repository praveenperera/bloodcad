import Proofs.Ties

/-!
`exact_side_of_plane` and `exact_side_of_line` of `kernel/exact.rs`, with every rounded step

What `Proofs/Ties.lean` says about exact numbers holds for the program: the lists of floats stand for just these numbers, and
nothing overflows. It needs numbers that are not too large and not too small, see `Good`
-/

namespace Proofs.Sides
open Proofs.Float Proofs.Nudge Proofs.Ties

/-- A list of parts that stands for `x`, with all sizes together at most `2 ^ p` -/
structure Holds (i p : Int) (n : Nat) (l : List Rat) (x : Rat) : Prop where
  is : sum l = x
  ok : Ok i (two (p - 2)) n l

theorem Holds.sizes {i p : Int} {n : Nat} {l : List Rat} {x : Rat} (h : Holds i p n l x) : size l ≤ two p := by
  have := h.ok.sizes (Rat.le_of_lt (two_pos _))
  rwa [show (4 : Rat) = two 2 by decide +kernel, ← two_add, show 2 + (p - 2) = p by omega] at this

theorem part_size {x : Rat} : ∀ {l : List Rat}, x ∈ l → x.abs ≤ size l
  | y :: l, h => by
    have := size_nonneg l; have := abs0 y
    rcases List.mem_cons.mp h with rfl | h <;> simp only [size]
    · grind
    · have := part_size h; grind

theorem Holds.parts {i p : Int} {n : Nat} {l : List Rat} {x : Rat} (h : Holds i p n l x) (hp : p ≤ 300) :
    ∀ y ∈ l, Fl y ∧ Mul i y ∧ y.abs ≤ two 300 := fun y hy =>
  ⟨(h.ok.float y hy).1, h.ok.mul y hy, Rat.le_trans (part_size hy) (Rat.le_trans h.sizes (two_le hp))⟩

theorem Holds.mono {i p q : Int} {n m : Nat} {l : List Rat} {x : Rat} (h : Holds i p n l x) (hp : p ≤ q) (hn : n ≤ m) :
    Holds i q m l x := ⟨h.is, h.ok.mono (two_le (by omega)) hn⟩

theorem Holds.zero {i p : Int} {n : Nat} : Holds i p n [] 0 := ⟨rfl, Ok.nil⟩

theorem Holds.sign {i p : Int} {n : Nat} {l : List Rat} {x : Rat} (h : Holds i p n l x) : Float.sign l = signOf x := by
  rw [← h.is]; exact h.ok.sign_ok

section
variable {R : Rat → Option Rat} (h : Rounding R)
include h

theorem Holds.plus {i p : Int} {n m : Nat} {a b : List Rat} {x y : Rat} (ha : Holds i p n a x) (hb : Holds i p m b y)
    (hp : p ≤ 300) (hn : n + m ≤ 2 ^ 40) : ∃ out, Float.plus R a b = some out ∧ Holds i (p + 3) (n + m) out (x + y) := by
  have hb' := hb.ok.count
  obtain ⟨out, run, s, o⟩ := Ok.plus_ok h (v := two (p + 1)) (two_le (by omega)) b (ha.ok.mono (two_le (by omega)) (Nat.le_refl _))
    (fun y hy => ⟨(hb.ok.float y hy).1, hb.ok.mul y hy⟩) (by omega) (by
      have := sum_size a; have := ha.sizes; have := hb.sizes
      rw [two_add, show two 1 = 2 by decide +kernel]; grind)
  exact ⟨out, run, by rw [s, ha.is, hb.is], by rw [show p + 3 - 2 = p + 1 by omega]; exact o.mono Rat.le_refl (by omega)⟩

theorem Holds.minus {i p : Int} {n m : Nat} {a b : List Rat} {x y : Rat} (ha : Holds i p n a x) (hb : Holds i p m b y)
    (hp : p ≤ 300) (hn : n + m ≤ 2 ^ 40) : ∃ out, Float.minus R a b = some out ∧ Holds i (p + 3) (n + m) out (x - y) := by
  have hb' := hb.ok.count
  obtain ⟨out, run, s, o⟩ := Ok.minus_ok h (v := two (p + 1)) (two_le (by omega)) b (ha.ok.mono (two_le (by omega)) (Nat.le_refl _))
    (fun y hy => ⟨(hb.ok.float y hy).1, hb.ok.mul y hy⟩) (by omega) (by
      have := sum_size a; have := ha.sizes; have := hb.sizes
      rw [two_add, show two 1 = 2 by decide +kernel]; grind)
  exact ⟨out, run, by rw [s, ha.is, hb.is], by rw [show p + 3 - 2 = p + 1 by omega]; exact o.mono Rat.le_refl (by omega)⟩

/-- `a.times(b)` -/
theorem Holds.times {i j p q : Int} {n m : Nat} {a b : List Rat} {x y : Rat} (ha : Holds i p n a x) (hb : Holds j q m b y)
    (hi : least ≤ i) (hj : least ≤ j) (i0 : i ≤ 300) (j0 : j ≤ 300) (hij : least ≤ i + j) (hp : p ≤ 300) (hq : q ≤ 300)
    (hn : 2 * n * m ≤ 2 ^ 40) :
    ∃ out, Float.times R [] b a = some out ∧ Holds (i + j) (p + q + 4) (2 * n * m) out (x * y) := by
  have c : 2 * a.length * b.length ≤ 2 * n * m := Nat.mul_le_mul (Nat.mul_le_mul_left 2 ha.ok.count) hb.ok.count
  obtain ⟨out, run, s, o⟩ := Ok.times_ok h hi hj i0 j0 hij (v := two (p + q + 2)) (two_le (by omega)) (hb.parts hq) a
    (Ok.nil (n := 0)) (ha.parts hp) (by omega) (by
      have := size_nonneg a; have := ha.sizes; have := hb.sizes; have := size_nonneg b
      have u := Rat.mul_le_mul_of_nonneg_right ha.sizes (size_nonneg b)
      have v := Rat.mul_le_mul_of_nonneg_left hb.sizes (Rat.le_of_lt (two_pos p))
      have w := Rat.mul_pos (two_pos p) (two_pos q)
      rw [two_add, two_add, show two 2 = 4 by decide +kernel]
      simp only [sum, Rat.abs_zero]; grind)
  refine ⟨out, run, by rw [s, ha.is, hb.is]; simp only [sum]; grind, ?_⟩
  rw [show p + q + 4 - 2 = p + q + 2 by omega]; exact o.mono Rat.le_refl (by omega)

/-- What is asked of every coordinate, and of every number of a push: a float of 2^20 mm at most, `REACH` is a bit less, and a
multiple of `2 ^ -358`, so that the product of three of them loses no bit below the smallest float -/
def Good (x : Rat) : Prop := Fl x ∧ Mul (-358) x ∧ x.abs ≤ two 20

omit h in
/-- Any float that is zero or at least `2 ^ -305`, which is about 1.5e-92, is good at the lower end -/
theorem good_of_size {x : Rat} (f : Fl x) (s : x = 0 ∨ two (-305) ≤ x.abs) (b : x.abs ≤ two 20) : Good x := by
  refine ⟨f, ?_, b⟩
  rcases s with rfl | s
  · exact Mul.zero _
  · obtain ⟨m, e, _, l, u, rfl⟩ := f
    refine Mul.mono (d := -358) (e := e) ?_ ⟨m, rfl⟩
    refine Int.not_lt.mp fun c => ?_
    rw [abs_int] at s
    have : ((m.natAbs : Int) : Rat) ≤ ((2 ^ 53 : Int) : Rat) := Rat.intCast_le_intCast.mpr (by omega)
    have := Rat.mul_le_mul_of_nonneg_right this (Rat.le_of_lt (two_pos e))
    rw [← two_nat, ← two_add] at this
    have := two_le (show ((53 : Nat) : Int) + e ≤ -306 by omega)
    have := two_pos (-306)
    have : two (-305) = 2 * two (-306) := by rw [show (-305 : Int) = 1 + -306 by decide, two_add, show two 1 = 2 by decide +kernel]
    grind

theorem between_holds {a b : Rat} (ha : Good a) (hb : Good b) :
    ∃ out, between R a b = some out ∧ Holds (-358) 23 2 out (a - b) := by
  obtain ⟨out, run, s, o⟩ := between_ok h (v := two 20) (two_le (by decide)) ha.1 hb.1 ha.2.1 hb.2.1 ha.2.2 hb.2.2
  exact ⟨out, run, s, by rwa [show two (23 - 2) = 2 * two 20 by decide +kernel]⟩
end

/-- `Expansion3` -/
abbrev Lists := V3 (List Rat)

def Good3 (p : V3 Rat) : Prop := Good p.x ∧ Good p.y ∧ Good p.z

/-- `Expansion3::between` -/
def between3 (R : Rat → Option Rat) (a b : V3 Rat) : Option Lists := do
  let x ← between R a.x b.x
  let y ← between R a.y b.y
  let z ← between R a.z b.z
  return ⟨x, y, z⟩

/-- `b.y.times(&c.z).minus(&b.z.times(&c.y))` and the like -/
def crossed (R : Rat → Option Rat) (a b c d : List Rat) : Option (List Rat) := do
  minus R (← times R [] b a) (← times R [] d c)

/-- `Expansion3::triple` -/
def tripled (R : Rat → Option Rat) (a b c : Lists) : Option (List Rat) := do
  let x ← times R [] a.x (← crossed R b.y c.z b.z c.y)
  let y ← times R [] a.y (← crossed R b.z c.x b.x c.z)
  let z ← times R [] a.z (← crossed R b.x c.y b.y c.x)
  plus R (← plus R x y) z

/-- `Arm` -/
structure Arms where
  at_ : Lists
  push : Lists
  aside : Lists

/-- `Arm::between` -/
def Arms.between (R : Rat → Option Rat) (a b : Nudged) : Option Arms := do
  let at_ ← between3 R a.at_ b.at_
  let push ← between3 R a.push b.push
  let aside ← between3 R a.aside b.aside
  return ⟨at_, push, aside⟩

/-- `Arm::part` -/
def Arms.part (a : Arms) (aside step : Bool) : Lists := if aside then a.aside else if step then a.push else a.at_

/-- One round of the loops of `volume_term` -/
def picked (R : Rat → Option Rat) (u v w : Arms) (p : Nat × Nat) : Option (List Rat) :=
  let part (a : Arms) (i : Nat) := a.part (p.1 == i) (bit p.2 i)
  tripled R (part u 0) (part v 1) (part w 2)

/-- `volume_term`, from what is added up so far -/
def termed (R : Rat → Option Rat) (u v w : Arms) (so_far : List Rat) : List (Nat × Nat) → Option (List Rat)
  | [] => some so_far
  | p :: ps => do termed R u v w (← plus R so_far (← picked R u v w p)) ps

/-- `find` and `or`: numbers are worked out one after the other until a sign is not zero -/
def firstOf : List (Option (List Rat)) → Option Int
  | [] => some 0
  | x :: l => do
    let s := sign (← x)
    if s ≠ 0 then some s else firstOf l

/-- `exact_side_of_plane` -/
def exactPlane (R : Rat → Option Rat) (a b c d : Nudged) : Option Int := do
  let u ← Arms.between R a d
  let v ← Arms.between R b d
  let w ← Arms.between R c d
  firstOf ((List.range 7).map fun term => termed R u v w [] (picks term))

/-- `cross` in `exact_side_of_line` -/
def flat (R : Rat → Option Rat) (a b : Lists) : Option (List Rat) := crossed R a.x b.y a.y b.x
/-- `both` in `exact_side_of_line` -/
def both (R : Rat → Option Rat) (x y : Option (List Rat)) : Option (List Rat) := do plus R (← x) (← y)

/-- `exact_side_of_line` -/
def exactLine (R : Rat → Option Rat) (a b p : Nudged) : Option Int := do
  let u ← Arms.between R b a
  let v ← Arms.between R p a
  firstOf [flat R u.at_ v.at_, both R (flat R u.push v.at_) (flat R u.at_ v.push), flat R u.push v.push,
    both R (flat R u.aside v.at_) (flat R u.at_ v.aside), both R (flat R u.aside v.push) (flat R u.push v.aside)]

/-- The lists of an arm stand for the exact ways between the corners -/
def Holds3 (l : Lists) (x : V3 Rat) : Prop := Holds (-358) 23 2 l.x x.x ∧ Holds (-358) 23 2 l.y x.y ∧ Holds (-358) 23 2 l.z x.z

structure Arms.For (l : Arms) (a : Arm) : Prop where
  at_ : Holds3 l.at_ a.at_
  push : Holds3 l.push a.push
  aside : Holds3 l.aside a.aside

structure Fine (p : Nudged) : Prop where
  at_ : Good3 p.at_
  push : Good3 p.push
  aside : Good3 p.aside

section
variable {R : Rat → Option Rat} (h : Rounding R)
include h

theorem between3_holds {a b : V3 Rat} (ha : Good3 a) (hb : Good3 b) : ∃ l, between3 R a b = some l ∧ Holds3 l (a.minus b) := by
  obtain ⟨x, rx, hx⟩ := between_holds h ha.1 hb.1
  obtain ⟨y, ry, hy⟩ := between_holds h ha.2.1 hb.2.1
  obtain ⟨z, rz, hz⟩ := between_holds h ha.2.2 hb.2.2
  exact ⟨⟨x, y, z⟩, by simp [between3, rx, ry, rz], hx, hy, hz⟩

theorem arms_for {a b : Nudged} (ha : Fine a) (hb : Fine b) : ∃ l, Arms.between R a b = some l ∧ l.For (.between a b) := by
  obtain ⟨x, rx, hx⟩ := between3_holds h ha.at_ hb.at_
  obtain ⟨y, ry, hy⟩ := between3_holds h ha.push hb.push
  obtain ⟨z, rz, hz⟩ := between3_holds h ha.aside hb.aside
  exact ⟨⟨x, y, z⟩, by simp [Arms.between, rx, ry, rz], hx, hy, hz⟩

omit h in
theorem Arms.For.part {l : Arms} {a : Arm} (f : l.For a) (aside step : Bool) : Holds3 (l.part aside step) (a.part aside step) := by
  cases aside <;> cases step <;> simp only [Arms.part, Arm.part] <;> first | exact f.at_ | exact f.push | exact f.aside

theorem crossed_holds {a b c d : List Rat} {x y z w : Rat} (ha : Holds (-358) 23 2 a x) (hb : Holds (-358) 23 2 b y)
    (hc : Holds (-358) 23 2 c z) (hd : Holds (-358) 23 2 d w) :
    ∃ out, crossed R a b c d = some out ∧ Holds (-716) 53 16 out (x * y - z * w) := by
  obtain ⟨p, rp, hp⟩ := ha.times h hb (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)
  obtain ⟨q, rq, hq⟩ := hc.times h hd (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)
  obtain ⟨o, ro, ho⟩ := hp.minus h hq (by decide) (by decide)
  exact ⟨o, by simp [crossed, rp, rq, ro], ho⟩

theorem tripled_holds {a b c : Lists} {x y z : V3 Rat} (ha : Holds3 a x) (hb : Holds3 b y) (hc : Holds3 c z) :
    ∃ out, tripled R a b c = some out ∧ Holds (-1074) 86 192 out (triple x y z) := by
  obtain ⟨p, rp, hp⟩ := crossed_holds h hb.2.1 hc.2.2 hb.2.2 hc.2.1
  obtain ⟨q, rq, hq⟩ := crossed_holds h hb.2.2 hc.1 hb.1 hc.2.2
  obtain ⟨r, rr, hr⟩ := crossed_holds h hb.1 hc.2.1 hb.2.1 hc.1
  obtain ⟨p', rp', hp'⟩ := hp.times h ha.1 (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)
  obtain ⟨q', rq', hq'⟩ := hq.times h ha.2.1 (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)
  obtain ⟨r', rr', hr'⟩ := hr.times h ha.2.2 (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide) (by decide)
  obtain ⟨s, rs, hs⟩ := hp'.plus h hq' (by decide) (by decide)
  obtain ⟨t, rt, ht⟩ := hs.plus h (hr'.mono (q := 53 + 23 + 4 + 3) (by decide) (Nat.le_refl _)) (by decide) (by decide)
  exact ⟨t, by simp [tripled, rp, rq, rr, rp', rq', rr', rs, rt], ht⟩

theorem termed_holds {u v w : Arms} {u' v' w' : Arm} (hu : u.For u') (hv : v.For v') (hw : w.For w') :
    ∀ (ps : List (Nat × Nat)) (k : Nat) (l : List Rat) (x : Rat), k + ps.length ≤ 12 → Holds (-1074) (86 + 3 * k) (192 * k) l x →
      ∃ out p n, termed R u v w l ps = some out ∧ Holds (-1074) p n out (x + sum (ps.map (pick u' v' w')))
  | [], k, l, x, _, hl => ⟨l, _, _, rfl, by simp only [List.map_nil, sum, Rat.add_zero]; exact hl⟩
  | p :: ps, k, l, x, hk, hl => by
    simp only [List.length_cons] at hk
    obtain ⟨t, rt, ht⟩ := tripled_holds h (hu.part (p.1 == 0) (bit p.2 0)) (hv.part (p.1 == 1) (bit p.2 1)) (hw.part (p.1 == 2) (bit p.2 2))
    obtain ⟨m, rm, hm⟩ := hl.plus h (ht.mono (q := 86 + 3 * k) (by omega) (Nat.le_refl _)) (by omega) (by omega)
    obtain ⟨o, q, n, ro, ho⟩ := termed_holds hu hv hw ps (k + 1) m _ (by omega) (hm.mono (by omega) (by omega))
    refine ⟨o, q, n, by simp [termed, picked, rt, rm, ro], ?_⟩
    have e : x + sum ((p :: ps).map (pick u' v' w')) = x + pick u' v' w' p + sum (ps.map (pick u' v' w')) := by
      simp only [List.map_cons, sum]; grind
    rw [e]; exact ho

/-- Each list of parts is worked out without a hitch and stands for the number beside it -/
inductive Match : List (Option (List Rat)) → List Rat → Prop where
  | nil : Match [] []
  | cons {o x l xs} : (∃ out i p n, o = some out ∧ Holds i p n out x) → Match l xs → Match (o :: l) (x :: xs)

omit h in
/-- A list of numbers that are worked out exactly gives the first sign that is not zero -/
theorem firstOf_is : ∀ {l : List (Option (List Rat))} {xs : List Rat}, Match l xs → firstOf l = some (first xs)
  | _, _, .nil => rfl
  | _, _, .cons ⟨out, i, p, n, run, hold⟩ rest => by
    have ih := firstOf_is rest
    have s := hold.sign
    simp only [firstOf, run, first, ih, s, Option.bind_eq_bind, Option.bind_some]
    split <;> rfl

/-- **`exact_side_of_plane` is right.** It gives the first sign that is not zero among the exact terms, and nothing overflows -/
theorem exact_plane {a b c d : Nudged} (ha : Fine a) (hb : Fine b) (hc : Fine c) (hd : Fine d) :
    exactPlane R a b c d = some (plane a b c d).answer := by
  obtain ⟨u, ru, hu⟩ := arms_for h ha hd
  obtain ⟨v, rv, hv⟩ := arms_for h hb hd
  obtain ⟨w, rw', hw⟩ := arms_for h hc hd
  have term (t : Nat) (ht : (picks t).length ≤ 12) :
      ∃ out i p n, termed R u v w [] (picks t) = some out ∧ Holds i p n out (volumeTerm (.between a d) (.between b d) (.between c d) t) := by
    obtain ⟨o, p, n, r, k⟩ := termed_holds h hu hv hw (picks t) 0 [] 0 (by omega) Holds.zero
    exact ⟨o, _, p, n, r, by rw [Rat.zero_add] at k; exact k⟩
  have := firstOf_is (l := (List.range 7).map fun term => termed R u v w [] (picks term))
    (xs := (plane a b c d).plain ++ (plane a b c d).aside)
    (.cons (term 0 (by decide)) (.cons (term 1 (by decide)) (.cons (term 2 (by decide)) (.cons (term 3 (by decide))
      (.cons (term 4 (by decide)) (.cons (term 5 (by decide)) (.cons (term 6 (by decide)) .nil)))))))
  simp only [exactPlane, ru, rv, rw', Option.bind_eq_bind, Option.bind_some]
  exact this

theorem flat_holds {a b : Lists} {x y : V3 Rat} (ha : Holds3 a x) (hb : Holds3 b y) :
    ∃ out, flat R a b = some out ∧ Holds (-716) 53 16 out (cross2 x y) := crossed_holds h ha.1 hb.2.1 ha.2.1 hb.1

theorem both_holds {a b c d : Lists} {x y z w : V3 Rat} (ha : Holds3 a x) (hb : Holds3 b y) (hc : Holds3 c z) (hd : Holds3 d w) :
    ∃ out i p n, both R (flat R a b) (flat R c d) = some out ∧ Holds i p n out (cross2 x y + cross2 z w) := by
  obtain ⟨p, rp, hp⟩ := flat_holds h ha hb
  obtain ⟨q, rq, hq⟩ := flat_holds h hc hd
  obtain ⟨o, ro, ho⟩ := hp.plus h hq (by decide) (by decide)
  exact ⟨o, _, _, _, by simp [both, rp, rq, ro], ho⟩

/-- **`exact_side_of_line` is right** in the same way -/
theorem exact_line {a b p : Nudged} (ha : Fine a) (hb : Fine b) (hp : Fine p) : exactLine R a b p = some (line a b p).answer := by
  obtain ⟨u, ru, hu⟩ := arms_for h hb ha
  obtain ⟨v, rv, hv⟩ := arms_for h hp ha
  have one {a b : Lists} {x y : V3 Rat} (ha : Holds3 a x) (hb : Holds3 b y) :
      ∃ out i p n, flat R a b = some out ∧ Holds i p n out (cross2 x y) :=
    let ⟨o, r, k⟩ := flat_holds h ha hb; ⟨o, _, _, _, r, k⟩
  have := firstOf_is (xs := (line a b p).plain ++ (line a b p).aside)
    (.cons (one hu.at_ hv.at_) (.cons (both_holds h hu.push hv.at_ hu.at_ hv.push) (.cons (one hu.push hv.push)
      (.cons (both_holds h hu.aside hv.at_ hu.at_ hv.aside) (.cons (both_holds h hu.aside hv.push hu.push hv.aside) .nil)))))
  simp only [exactLine, ru, rv, Option.bind_eq_bind, Option.bind_some]
  exact this

end
end Proofs.Sides
