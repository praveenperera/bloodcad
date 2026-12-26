import Strength.Decision

/-!
Many places, limits and requirements, one answer
-/

namespace Strength

/-- What is sure to fail fails whatever else is unknown, and only what holds everywhere holds -/
def Verdict.with : Verdict → Verdict → Verdict
  | .fails, _ | _, .fails => .fails
  | .notSupported, _ | _, .notSupported => .notSupported
  | .notClear, _ | _, .notClear => .notClear
  | .holds, .holds => .holds

/-- The verdict on a list, where nothing to look at is not supported -/
def verdictOf : List Verdict → Verdict
  | [] => .notSupported
  | [v] => v
  | v :: rest => v.with (verdictOf rest)

theorem with_comm (a b : Verdict) : a.with b = b.with a := by cases a <;> cases b <;> rfl
theorem with_assoc (a b c : Verdict) : (a.with b).with c = a.with (b.with c) := by cases a <;> cases b <;> cases c <;> rfl
theorem with_holds (a b : Verdict) : a.with b = .holds ↔ a = .holds ∧ b = .holds := by cases a <;> cases b <;> simp [Verdict.with]
theorem with_fails (a b : Verdict) : a.with b = .fails ↔ a = .fails ∨ b = .fails := by cases a <;> cases b <;> simp [Verdict.with]

/-- **Only what holds everywhere holds**, and an empty list does not -/
theorem verdictOf_holds (l : List Verdict) : verdictOf l = .holds ↔ l ≠ [] ∧ ∀ v ∈ l, v = .holds := by
  induction l with
  | nil => simp [verdictOf]
  | cons a rest ih => cases rest with
    | nil => simp [verdictOf]
    | cons b more => simp only [verdictOf, with_holds, ih]; simp

/-- **A place that fails is never hidden**, neither by one that is not known nor by one that holds -/
theorem verdictOf_fails (l : List Verdict) : verdictOf l = .fails ↔ .fails ∈ l := by
  induction l with
  | nil => simp [verdictOf]
  | cons a rest ih => cases rest with
    | nil => simp [verdictOf]; grind
    | cons b more => simp only [verdictOf, with_fails, ih]; grind

theorem verdictOf_cons (a : Verdict) (l : List Verdict) (h : l ≠ []) : verdictOf (a :: l) = a.with (verdictOf l) := by
  cases l <;> simp_all [verdictOf]

/-- The order in which places and requirements are looked at does not matter -/
theorem verdictOf_perm {l k : List Verdict} (p : l.Perm k) : verdictOf l = verdictOf k := by
  induction p with
  | nil => rfl
  | @cons a l k p ih => cases l with
    | nil => rw [List.nil_perm.mp p]
    | cons b m =>
      have hk : k ≠ [] := by intro e; subst e; exact absurd p.length_eq (by simp)
      rw [verdictOf_cons a (b :: m) (by simp), verdictOf_cons a k hk, ih]
  | swap a b l => cases l with
    | nil => exact with_comm ..
    | cons c m => simp only [verdictOf]; rw [← with_assoc, ← with_assoc, with_comm b a]
  | trans _ _ h k => rw [h, k]

/-- More to look at never makes an answer better -/
theorem more_is_never_better (l more : List Verdict) (h : verdictOf (more ++ l) = .holds) (n : l ≠ []) : verdictOf l = .holds := by
  rw [verdictOf_holds] at *
  exact ⟨n, fun v hv => h.2 v (List.mem_append_right _ hv)⟩

end Strength
