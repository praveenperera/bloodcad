import Proofs.Float.Times

/-!
`Expansion` of `kernel/exact.rs`: a number kept as a list of floats, the smallest first

The parts are `Apart`: each one lies below the last bit of all that come after it
-/

namespace Proofs.Float

/-- `Expansion::add`. `q` is what is carried to the next part -/
def grow (R : Rat → Option Rat) (q : Rat) : List Rat → Option (List Rat)
  | [] => some (if q ≠ 0 then [q] else [])
  | e :: es => do
    let (x, y) ← twoSum R q e
    let rest ← grow R x es
    return if y ≠ 0 then y :: rest else rest

/-- `Expansion::plus`, which adds one part of the other after the other -/
def plus (R : Rat → Option Rat) (a : List Rat) : List Rat → Option (List Rat)
  | [] => some a
  | b :: bs => do plus R (← grow R b a) bs

/-- `Expansion::minus` -/
def minus (R : Rat → Option Rat) (a b : List Rat) : Option (List Rat) := plus R a (b.map (- ·))

/-- The inner loop of `Expansion::times`, for one part of the first number -/
def timesOne (R : Rat → Option Rat) (sum : List Rat) (x : Rat) : List Rat → Option (List Rat)
  | [] => some sum
  | y :: ys => do
    let (high, low) ← twoProduct R x y
    timesOne R (← grow R high (← grow R low sum)) x ys

/-- `Expansion::times` -/
def times (R : Rat → Option Rat) (sum : List Rat) (ys : List Rat) : List Rat → Option (List Rat)
  | [] => some sum
  | x :: xs => do times R (← timesOne R sum x ys) ys xs

/-- `Expansion::between` -/
def between (R : Rat → Option Rat) (a b : Rat) : Option (List Rat) := do
  let (x, y) ← twoSum R a (-b)
  return [y, x].filter (· ≠ 0)

/-- The exact number that a list of parts stands for -/
def sum : List Rat → Rat
  | [] => 0
  | x :: l => x + sum l

/-- The sum of all sizes -/
def size : List Rat → Rat
  | [] => 0
  | x :: l => x.abs + size l

/-- Each part lies below the last bit of all that come after it -/
def Apart : List Rat → Prop
  | [] => True
  | x :: l => (∃ t, x.abs < two t ∧ ∀ y ∈ l, Mul t y) ∧ Apart l

theorem abs0 (x : Rat) : 0 ≤ x.abs := Rat.abs_nonneg
theorem abs_cases (x : Rat) : (0 ≤ x ∧ x.abs = x) ∨ (x < 0 ∧ x.abs = -x) := by
  simp only [Rat.abs]; split <;> grind
theorem abs_mul (x y : Rat) : (x * y).abs = x.abs * y.abs := by
  have two_signs (x y : Rat) (hx : 0 ≤ x) (hy : 0 ≤ y) := Rat.mul_nonneg hx hy
  rcases abs_cases x with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases y with ⟨c, d⟩ | ⟨c, d⟩ <;> rw [b, d]
  · exact Rat.abs_of_nonneg (two_signs x y a c)
  · have := two_signs x (-y) a (by grind); rw [Rat.abs_of_nonpos (by grind)]; grind
  · have := two_signs (-x) y (by grind) c; rw [Rat.abs_of_nonpos (by grind)]; grind
  · have := two_signs (-x) (-y) (by grind) (by grind); rw [Rat.abs_of_nonneg (by grind)]; grind
theorem abs_add (x y : Rat) : (x + y).abs ≤ x.abs + y.abs := by
  rcases abs_cases x with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases y with ⟨c, d⟩ | ⟨c, d⟩ <;>
    rcases abs_cases (x + y) with ⟨e, f⟩ | ⟨e, f⟩ <;> grind

theorem size_nonneg : ∀ l, 0 ≤ size l
  | [] => by simp [size]
  | x :: l => by have := size_nonneg l; have := abs0 x; simp only [size]; grind
theorem sum_size : ∀ l, (sum l).abs ≤ size l
  | [] => by simp [sum, size, Rat.abs_zero]
  | x :: l => by have := sum_size l; have := abs_add x (sum l); simp only [sum, size]; grind
theorem size_neg : ∀ l, size (l.map (- ·)) = size l
  | [] => rfl
  | x :: l => by simp only [List.map_cons, size, Rat.abs_neg, size_neg l]
theorem sum_neg : ∀ l, sum (l.map (- ·)) = -sum l
  | [] => by simp [sum]
  | x :: l => by simp only [List.map_cons, sum, sum_neg l]; grind

theorem Fl.neg {x : Rat} (h : Fl x) : Fl (-x) := by
  obtain ⟨m, e, l, a, b, rfl⟩ := h
  exact ⟨-m, e, l, by omega, by omega, by rw [Rat.intCast_neg]; grind⟩

/-- Two multiples of a step that differ, differ by a step -/
theorem Mul.step {s t : Int} {x : Rat} (m : Mul s x) (st : s ≤ t) (h : x.abs < two t) : x.abs + two s ≤ two t := by
  have mt : Mul s (two t) := ⟨_, two_shift st⟩
  have ma : Mul s x.abs := by
    rcases abs_cases x with ⟨_, b⟩ | ⟨_, b⟩ <;> rw [b]
    · exact m
    · exact m.neg
  have := (mt.sub ma).big (by grind)
  rw [Rat.abs_of_nonneg (by grind)] at this
  grind

/-- **The last part outweighs all others together**, and also what lies below the first one -/
theorem outweighs : ∀ (l : List Rat) (s : Int) (z : Rat), 0 ≤ z → z < two s → Apart l → (∀ x ∈ l, x ≠ 0 ∧ Mul s x) →
    (h : l ≠ []) → z + size l < 2 * (l.getLast h).abs
  | [x], s, z, _, zs, _, all, _ => by
    have := (all x (by simp)).2.big (all x (by simp)).1
    simp only [size, List.getLast_singleton]; grind
  | x :: y :: l, s, z, z0, zs, ⟨⟨t, xt, rest⟩, ap⟩, all, _ => by
    obtain ⟨x0, mx⟩ := all x (by simp)
    have big := mx.big x0
    have st : s ≤ t := two_lt (by grind)
    have := mx.step st xt
    have x1 := abs0 x
    have := outweighs (y :: l) t (z + x.abs) (by grind) (by grind) ap
      (fun w hw => ⟨(all w (List.mem_cons_of_mem _ hw)).1, rest w hw⟩) (by simp)
    rw [List.getLast_cons (by simp)]
    simp only [size] at *; grind

/-- What `add` does: `q` is the carried part, and `c` bounds how large any of them gets -/
theorem grow_is {R : Rat → Option Rat} (h : Rounding R) {n : Rat} (n0 : 0 ≤ n) :
    ∀ (es : List Rat) (q : Rat), Fl q → (∀ e ∈ es, Fl e ∧ e ≠ 0) → Apart es →
      q.abs + 2 * size es ≤ two 1000 → q.abs + 2 * size es ≤ ((2 ^ 53 : Int) : Rat) * n →
    ∃ out, grow R q es = some out ∧ sum out = q + sum es ∧ (∀ o ∈ out, Fl o ∧ o ≠ 0) ∧ Apart out
      ∧ (∀ s, Mul s q → (∀ e ∈ es, Mul s e) → ∀ o ∈ out, Mul s o)
      ∧ out.length ≤ es.length + 1 ∧ ∀ o ∈ out, o.abs ≤ (sum out).abs + (es.length : Rat) * n
  | [], q, fq, _, _, _, _ => by
    simp only [grow]
    by_cases z : q = 0
    · subst z; exact ⟨[], by simp, by simp only [sum]; grind, by simp, trivial, by simp, by simp, by simp⟩
    · refine ⟨[q], by simp [z], by simp [sum], by simp [fq, z], ⟨?_, trivial⟩, by simp, by simp, ?_⟩
      · obtain ⟨m, e, _, l, u, rfl⟩ := fq
        refine ⟨e + 54, ?_, by simp⟩
        rw [abs_int, Int.add_comm e, two_add, show (54 : Int) = ((54 : Nat) : Int) from rfl, two_nat]
        exact Rat.mul_lt_mul_of_pos_right (Rat.intCast_lt_intCast.mpr (by omega)) (two_pos _)
      · intro o ho; simp only [List.mem_singleton] at ho; subst ho
        simp only [sum, List.length_nil]; grind
  | e :: es, q, fq, all, ⟨⟨t, et, rest⟩, ap⟩, c1, c2 => by
    obtain ⟨fe, e0⟩ := all e (by simp)
    have s0 := size_nonneg es
    have q0 := abs0 q
    have ee0 := abs0 e
    simp only [size] at c1 c2
    obtain ⟨x, y, run, _, s⟩ := two_sum h fq fe (abs_le.mp (by grind)) (abs_le.mp (by grind))
    have xs : x.abs ≤ q.abs + 2 * e.abs := by
      have := abs_add (q + e) (-y); have := abs_add q e; have := s.right; have := s.exact
      rw [Rat.abs_neg] at *
      rw [show x = q + e + -y by grind]; grind
    obtain ⟨out, run', so, fo, ao, ko, lo, bo⟩ := grow_is h n0 es x s.high
      (fun w hw => all w (List.mem_cons_of_mem _ hw)) ap (by grind) (by grind)
    have len : ((e :: es).length : Rat) * n = (es.length : Rat) * n + n := by
      rw [List.length_cons, Rat.natCast_add]; grind
    have ne := s.exact
    have k53 : (0 : Rat) < ((2 ^ 53 : Int) : Rat) := by decide +kernel
    have yn : y.abs ≤ n := by
      have := s.tiny
      exact Rat.le_of_mul_le_mul_left (c := ((2 ^ 53 : Int) : Rat)) (by grind) k53
    have ln : 0 ≤ (es.length : Rat) * n := Rat.mul_nonneg Rat.natCast_nonneg n0
    by_cases z : y = 0
    · refine ⟨out, by simp [grow, run, run', z], by simp only [sum]; grind, fo, ao, ?_, by simp only [List.length_cons]; omega, ?_⟩
      · intro s' mq me
        exact ko s' (s.keeps s' mq (me e (by simp))).1 (fun w hw => me w (List.mem_cons_of_mem _ hw))
      · intro o ho; have := bo o ho; grind
    · have sy : sum (y :: out) = y + sum out := rfl
      refine ⟨y :: out, by simp [grow, run, run', z], by simp only [sum]; grind, ?_, ⟨?_, ao⟩, ?_, by simp only [List.length_cons]; omega, ?_⟩
      · intro o ho; rcases List.mem_cons.mp ho with rfl | ho
        · exact ⟨s.low, z⟩
        · exact fo o ho
      · -- the leftover lies below the last bit of the carried part and below that of all parts to come
        obtain ⟨t', _, m', b'⟩ := s.apart
        have r := s.right
        by_cases c : t ≤ t'
        · exact ⟨t, by grind, ko t (m'.mono c) rest⟩
        · exact ⟨t', b', ko t' m' (fun w hw => (rest w hw).mono (by omega))⟩
      · intro s' mq me o ho
        have k := s.keeps s' mq (me e (by simp))
        rcases List.mem_cons.mp ho with rfl | ho
        · exact k.2
        · exact ko s' k.1 (fun w hw => me w (List.mem_cons_of_mem _ hw)) o ho
      · intro o ho
        have a := abs_add (y + sum out) (-y)
        rw [Rat.abs_neg, show y + sum out + -y = sum out by grind] at a
        have := abs0 (y + sum out)
        rcases List.mem_cons.mp ho with rfl | ho
        · rw [sy]; grind
        · have := bo o ho; rw [sy]; grind

end Proofs.Float
