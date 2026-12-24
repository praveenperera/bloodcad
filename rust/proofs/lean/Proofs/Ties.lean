import Proofs.Nudge

/-!
All answers of `is_before`, `side_of_line` and `side_of_plane` fit one moved solid

Each question is the sign of a polynomial in the two steps of `Proofs/Nudge.lean`. `first` is what the program does: it takes
the first number that is not zero. For any list of questions there are steps, as small as one likes, for which every
answer is the plain sign of the number for the moved corners
-/

namespace Proofs.Ties
open Proofs.Float Proofs.Nudge

/-- The first sign that is not zero, as `find` and `or` pick it -/
def first : List Rat → Int
  | [] => 0
  | x :: l => if signOf x ≠ 0 then signOf x else first l

/-- A polynomial from its numbers, that of `x ^ 0` first -/
def value : List Rat → Rat → Rat
  | [], _ => 0
  | c :: l, x => c + x * value l x

theorem sign_zero {x : Rat} : signOf x = 0 ↔ x = 0 := by simp only [signOf]; grind

theorem value_bound : ∀ l : List Rat, ∃ m : Rat, 0 < m ∧ ∀ x, 0 < x → x ≤ 1 → (value l x).abs ≤ m
  | [] => ⟨1, by decide, fun x _ _ => by simp only [value, Rat.abs_zero]; decide +kernel⟩
  | c :: l => by
    obtain ⟨m, m0, h⟩ := value_bound l
    refine ⟨c.abs + m, by have := abs0 c; grind, fun x x0 x1 => ?_⟩
    have a := abs_add c (x * value l x)
    rw [abs_mul, Rat.abs_of_nonneg (Rat.le_of_lt x0)] at a
    have b := Rat.mul_le_mul_of_nonneg_right x1 (abs0 (value l x))
    have := h x x0 x1
    simp only [value]; grind

/-- Adding little enough does not change a sign -/
theorem keeps_sign {c z : Rat} (c0 : c ≠ 0) (h : z.abs < c.abs) : signOf (c + z) = signOf c := by
  rcases abs_cases c with ⟨a, b⟩ | ⟨a, b⟩ <;> rcases abs_cases z with ⟨p, q⟩ | ⟨p, q⟩ <;> simp only [signOf] <;> grind

/-- A step for which `m` times it is less than `c` -/
theorem small {c m : Rat} (c0 : 0 < c) (m0 : 0 < m) : ∃ s, 0 < s ∧ s ≤ 1 ∧ ∀ x, 0 < x → x ≤ s → x * m < c := by
  have h : 0 < c * m⁻¹ / 2 := by
    rw [Rat.div_def]; exact Rat.mul_pos (Rat.mul_pos c0 (Rat.inv_pos.mpr m0)) (by decide +kernel)
  have k : c * m⁻¹ / 2 * m = c / 2 := by
    have := Rat.inv_mul_cancel m (Rat.ne_of_gt m0)
    rw [Rat.div_def, Rat.div_def]; grind
  by_cases l : c * m⁻¹ / 2 ≤ 1
  · refine ⟨_, h, l, fun x _ x1 => ?_⟩
    have := Rat.mul_le_mul_of_nonneg_right x1 (Rat.le_of_lt m0); grind
  · refine ⟨1, by decide, Rat.le_refl, fun x _ x1 => ?_⟩
    have := Rat.mul_le_mul_of_nonneg_right (Rat.le_trans x1 (by grind : 1 ≤ c * m⁻¹ / 2)) (Rat.le_of_lt m0); grind

/-- For small steps, a polynomial has the sign of its first number that is not zero -/
theorem value_sign : ∀ l : List Rat, ∃ s, 0 < s ∧ ∀ x, 0 < x → x ≤ s → signOf (value l x) = first l
  | [] => ⟨1, by decide, fun _ _ _ => rfl⟩
  | c :: l => by
    by_cases c0 : c = 0
    · obtain ⟨s, s0, h⟩ := value_sign l
      refine ⟨s, s0, fun x x0 x1 => ?_⟩
      have := h x x0 x1
      simp only [value, first, c0]
      rw [ite_eq_right (by decide +kernel), ← this]
      simp only [signOf, Rat.zero_add]
      have p (y : Rat) (hy : 0 < y) := Rat.mul_pos x0 hy
      by_cases a : 0 < value l x
      · rw [ite_eq_left a, ite_eq_left (p _ a)]
      · by_cases b : value l x < 0
        · have := p (-value l x) (by grind); rw [ite_eq_right a, ite_eq_left b, ite_eq_right (by grind), ite_eq_left (by grind)]
        · rw [show value l x = 0 by grind]; simp
    · obtain ⟨m, m0, h⟩ := value_bound l
      have ca : 0 < c.abs := by have := abs_cases c; grind
      obtain ⟨s, s0, s1, k⟩ := small ca m0
      refine ⟨s, s0, fun x x0 x1 => ?_⟩
      have e : first (c :: l) = signOf c := by simp only [first]; rw [ite_eq_left (by rw [Ne, sign_zero]; exact c0)]
      rw [e]
      simp only [value]
      refine keeps_sign c0 ?_
      rw [abs_mul, Rat.abs_of_nonneg (Rat.le_of_lt x0)]
      have := Rat.mul_le_mul_of_nonneg_left (h x x0 (by grind)) (Rat.le_of_lt x0)
      have := k x x0 x1
      grind

theorem first_append (a b : List Rat) : first (a ++ b) = if first a ≠ 0 then first a else first b := by
  induction a with
  | nil => simp [first]
  | cons c a ih => simp only [List.cons_append, first, ih]; by_cases h : signOf c = 0 <;> simp [h]

/-- One question: the terms with powers of the tiny step, and those with the tinier one -/
structure Question where
  plain : List Rat
  aside : List Rat

/-- What the program answers -/
def Question.answer (q : Question) : Int := first (q.plain ++ q.aside)
/-- The number that the question is about, after steps `e` and `d` -/
def Question.number (q : Question) (e d : Rat) : Rat := value q.plain e + d * value q.aside e

/-- One question has the right answer for all small steps: below some `s`, and for each such step below some `t` -/
theorem Question.settled (q : Question) : ∃ s, 0 < s ∧ ∀ e, 0 < e → e ≤ s → ∃ t, 0 < t ∧ ∀ d, 0 < d → d ≤ t →
    signOf (q.number e d) = q.answer := by
  obtain ⟨s, s0, h⟩ := value_sign q.plain
  obtain ⟨s', s0', h'⟩ := value_sign q.aside
  refine ⟨if s ≤ s' then s else s', by split <;> assumption, fun e e0 e1 => ?_⟩
  have h := h e e0 (by split at e1 <;> grind)
  have h' := h' e e0 (by split at e1 <;> grind)
  simp only [number, answer, first_append]
  by_cases z : value q.plain e = 0
  · rw [z] at h ⊢
    refine ⟨1, by decide, fun d d0 _ => ?_⟩
    rw [← h, ite_eq_right (by decide +kernel), ← h', Rat.zero_add]
    have p (y : Rat) (hy : 0 < y) := Rat.mul_pos d0 hy
    simp only [signOf]
    by_cases a : 0 < value q.aside e
    · rw [ite_eq_left a, ite_eq_left (p _ a)]
    · by_cases b : value q.aside e < 0
      · have := p (-value q.aside e) (by grind); rw [ite_eq_right a, ite_eq_left b, ite_eq_right (by grind), ite_eq_left (by grind)]
      · rw [show value q.aside e = 0 by grind]; simp
  · have ca : 0 < (value q.plain e).abs := by have := abs_cases (value q.plain e); grind
    obtain ⟨t, t0, _, k⟩ := small ca (show 0 < (value q.aside e).abs + 1 by have := abs0 (value q.aside e); grind)
    refine ⟨t, t0, fun d d0 d1 => ?_⟩
    rw [keeps_sign z, h, ite_eq_left]
    · rw [← h, Ne, sign_zero]; exact z
    · rw [abs_mul, Rat.abs_of_nonneg (Rat.le_of_lt d0)]; have := k d d0 d1; grind

/-- **All answers fit one and the same move.** For any number of questions there are two steps, the first as small as one likes and the
second as small as one likes beside it, for which each answer is the sign of the number after the move -/
theorem one_move (qs : List Question) : ∃ s, 0 < s ∧ ∀ e, 0 < e → e ≤ s → ∃ t, 0 < t ∧ ∀ d, 0 < d → d ≤ t →
    ∀ q ∈ qs, signOf (q.number e d) = q.answer := by
  induction qs with
  | nil => exact ⟨1, by decide, fun _ _ _ => ⟨1, by decide, fun _ _ _ q h => by simp at h⟩⟩
  | cons q qs ih =>
    obtain ⟨s, s0, h⟩ := ih
    obtain ⟨s', s0', h'⟩ := q.settled
    refine ⟨if s ≤ s' then s else s', by split <;> assumption, fun e e0 e1 => ?_⟩
    obtain ⟨t, t0, h⟩ := h e e0 (by split at e1 <;> grind)
    obtain ⟨t', t0', h'⟩ := h' e e0 (by split at e1 <;> grind)
    refine ⟨if t ≤ t' then t else t', by split <;> assumption, fun d d0 d1 w hw => ?_⟩
    rcases List.mem_cons.mp hw with rfl | hw
    · exact h' d d0 (by split at d1 <;> grind)
    · exact h d d0 (by split at d1 <;> grind) w hw

/-! ### The three questions of the program -/

/-- `exact_side_of_plane` -/
def plane (a b c d : Nudged) : Question :=
  let term := volumeTerm (.between a d) (.between b d) (.between c d)
  ⟨[term 0, term 1, term 2, term 3], [term 4, term 5, term 6]⟩

/-- The cross product in the x-y plane -/
def cross2 (a b : V3 Rat) : Rat := a.x * b.y - a.y * b.x

/-- `exact_side_of_line` -/
def line (a b p : Nudged) : Question :=
  let u := Arm.between b a
  let v := Arm.between p a
  ⟨[cross2 u.at_ v.at_, cross2 u.push v.at_ + cross2 u.at_ v.push, cross2 u.push v.push],
    [cross2 u.aside v.at_ + cross2 u.at_ v.aside, cross2 u.aside v.push + cross2 u.push v.aside]⟩

/-- `is_before`, which compares the three numbers one after the other -/
def before (a b : Nudged) : Question := ⟨[b.at_.x - a.at_.x, b.push.x - a.push.x], [b.aside.x - a.aside.x]⟩

/-- The corners that go aside all go the same way: `k` is 1 for the solid that moves, and 0 for the other one -/
def Along (way : V3 Rat) (p : Nudged) : Prop := ∃ k : Rat, p.aside = way.times k

theorem plane_is {way : V3 Rat} {a b c d : Nudged} (ha : Along way a) (hb : Along way b) (hc : Along way c) (hd : Along way d)
    (e t : Rat) : (plane a b c d).number e t = volume (a.moved e t) (b.moved e t) (c.moved e t) (d.moved e t) := by
  obtain ⟨ka, ha⟩ := ha; obtain ⟨kb, hb⟩ := hb; obtain ⟨kc, hc⟩ := hc; obtain ⟨kd, hd⟩ := hd
  have := volume_is a b c d way ka kb kc kd ha hb hc hd e t
  simp only at this
  rw [this]
  simp only [Question.number, plane, value]; grind

theorem line_is {way : V3 Rat} {a b p : Nudged} (ha : Along way a) (hb : Along way b) (hp : Along way p) (e t : Rat) :
    (line a b p).number e t = cross2 ((b.moved e t).minus (a.moved e t)) ((p.moved e t).minus (a.moved e t)) := by
  obtain ⟨ka, ha⟩ := ha; obtain ⟨kb, hb⟩ := hb; obtain ⟨kp, hp⟩ := hp
  simp only [Question.number, line, value, cross2, Arm.between, Nudged.moved, ha, hb, hp]
  spell; grind

theorem before_is (a b : Nudged) (e t : Rat) : (before a b).number e t = (b.moved e t).x - (a.moved e t).x := by
  simp only [Question.number, before, value, Nudged.moved]
  spell; grind

/-- A question of the program -/
inductive Ask where
  | plane (a b c d : Nudged)
  | line (a b p : Nudged)
  | before (a b : Nudged)

def Ask.question : Ask → Question
  | .plane a b c d => Ties.plane a b c d
  | .line a b p => Ties.line a b p
  | .before a b => Ties.before a b

/-- The number that it is about when the corners lie where the move takes them -/
def Ask.after (e d : Rat) : Ask → Rat
  | .plane a b c p => volume (a.moved e d) (b.moved e d) (c.moved e d) (p.moved e d)
  | .line a b p => cross2 ((b.moved e d).minus (a.moved e d)) ((p.moved e d).minus (a.moved e d))
  | .before a b => (b.moved e d).x - (a.moved e d).x

def Ask.corners : Ask → List Nudged
  | .plane a b c d => [a, b, c, d]
  | .line a b p => [a, b, p]
  | .before a b => [a, b]

/-- **One moved solid answers every question that a Boolean asks**, about planes, lines and the order along x -/
theorem one_solid (way : V3 Rat) (asks : List Ask) (all : ∀ q ∈ asks, ∀ p ∈ q.corners, Along way p) :
    ∃ s, 0 < s ∧ ∀ e, 0 < e → e ≤ s → ∃ t, 0 < t ∧ ∀ d, 0 < d → d ≤ t →
      ∀ q ∈ asks, signOf (q.after e d) = q.question.answer := by
  obtain ⟨s, s0, h⟩ := one_move (asks.map Ask.question)
  refine ⟨s, s0, fun e e0 e1 => ?_⟩
  obtain ⟨t, t0, h⟩ := h e e0 e1
  refine ⟨t, t0, fun d d0 d1 q hq => ?_⟩
  rw [← h d d0 d1 _ (List.mem_map_of_mem hq)]
  have all := all q hq
  cases q with
  | plane a b c p =>
    simp only [Ask.after, Ask.question]
    rw [plane_is (all a (by simp [Ask.corners])) (all b (by simp [Ask.corners])) (all c (by simp [Ask.corners])) (all p (by simp [Ask.corners]))]
  | line a b p =>
    simp only [Ask.after, Ask.question]
    rw [line_is (all a (by simp [Ask.corners])) (all b (by simp [Ask.corners])) (all p (by simp [Ask.corners]))]
  | before a b => simp only [Ask.after, Ask.question]; rw [before_is]

end Proofs.Ties
