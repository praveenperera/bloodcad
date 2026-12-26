import Proofs.Dimension

/-!
The same with the limit of `Dimension`: no power goes past 12, up or down, and a step that would is refused

`Dimension::combined` refuses just when one of the five results is outside of the limit. Kani proves that on the code itself, for each of
`times`, `over`, `power` and `root` (`crates/units/src/dimension/proofs.rs`). So `step` below is what the code does
-/

namespace Units

/-- `Dimension::MOST_POWER` -/
def most : Int := 12

def Dim.Fits (d : Dim) : Prop :=
  (-most ≤ d.length ∧ d.length ≤ most) ∧ (-most ≤ d.mass ∧ d.mass ≤ most) ∧ (-most ≤ d.time ∧ d.time ≤ most) ∧
    (-most ≤ d.temperature ∧ d.temperature ≤ most) ∧ (-most ≤ d.angle ∧ d.angle ≤ most)

instance (d : Dim) : Decidable d.Fits := by unfold Dim.Fits; infer_instance

/-- What a step of the code gives: the exact powers, or a refusal -/
def step (d : Dim) : Option Dim := if d.Fits then some d else none

namespace Tree

/-- The type as the checker finds it, one step after the other -/
def checked : Tree → Option Dim
  | leaf d => step d
  | times a b => do step ((← a.checked).times (← b.checked))
  | over a b => do step ((← a.checked).over (← b.checked))

/-- Every expression inside of this one, and itself -/
def inside : Tree → List Tree
  | leaf d => [leaf d]
  | times a b => times a b :: (a.inside ++ b.inside)
  | over a b => over a b :: (a.inside ++ b.inside)

theorem self_inside (t : Tree) : t ∈ t.inside := by cases t <;> simp [inside]

/-- **The checker agrees with the plain powers wherever it does not refuse, and refuses just when a step leaves the limit** -/
theorem checked_iff (t : Tree) (d : Dim) :
    t.checked = some d ↔ t.type = d ∧ ∀ s ∈ t.inside, s.type.Fits := by
  induction t generalizing d with
  | leaf e =>
    simp only [checked, step, inside, type, List.mem_singleton, forall_eq]
    split <;> simp_all
  | times a b ha hb =>
    constructor
    · intro h
      simp only [checked, Option.bind_eq_bind, Option.bind_eq_some_iff] at h
      obtain ⟨x, hx, y, hy, hd⟩ := h
      rw [ha] at hx; rw [hb] at hy
      unfold step at hd; split at hd
      · rename_i fits
        simp only [Option.some.injEq] at hd
        refine ⟨by simp only [type, hx.1, hy.1, hd], ?_⟩
        intro s hs
        simp only [inside, List.mem_cons, List.mem_append] at hs
        rcases hs with rfl | hs | hs
        · simpa only [type, hx.1, hy.1] using fits
        · exact hx.2 s hs
        · exact hy.2 s hs
      · exact absurd hd (by simp)
    · intro ⟨hd, all_fit⟩
      have fa := (ha a.type).mpr ⟨rfl, fun s hs => all_fit s (by simp [inside, hs])⟩
      have fb := (hb b.type).mpr ⟨rfl, fun s hs => all_fit s (by simp [inside, hs])⟩
      have own := all_fit (times a b) (self_inside _)
      simp only [type] at own hd
      subst hd; simp [checked, fa, fb, step, own]
  | over a b ha hb =>
    constructor
    · intro h
      simp only [checked, Option.bind_eq_bind, Option.bind_eq_some_iff] at h
      obtain ⟨x, hx, y, hy, hd⟩ := h
      rw [ha] at hx; rw [hb] at hy
      unfold step at hd; split at hd
      · rename_i fits
        simp only [Option.some.injEq] at hd
        refine ⟨by simp only [type, hx.1, hy.1, hd], ?_⟩
        intro s hs
        simp only [inside, List.mem_cons, List.mem_append] at hs
        rcases hs with rfl | hs | hs
        · simpa only [type, hx.1, hy.1] using fits
        · exact hx.2 s hs
        · exact hy.2 s hs
      · exact absurd hd (by simp)
    · intro ⟨hd, all_fit⟩
      have fa := (ha a.type).mpr ⟨rfl, fun s hs => all_fit s (by simp [inside, hs])⟩
      have fb := (hb b.type).mpr ⟨rfl, fun s hs => all_fit s (by simp [inside, hs])⟩
      have own := all_fit (over a b) (self_inside _)
      simp only [type] at own hd
      subst hd; simp [checked, fa, fb, step, own]

end Tree

/-- Two bracketings that are both taken have one type -/
theorem taken_alike (s t : Tree) (d e : Dim) (hs : s.checked = some d) (ht : t.checked = some e)
    (above : s.parts.1.Perm t.parts.1) (below : s.parts.2.Perm t.parts.2) : d = e := by
  rw [Tree.checked_iff] at hs ht
  rw [← hs.1, ← ht.1]; exact brackets_do_not_matter s t above below

/-- **Brackets can decide whether the checker takes an expression.** `a * b / b` with `a: Length^12` and `b: Length` is refused, and
`a * (b / b)` is a `Length^12` -/
theorem brackets_can_decide :
    let a := Tree.leaf ⟨12, 0, 0, 0, 0⟩
    let b := Tree.leaf ⟨1, 0, 0, 0, 0⟩
    (Tree.over (.times a b) b).checked = none ∧ (Tree.times a (.over b b)).checked = some ⟨12, 0, 0, 0, 0⟩ := by
  decide

/-! ### Where they cannot -/

/-- No power of a dimension is past `n` -/
def Dim.Within (n : Int) (d : Dim) : Prop :=
  (-n ≤ d.length ∧ d.length ≤ n) ∧ (-n ≤ d.mass ∧ d.mass ≤ n) ∧ (-n ≤ d.time ∧ d.time ≤ n) ∧
    (-n ≤ d.temperature ∧ d.temperature ≤ n) ∧ (-n ≤ d.angle ∧ d.angle ≤ n)

/-- How many values an expression has -/
def Tree.count : Tree → Int
  | .leaf _ => 1
  | .times a b => a.count + b.count
  | .over a b => a.count + b.count

theorem Tree.count_pos (t : Tree) : 1 ≤ t.count := by
  induction t with
  | leaf => simp [count]
  | times a b ha hb => simp only [count]; omega
  | over a b ha hb => simp only [count]; omega

theorem within_count (n : Int) (t : Tree) (small : ∀ d ∈ t.parts.1 ++ t.parts.2, d.Within n) (pos : 0 ≤ n) :
    ∀ s ∈ t.inside, s.type.Within (n * t.count) := by
  have own (t : Tree) (small : ∀ d ∈ t.parts.1 ++ t.parts.2, d.Within n) : t.type.Within (n * t.count) := by
    induction t with
    | leaf d => simpa [Tree.type, Tree.count, Tree.parts] using small
    | times a b ha hb =>
      have := ha fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)
      have := hb fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)
      simp only [Tree.type, Tree.count, Dim.Within, Dim.times, Int.mul_add] at *; omega
    | over a b ha hb =>
      have := ha fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)
      have := hb fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)
      simp only [Tree.type, Tree.count, Dim.Within, Dim.over, Int.mul_add] at *; omega
  have wider (d : Dim) (a b : Int) (h : d.Within (n * a)) (le : a ≤ b) : d.Within (n * b) := by
    have := Int.mul_le_mul_of_nonneg_left le pos
    simp only [Dim.Within] at *; omega
  induction t with
  | leaf d => intro s hs; simp only [Tree.inside, List.mem_singleton] at hs; subst hs; exact own _ small
  | times a b ha hb =>
    intro s hs
    simp only [Tree.inside, List.mem_cons, List.mem_append] at hs
    have pa := a.count_pos; have pb := b.count_pos
    rcases hs with rfl | hs | hs
    · exact own _ small
    · exact wider _ _ _ (ha (fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)) s hs)
        (by simp only [Tree.count]; omega)
    · exact wider _ _ _ (hb (fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)) s hs)
        (by simp only [Tree.count]; omega)
  | over a b ha hb =>
    intro s hs
    simp only [Tree.inside, List.mem_cons, List.mem_append] at hs
    have pa := a.count_pos; have pb := b.count_pos
    rcases hs with rfl | hs | hs
    · exact own _ small
    · exact wider _ _ _ (ha (fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)) s hs)
        (by simp only [Tree.count]; omega)
    · exact wider _ _ _ (hb (fun d hd => small d (by simp only [Tree.parts, List.mem_append] at *; grind)) s hs)
        (by simp only [Tree.count]; omega)

/-- **Up to four values with a name are taken with any brackets**, as no named dimension has a power past 3 -/
theorem four_fit (t : Tree) (few : t.count ≤ 4) (named : ∀ d ∈ t.parts.1 ++ t.parts.2, d.Within 3) :
    t.checked = some t.type := by
  rw [Tree.checked_iff]
  refine ⟨rfl, fun s hs => ?_⟩
  have h := within_count 3 t named (by omega) s hs
  simp only [Dim.Within, Dim.Fits, most] at *; omega

/-- A fifth can be too many -/
theorem five_need_not_fit : ∃ t : Tree, t.count = 5 ∧ (∀ d ∈ t.parts.1 ++ t.parts.2, d.Within 3) ∧ t.checked = none := by
  let v := Tree.leaf ⟨3, 0, 0, 0, 0⟩
  exact ⟨.times (.times (.times (.times v v) v) v) v, by decide, by unfold Dim.Within; decide, by decide⟩

/-- `cubed` takes one step for what are two products. A power of three within the limit has its square within it too -/
theorem cube_is (d : Dim) (n : d.Fits) : step (d.power 3) = (Tree.times (.times (.leaf d) (.leaf d)) (.leaf d)).checked := by
  have three : d.power 3 = (d.times d).times d := by ext <;> simp only [Dim.power, Dim.times] <;> omega
  by_cases h : ((d.times d).times d).Fits
  · have two : (d.times d).Fits := by simp only [Dim.Fits, Dim.times, most] at *; omega
    simp [Tree.checked, step, three, h, two, n]
  · by_cases two : (d.times d).Fits <;> simp [Tree.checked, step, three, h, two, n]

end Units
