import Strength.Decision

/-!
Loads that stay

A creep test says that bars carried this much for this long. What was carried for 100 hours was carried for 10 hours as well, so for a
load that stays, the best test that lasted long enough counts. Taking the test whose time is nearest looks careful and is not: more
time could then make an answer better, as `nearest_is_wrong` shows
-/

namespace Strength

structure Creep where
  hours : Rat
  carried : Rat
deriving DecidableEq, Repr

/-- The most that one of the tests which lasted at least so long carried -/
def carriedFor (tests : List Creep) (hours : Rat) : Option Rat :=
  ((tests.filter (hours ≤ ·.hours)).map (·.carried)).max?

/-- **Not one hour longer than tested.** -/
theorem carriedFor_some (tests : List Creep) (hours c : Rat) (h : carriedFor tests hours = some c) :
    ∃ t ∈ tests, hours ≤ t.hours ∧ t.carried = c := by
  have m := List.max?_mem h
  grind

theorem not_past_the_tests (tests : List Creep) (hours : Rat) (h : ∀ t ∈ tests, t.hours < hours) : carriedFor tests hours = none := by
  simp only [carriedFor, List.max?_eq_none_iff, List.map_eq_nil_iff, List.filter_eq_nil_iff]
  intro t ht; have := h t ht; grind

/-- **More time never raises the limit**, and what has a limit for a longer time has one for a shorter -/
theorem carriedFor_falls (tests : List Creep) (short long c : Rat) (h : short ≤ long) (e : carriedFor tests long = some c) :
    ∃ d, carriedFor tests short = some d ∧ c ≤ d := by
  obtain ⟨t, ht, hh, hc⟩ := carriedFor_some tests long c e
  have mem : c ∈ (tests.filter (short ≤ ·.hours)).map (·.carried) := by
    rw [List.mem_map]; exact ⟨t, by simp [ht]; grind, hc⟩
  cases d : carriedFor tests short with
  | none =>
    simp only [carriedFor, List.max?_eq_none_iff] at d
    rw [d] at mem; cases mem
  | some d' => exact ⟨d', rfl, (List.max?_eq_some_iff.mp d).2 _ mem⟩

/-- The rule that is not used: the shortest of the tests that lasted long enough -/
def nearest (tests : List Creep) (hours : Rat) : Option Creep :=
  (tests.filter (hours ≤ ·.hours)).foldl (fun best t => match best with
    | none => some t
    | some b => if t.hours < b.hours then some t else some b) none

/-- With it, a load that stays longer can be allowed more -/
theorem nearest_is_wrong : ∃ tests : List Creep,
    (nearest tests 5).map (·.carried) = some 6 ∧ (nearest tests 50).map (·.carried) = some 8 := by
  refine ⟨[⟨10, 6⟩, ⟨100, 8⟩], ?_, ?_⟩ <;> decide +kernel

/-- For a load that stays the limit is never above the one for a moment, whatever the tests say -/
def staying (tests : List Creep) (moment hours : Rat) : Option Rat := (carriedFor tests hours).map (min moment ·)

theorem staying_below_moment (tests : List Creep) (moment hours c : Rat) (h : staying tests moment hours = some c) : c ≤ moment := by
  simp only [staying, Option.map_eq_some_iff] at h
  obtain ⟨d, _, e⟩ := h
  grind

theorem staying_falls (tests : List Creep) (moment short long c : Rat) (h : short ≤ long) (e : staying tests moment long = some c) :
    ∃ d, staying tests moment short = some d ∧ c ≤ d := by
  simp only [staying, Option.map_eq_some_iff] at e
  obtain ⟨a, ha, rfl⟩ := e
  obtain ⟨b, hb, ab⟩ := carriedFor_falls tests short long a h ha
  exact ⟨min moment b, by simp [staying, hb], by grind⟩

end Strength
