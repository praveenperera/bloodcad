/-!
Where the values of a run lie, as `Places` and `Place` of `place.rs`

The checker gives out places and the run makes banks for all of them. No place is given out twice, each one is inside of the banks, and what
is read at one is what was written there last. The kind that `read` and `write` compare is a part of the place here
-/

namespace Places

structure Place (Kind : Type) where
  kind : Kind
  at_ : Nat
deriving DecidableEq, Repr

variable {Kind V : Type} [DecidableEq Kind]

/-- How many places of each kind were given out -/
abbrev Given (Kind : Type) := List (Kind × Nat)

def count (out : Given Kind) (kind : Kind) : Nat :=
  match out with
  | [] => 0
  | (own, n) :: rest => if own = kind then n else count rest kind

/-- `Places::next` -/
def next (kind : Kind) : Given Kind → Place Kind × Given Kind
  | [] => (⟨kind, 0⟩, [(kind, 1)])
  | (own, n) :: rest =>
    if own = kind then (⟨kind, n⟩, (own, n + 1) :: rest)
    else let (place, rest) := next kind rest; (place, (own, n) :: rest)

/-- Places for values of these kinds, one after the other -/
def all : List Kind → Given Kind → List (Place Kind) × Given Kind
  | [], out => ([], out)
  | kind :: kinds, out =>
    let (place, out) := next kind out
    let (places, out) := all kinds out
    (place :: places, out)

abbrev Banks (Kind V : Type) := Kind → List (Option V)

/-- `Places::empty` -/
def empty (out : Given Kind) : Banks Kind V := fun kind => List.replicate (count out kind) none

/-- `Place::read`, where nothing stands for `misplaced` -/
def read (p : Place Kind) (b : Banks Kind V) : Option V := ((b p.kind)[p.at_]?).join

/-- `Place::write` -/
def write (p : Place Kind) (v : V) (b : Banks Kind V) : Option (Banks Kind V) :=
  if p.at_ < (b p.kind).length then some fun kind => if kind = p.kind then (b kind).set p.at_ (some v) else b kind else none

theorem next_at (kind : Kind) (out : Given Kind) : (next kind out).1 = ⟨kind, count out kind⟩ := by
  induction out with
  | nil => rfl
  | cons head rest ih =>
    obtain ⟨own, n⟩ := head
    simp only [next, count]
    split
    · rfl
    · exact ih

theorem next_count (kind other : Kind) (out : Given Kind) :
    count (next kind out).2 other = count out other + if other = kind then 1 else 0 := by
  induction out with
  | nil =>
    simp only [next, count]
    by_cases h : other = kind
    · simp [h]
    · simp [h, Ne.symm h]
  | cons head rest ih =>
    obtain ⟨own, n⟩ := head
    simp only [next]
    split
    · rename_i h
      subst h
      simp only [count]
      by_cases ho : own = other
      · simp [ho]
      · simp [ho, Ne.symm ho]
    · rename_i h
      simp only [count]
      by_cases ho : own = other
      · subst ho; simp [h]
      · simp only [ho, ite_false]; exact ih

/-- Each place is a new one, and lies inside of what the banks have in the end -/
theorem fresh (kinds : List Kind) : ∀ out : Given Kind,
    (∀ kind, count out kind ≤ count (all kinds out).2 kind)
    ∧ ∀ p ∈ (all kinds out).1, count out p.kind ≤ p.at_ ∧ p.at_ < count (all kinds out).2 p.kind := by
  induction kinds with
  | nil => intro out; exact ⟨fun _ => Nat.le_refl _, by simp [all]⟩
  | cons kind kinds ih =>
    intro out
    obtain ⟨more, inside⟩ := ih (next kind out).2
    have grows (own : Kind) : count out own ≤ count (next kind out).2 own := by rw [next_count]; omega
    refine ⟨fun own => Nat.le_trans (grows own) (more own), ?_⟩
    intro p hp
    simp only [all, List.mem_cons] at hp
    rcases hp with rfl | hp
    · simp only [next_at, all]
      refine ⟨Nat.le_refl _, ?_⟩
      have := more kind
      rw [next_count] at this
      simp only [ite_true] at this
      omega
    · obtain ⟨h1, h2⟩ := inside p hp
      exact ⟨Nat.le_trans (grows _) h1, h2⟩

/-- No place is given out twice -/
theorem each_once (kinds : List Kind) : ∀ out : Given Kind, (all kinds out).1.Nodup := by
  induction kinds with
  | nil => intro out; simp [all]
  | cons kind kinds ih =>
    intro out
    simp only [all, List.nodup_cons]
    refine ⟨fun hp => ?_, ih _⟩
    have := ((fresh kinds (next kind out).2).2 _ hp).1
    rw [next_at, next_count] at this
    simp at this
    omega

/-- Banks with room for all places that were given out -/
def Holds (out : Given Kind) (b : Banks Kind V) : Prop := ∀ kind, (b kind).length = count out kind

theorem empty_holds (out : Given Kind) : Holds out (empty out : Banks Kind V) := by
  intro kind; simp [empty]

/-- Before the first value comes, no place has one -/
theorem empty_has_none (out : Given Kind) (p : Place Kind) : read p (empty out : Banks Kind V) = none := by
  simp only [read, empty, List.getElem?_replicate]
  split <;> rfl

/-- A place that the checker gave out always takes a value. It reads as that value, and all others read as before -/
theorem own_value {kinds : List Kind} {out : Given Kind} {b : Banks Kind V} (hb : Holds (all kinds out).2 b)
    {p : Place Kind} (hp : p ∈ (all kinds out).1) (v : V) :
    ∃ after, write p v b = some after ∧ Holds (all kinds out).2 after ∧ ∀ q, read q after = if q = p then some v else read q b := by
  have hin : p.at_ < (b p.kind).length := by rw [hb]; exact ((fresh kinds out).2 p hp).2
  refine ⟨_, ite_eq_left hin, ?_, ?_⟩
  · intro kind
    by_cases h : kind = p.kind
    · simp only [h, ite_true, List.length_set]; exact hb _
    · simp only [h, ite_false]; exact hb _
  · intro q
    obtain ⟨kind, i⟩ := q
    obtain ⟨own, j⟩ := p
    simp only [read, Place.mk.injEq]
    by_cases h : kind = own
    · subst h
      by_cases hi : i = j
      · subst hi; simp [List.getElem?_set_self hin]
      · simp [hi, List.getElem?_set_ne (Ne.symm hi)]
    · simp [h]

end Places
