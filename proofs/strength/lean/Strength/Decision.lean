/-!
What a right decision about a strength question is

The world is not known. What is known is that the demand (a strain or a stress) lies in a range, and that what the plastic takes lies
between the careful end of its limit and the average of its bars. A part holds in a world when its demand, times the safety, is below
what the plastic takes there. So `Holds` is right when it holds in every world, `Fails` when it holds in none, and `NotClear` when
the worlds differ. That the real part is one of these worlds is an assumption about the plastic and the model, and no proof can show it
-/

namespace Strength

inductive Verdict where
  | holds | fails | notClear | notSupported
deriving DecidableEq, Repr

/-- What a number of the program can be. `at` are the finite ones, which are all fractions -/
inductive Num where
  | nan | below | at (q : Rat) | above
deriving DecidableEq, Repr

/-- The comparison of the machine: false as soon as something is not a number -/
def Num.lt : Num → Num → Bool
  | .nan, _ | _, .nan => false
  | .below, .below => false
  | .below, _ => true
  | .at _, .below => false
  | .at a, .at b => a < b
  | .at _, .above => true
  | .above, _ => false

/-- A range of the demand that passed the check at the border -/
structure Range where
  low : Rat
  high : Rat
  low_nonneg : 0 ≤ low
  ordered : low ≤ high

/-- A limit that passed it: the careful end and the average -/
structure Limit where
  careful : Rat
  average : Rat
  careful_pos : 0 < careful
  ordered : careful ≤ average

structure Safety where
  times : Rat
  at_least_one : 1 ≤ times

theorem Safety.pos (s : Safety) : 0 < s.times := by have := s.at_least_one; grind

/-- What may be true: how much the load asks, and how much the plastic takes -/
structure World where
  asked : Rat
  takes : Rat

def World.In (w : World) (r : Range) (l : Limit) : Prop :=
  r.low ≤ w.asked ∧ w.asked ≤ r.high ∧ l.careful ≤ w.takes ∧ w.takes ≤ l.average

def World.Holds (w : World) (s : Safety) : Prop := w.asked * s.times < w.takes

/-- What makes an answer to a question that the model covers a right one -/
def Right (r : Range) (l : Limit) (s : Safety) : Verdict → Prop
  | .holds => ∀ w : World, w.In r l → w.Holds s
  | .fails => ∀ w : World, w.In r l → ¬ w.Holds s
  | .notClear => (∃ w : World, w.In r l ∧ w.Holds s) ∧ ∃ w : World, w.In r l ∧ ¬ w.Holds s
  | .notSupported => False

/-- The rule, without rounding -/
def decide (r : Range) (l : Limit) (s : Safety) : Verdict :=
  if r.high * s.times < l.careful then .holds
  else if l.average ≤ r.low * s.times then .fails
  else .notClear

theorem times_mono {a b s : Rat} (h : a ≤ b) (hs : 0 ≤ s) : a * s ≤ b * s := Rat.mul_le_mul_of_nonneg_right h hs

/-- The rule gives the right answer -/
theorem decide_right (r : Range) (l : Limit) (s : Safety) : Right r l s (decide r l s) := by
  have hs := s.pos
  have ro := r.ordered
  have lo := l.ordered
  unfold decide
  split
  · intro w ⟨_, high, careful, _⟩
    have := times_mono high (Rat.le_of_lt hs)
    simp only [World.Holds]; grind
  · split
    · intro w ⟨low, _, _, average⟩
      have := times_mono low (Rat.le_of_lt hs)
      simp only [World.Holds]; grind
    · refine ⟨⟨⟨r.low, l.average⟩, ⟨?_, ?_, ?_, ?_⟩, ?_⟩, ⟨⟨r.high, l.careful⟩, ⟨?_, ?_, ?_, ?_⟩, ?_⟩⟩ <;>
        simp only [World.Holds] <;> grind

/-- And there is only one right answer, so an answer that differs from the rule is wrong -/
theorem right_is_one (r : Range) (l : Limit) (s : Safety) (v : Verdict) (h : Right r l s v) : v = decide r l s := by
  have d := decide_right r l s
  have w : (⟨r.low, l.careful⟩ : World).In r l := ⟨Rat.le_refl, r.ordered, Rat.le_refl, l.ordered⟩
  revert d
  cases v <;> cases decide r l s <;> simp only [Right] at h ⊢ <;> (try intro d) <;> first
    | rfl
    | exact absurd (h _ w) (d _ w)
    | exact absurd (d _ w) (h _ w)
    | (obtain ⟨⟨a, ha, ha'⟩, b, hb, hb'⟩ := d; first | exact absurd (h b hb) hb' | exact absurd ha' (h a ha))
    | (obtain ⟨⟨a, ha, ha'⟩, b, hb, hb'⟩ := h; first | exact absurd (d b hb) hb' | exact absurd ha' (d a ha))
    | trivial

/-- What may be answered: `Holds` and `Fails` only when they are right, and `NotClear` or `NotSupported` always. A program that
rounds may be less decided than `decide`, and never more -/
def Safe (r : Range) (l : Limit) (s : Safety) : Verdict → Prop
  | .holds => Right r l s .holds
  | .fails => Right r l s .fails
  | _ => True

theorem right_is_safe (r : Range) (l : Limit) (s : Safety) (v : Verdict) (h : Right r l s v) : Safe r l s v := by
  cases v <;> simp_all [Safe]

/-! ### A harder question never gets a better answer -/

/-- One range asks at least as much as another: more load, or less that is known about its high end -/
theorem holds_of_harder (r r' : Range) (l l' : Limit) (s s' : Safety) (more : r.high ≤ r'.high) (weaker : l'.careful ≤ l.careful)
    (safer : s.times ≤ s'.times) (h : decide r' l' s' = .holds) : decide r l s = .holds := by
  have p : r'.high * s'.times < l'.careful := by unfold decide at h; grind
  have a := times_mono more (Rat.le_of_lt s.pos)
  have hr : 0 ≤ r'.high := by have := r'.low_nonneg; have := r'.ordered; grind
  have b : r'.high * s.times ≤ r'.high * s'.times := Rat.mul_le_mul_of_nonneg_left safer hr
  unfold decide; grind

/-- What fails goes on failing under more load, more safety and a weaker plastic -/
theorem fails_of_easier (r r' : Range) (l l' : Limit) (s s' : Safety) (more : r.low ≤ r'.low) (weaker : l'.average ≤ l.average)
    (safer : s.times ≤ s'.times) (h : decide r l s = .fails) : decide r' l' s' = .fails := by
  have p : l.average ≤ r.low * s.times := by unfold decide at h; grind
  have a := times_mono more (Rat.le_of_lt s.pos)
  have b : r'.low * s.times ≤ r'.low * s'.times := Rat.mul_le_mul_of_nonneg_left safer r'.low_nonneg
  have c := times_mono r'.ordered (Rat.le_of_lt s'.pos)
  have := l'.ordered
  unfold decide; grind

/-! ### The careful end of a limit -/

/-- The settled rule: the lower of the weakest single bar and the average divided by 1.5. Without single bars only the second -/
def carefulEnd (weakest : Option Rat) (average : Rat) : Rat :=
  match weakest with
  | some w => min w (average / (3 / 2))
  | none => average / (3 / 2)

theorem careful_below_average (weakest : Option Rat) (average : Rat) (h : 0 < average) : carefulEnd weakest average < average := by
  unfold carefulEnd; split <;> grind

theorem careful_below_every_bar (bars : List Rat) (average weakest : Rat) (h : ∀ b ∈ bars, weakest ≤ b) :
    ∀ b ∈ bars, carefulEnd (some weakest) average ≤ b := by
  intro b hb
  have := h b hb
  simp only [carefulEnd]; grind

/-- Knowing the weakest bar never makes the limit higher -/
theorem careful_with_bar (w average : Rat) : carefulEnd (some w) average ≤ carefulEnd none average := by
  simp only [carefulEnd]; grind

end Strength
