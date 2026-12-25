import Proofs.Float.Expand

/-!
Sums, differences, products and the sign of an `Expansion` in `kernel/exact.rs` are exact

`Ok i v n l` is what the parts `l` keep up: floats that are not zero, each below the last bit of the next ones, multiples of `2 ^ i`,
none larger than `2 v`, and no more than `n` of them. The sizes are what keeps every step from overflowing
-/

namespace Proofs.Float

structure Ok (i : Int) (v : Rat) (n : Nat) (l : List Rat) : Prop where
  float : ∀ x ∈ l, Fl x ∧ x ≠ 0
  apart : Apart l
  mul : ∀ x ∈ l, Mul i x
  bound : ∀ x ∈ l, x.abs ≤ 2 * v
  count : l.length ≤ n

/-- The sizes of all parts together are at most twice the last one -/
theorem Ok.sizes {i : Int} {v : Rat} {n : Nat} {l : List Rat} (o : Ok i v n l) (v0 : 0 ≤ v) : size l ≤ 4 * v := by
  by_cases z : l = []
  · subst z; simp only [size]; grind
  · have := outweighs l i 0 (by grind) (two_pos i) o.apart (fun x hx => ⟨(o.float x hx).2, o.mul x hx⟩) z
    have := o.bound _ (List.getLast_mem z)
    grind

theorem Ok.mono {i : Int} {v w : Rat} {n m : Nat} {l : List Rat} (o : Ok i v n l) (h : v ≤ w) (hn : n ≤ m) : Ok i w m l :=
  ⟨o.float, o.apart, o.mul, fun x hx => by have := o.bound x hx; grind, Nat.le_trans o.count hn⟩

theorem Ok.nil {i : Int} {v : Rat} {n : Nat} : Ok i v n [] := ⟨by simp, trivial, by simp, by simp, by simp⟩

theorem two_nat' (k : Nat) : two k = (2 ^ k : Rat) := Rat.zpow_natCast 2 k

/-- One more float, as long as the sums stay below `v` -/
theorem Ok.add_ok {R : Rat → Option Rat} (h : Rounding R) {i : Int} {v : Rat} {n : Nat} {l : List Rat} {b : Rat} (o : Ok i v n l)
    (fb : Fl b) (mb : Mul i b) (hv : v ≤ two 900) (hn : n ≤ 2 ^ 40) (b1 : b.abs ≤ v) (b2 : (b + sum l).abs ≤ v) :
    ∃ out, grow R b l = some out ∧ sum out = b + sum l ∧ Ok i v (n + 1) out := by
  have v0 : 0 ≤ v := by have := abs0 b; grind
  have sz := o.sizes v0
  have big : 9 * two 900 ≤ two 1000 := by
    have a := two_le (show (900 : Int) + 4 ≤ 1000 by decide)
    rw [two_add, show two 4 = 16 by decide +kernel] at a
    have := two_pos 900; grind
  obtain ⟨out, run, s, f, ap, k, len, bo⟩ := grow_is h (n := v * (1 / 2 ^ 49)) (Rat.mul_nonneg v0 (by decide +kernel)) l b fb o.float o.apart
    (by grind) (by
      rw [show ((2 ^ 53 : Int) : Rat) * (v * (1 / 2 ^ 49)) = v * (((2 ^ 53 : Int) : Rat) * (1 / 2 ^ 49)) by grind,
        show ((2 ^ 53 : Int) : Rat) * (1 / 2 ^ 49) = 16 by decide +kernel]
      grind)
  refine ⟨out, run, s, f, ap, k i mb o.mul, fun x hx => ?_, by have := o.count; omega⟩
  have a := bo x hx
  rw [s] at a
  have ln : (l.length : Rat) ≤ ((2 ^ 40 : Nat) : Rat) := Rat.natCast_le_natCast.mpr (Nat.le_trans o.count hn)
  have small : (l.length : Rat) * (v * (1 / 2 ^ 49)) ≤ v := by
    have := Rat.mul_le_mul_of_nonneg_right ln (show 0 ≤ v * (1 / 2 ^ 49) from Rat.mul_nonneg v0 (by decide +kernel))
    have e : ((2 ^ 40 : Nat) : Rat) * (v * (1 / 2 ^ 49)) = v * (((2 ^ 40 : Nat) : Rat) * (1 / 2 ^ 49)) := by grind
    rw [e] at this
    have := Rat.mul_le_mul_of_nonneg_left (show ((2 ^ 40 : Nat) : Rat) * (1 / 2 ^ 49) ≤ 1 by decide +kernel) v0
    grind
  grind

/-- **A sum of two is exact** -/
theorem Ok.plus_ok {R : Rat → Option Rat} (h : Rounding R) {i : Int} {v : Rat} (hv : v ≤ two 900) :
    ∀ (bs : List Rat) {n : Nat} {l : List Rat}, Ok i v n l → (∀ b ∈ bs, Fl b ∧ Mul i b) → n + bs.length ≤ 2 ^ 40 →
      (sum l).abs + size bs ≤ v →
    ∃ out, plus R l bs = some out ∧ sum out = sum l + sum bs ∧ Ok i v (n + bs.length) out
  | [], n, l, o, _, _, _ => ⟨l, rfl, by simp only [sum]; grind, o⟩
  | b :: bs, n, l, o, all, hn, hs => by
    simp only [size, List.length_cons] at hs hn
    have := size_nonneg bs
    have := abs0 (sum l)
    have := abs_add b (sum l)
    obtain ⟨m, run, s, o'⟩ := o.add_ok h (all b (by simp)).1 (all b (by simp)).2 hv (by omega) (by grind) (by grind)
    obtain ⟨out, run', s', o''⟩ := Ok.plus_ok h hv bs o' (fun w hw => all w (List.mem_cons_of_mem _ hw)) (by omega)
      (by rw [s]; grind)
    refine ⟨out, by simp [plus, run, run'], by rw [s', s]; simp only [sum]; grind, ?_⟩
    exact o''.mono Rat.le_refl (by simp only [List.length_cons]; omega)

/-- **A difference is exact** -/
theorem Ok.minus_ok {R : Rat → Option Rat} (h : Rounding R) {i : Int} {v : Rat} (hv : v ≤ two 900) (bs : List Rat) {n : Nat}
    {l : List Rat} (o : Ok i v n l) (all : ∀ b ∈ bs, Fl b ∧ Mul i b) (hn : n + bs.length ≤ 2 ^ 40)
    (hs : (sum l).abs + size bs ≤ v) :
    ∃ out, minus R l bs = some out ∧ sum out = sum l - sum bs ∧ Ok i v (n + bs.length) out := by
  have := Ok.plus_ok h hv (bs.map (- ·)) o
    (by intro b hb; obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hb; exact ⟨(all c hc).1.neg, (all c hc).2.neg⟩)
    (by simpa using hn) (by rw [size_neg]; exact hs)
  rw [sum_neg, List.length_map, ← Rat.sub_eq_add_neg] at this
  exact this

/-- One part times all parts of the other number, added to a sum -/
theorem Ok.timesOne_ok {R : Rat → Option Rat} (h : Rounding R) {i j : Int} (hi : least ≤ i) (hj : least ≤ j) (i0 : i ≤ 300)
    (j0 : j ≤ 300) (hij : least ≤ i + j) {v x : Rat} (hv : v ≤ two 900) (fx : Fl x) (mx : Mul i x) (lx : x.abs ≤ two 300) :
    ∀ (ys : List Rat) {n : Nat} {l : List Rat}, Ok (i + j) v n l → (∀ y ∈ ys, Fl y ∧ Mul j y ∧ y.abs ≤ two 300) →
      n + 2 * ys.length ≤ 2 ^ 40 → (sum l).abs + 3 * (x.abs * size ys) ≤ v →
    ∃ out, timesOne R l x ys = some out ∧ sum out = sum l + x * sum ys ∧ Ok (i + j) v (n + 2 * ys.length) out
  | [], n, l, o, _, _, _ => ⟨l, rfl, by simp only [sum]; grind, o⟩
  | y :: ys, n, l, o, all, hn, hs => by
    obtain ⟨fy, my, ly⟩ := all y (by simp)
    obtain ⟨p, q, run, _, s, mp, mq⟩ := two_product h fx fy (abs_le.mp lx) (abs_le.mp ly) hi hj i0 j0 hij mx my
    simp only [size, List.length_cons] at hs hn
    have e := s.exact
    have a := s.low_in
    have b := s.high_in
    rw [abs_mul] at a b
    have := Rat.mul_nonneg (abs0 x) (size_nonneg ys)
    have := Rat.mul_nonneg (abs0 x) (abs0 y)
    have := abs0 (sum l)
    have := abs_add q (sum l)
    have := abs_add p (q + sum l)
    have := abs_mul x y
    have := abs_add (x * y) (sum l)
    obtain ⟨m, r1, s1, o1⟩ := o.add_ok h s.low mq hv (by omega) (by grind) (by grind)
    obtain ⟨m', r2, s2, o2⟩ := o1.add_ok h s.high mp hv (by omega) (by grind) (by rw [s1]; grind)
    have e2 : sum m' = x * y + sum l := by rw [s2, s1]; grind
    obtain ⟨out, r3, s3, o3⟩ := Ok.timesOne_ok h hi hj i0 j0 hij hv fx mx lx ys o2
      (fun w hw => all w (List.mem_cons_of_mem _ hw)) (by omega) (by rw [e2]; grind)
    refine ⟨out, by simp [timesOne, run, r1, r2, r3], by rw [s3, e2]; simp only [sum]; grind, ?_⟩
    exact o3.mono Rat.le_refl (by simp only [List.length_cons]; omega)

/-- **A product is exact**, as long as the last bits of both do not multiply to less than the smallest float -/
theorem Ok.times_ok {R : Rat → Option Rat} (h : Rounding R) {i j : Int} (hi : least ≤ i) (hj : least ≤ j) (i0 : i ≤ 300)
    (j0 : j ≤ 300) (hij : least ≤ i + j) {v : Rat} (hv : v ≤ two 900) {ys : List Rat}
    (ally : ∀ y ∈ ys, Fl y ∧ Mul j y ∧ y.abs ≤ two 300) :
    ∀ (xs : List Rat) {n : Nat} {l : List Rat}, Ok (i + j) v n l → (∀ x ∈ xs, Fl x ∧ Mul i x ∧ x.abs ≤ two 300) →
      n + 2 * xs.length * ys.length ≤ 2 ^ 40 → (sum l).abs + 3 * (size xs * size ys) ≤ v →
    ∃ out, times R l ys xs = some out ∧ sum out = sum l + sum xs * sum ys ∧ Ok (i + j) v (n + 2 * xs.length * ys.length) out
  | [], n, l, o, _, _, _ => ⟨l, rfl, by simp only [sum]; grind, by simpa using o⟩
  | x :: xs, n, l, o, all, hn, hs => by
    obtain ⟨fx, mx, lx⟩ := all x (by simp)
    simp only [size, List.length_cons] at hs hn
    have k : 2 * (xs.length + 1) * ys.length = 2 * ys.length + 2 * xs.length * ys.length := by grind
    have a := Rat.mul_nonneg (size_nonneg xs) (size_nonneg ys)
    have d : (x.abs + size xs) * size ys = x.abs * size ys + size xs * size ys := by grind
    have f := Rat.mul_nonneg (abs0 x) (size_nonneg ys)
    rw [d] at hs
    obtain ⟨m, r1, s1, o1⟩ := o.timesOne_ok h hi hj i0 j0 hij hv fx mx lx ys ally (by omega) (by grind)
    have b := abs_add (sum l) (x * sum ys)
    have c := Rat.mul_le_mul_of_nonneg_left (sum_size ys) (abs0 x)
    have e := abs_mul x (sum ys)
    obtain ⟨out, r2, s2, o2⟩ := Ok.times_ok h hi hj i0 j0 hij hv ally xs o1
      (fun w hw => all w (List.mem_cons_of_mem _ hw)) (by omega) (by rw [s1]; rw [e] at b; grind)
    refine ⟨out, by simp [times, r1, r2], by rw [s2, s1]; simp only [sum]; grind, ?_⟩
    exact o2.mono Rat.le_refl (by simp only [List.length_cons]; omega)

/-- -1, 0 or 1, which is `Sign::of` -/
def signOf (x : Rat) : Int := if 0 < x then 1 else if x < 0 then -1 else 0

/-- `Expansion::sign`, which looks at the last part only -/
def sign (l : List Rat) : Int := match l.getLast? with
  | some x => signOf x
  | none => 0

/-- **The sign of the last part is the sign of the exact number** -/
theorem Ok.sign_ok {i : Int} {v : Rat} {n : Nat} {l : List Rat} (o : Ok i v n l) : sign l = signOf (sum l) := by
  by_cases z : l = []
  · subst z; rfl
  · have big := outweighs l i 0 (by grind) (two_pos i) o.apart (fun x hx => ⟨(o.float x hx).2, o.mul x hx⟩) z
    obtain ⟨init, last, rfl⟩ : ∃ init last, l = init ++ [last] := ⟨l.dropLast, l.getLast z, (List.dropLast_concat_getLast z).symm⟩
    have s : ∀ init : List Rat, sum (init ++ [last]) = sum init + last := by
      intro init; induction init with
      | nil => simp only [List.nil_append, sum]; grind
      | cons a init ih => simp only [List.cons_append, sum, ih]; grind
    have t : ∀ init : List Rat, size (init ++ [last]) = size init + last.abs := by
      intro init; induction init with
      | nil => simp only [List.nil_append, size]; grind
      | cons a init ih => simp only [List.cons_append, size, ih]; grind
    rw [List.getLast_append_right (by simp)] at big; simp only [List.getLast_singleton] at big
    have := sum_size init
    rw [t] at big
    simp only [sign, List.getLast?_append, List.getLast?_singleton, Option.some_or, s, signOf]
    rcases abs_cases last with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases (sum init) with ⟨c, d⟩ | ⟨c, d⟩ <;> grind

theorem Fl.below {x : Rat} (h : Fl x) : ∃ t, x.abs < two t := by
  obtain ⟨m, e, _, l, u, rfl⟩ := h
  refine ⟨e + 54, ?_⟩
  rw [abs_int, Int.add_comm e, two_add, show (54 : Int) = ((54 : Nat) : Int) from rfl, two_nat]
  exact Rat.mul_lt_mul_of_pos_right (Rat.intCast_lt_intCast.mpr (by omega)) (two_pos _)

/-- **The difference of two floats is exact** -/
theorem between_ok {R : Rat → Option Rat} (h : Rounding R) {i : Int} {v a b : Rat} (hv : v ≤ two 900) (fa : Fl a) (fb : Fl b)
    (ma : Mul i a) (mb : Mul i b) (la : a.abs ≤ v) (lb : b.abs ≤ v) :
    ∃ out, between R a b = some out ∧ sum out = a - b ∧ Ok i (2 * v) 2 out := by
  have t := two_le (show (900 : Int) ≤ 1000 by decide)
  obtain ⟨x, y, run, _, s⟩ := two_sum h fa fb.neg (abs_le.mp (by grind)) (abs_le.mp (by rw [Rat.abs_neg]; grind))
  have ⟨mx, my⟩ := s.keeps i ma mb.neg
  have e := s.exact
  have r := s.right
  have l := s.left
  rw [Rat.abs_neg] at r
  have xs : x.abs ≤ 3 * v := by
    have := abs_add a (-b); have := abs_add (a + -b) (-y); rw [Rat.abs_neg] at *
    rw [show x = a + -b + -y by grind]; grind
  obtain ⟨t, _, tx, ty⟩ := s.apart
  have v0 := abs0 a
  refine ⟨[y, x].filter (· ≠ 0), by simp [between, run], ?_, ?_, ?_, ?_, ?_, ?_⟩
  · by_cases y0 : y = 0 <;> by_cases x0 : x = 0 <;> simp [y0, x0, sum] <;> grind
  · intro w hw; simp only [List.mem_filter, List.mem_cons, List.not_mem_nil, or_false, decide_eq_true_eq] at hw
    rcases hw with ⟨rfl | rfl, z⟩
    · exact ⟨s.low, z⟩
    · exact ⟨s.high, z⟩
  · have nx := s.high.below
    have ny := s.low.below
    by_cases y0 : y = 0 <;> by_cases x0 : x = 0 <;> simp [y0, x0, Apart, nx, ny]
    exact ⟨t, ty, tx⟩
  · intro w hw; simp only [List.mem_filter, List.mem_cons, List.not_mem_nil, or_false] at hw
    rcases hw with ⟨rfl | rfl, _⟩ <;> assumption
  · intro w hw; simp only [List.mem_filter, List.mem_cons, List.not_mem_nil, or_false] at hw
    rcases hw with ⟨rfl | rfl, _⟩ <;> grind
  · exact List.length_filter_le _ _

end Proofs.Float
