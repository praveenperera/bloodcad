import Strength.Evidence
import Strength.Time

/-!
What evidence against a part does to the careful end of a limit

Bars that were pulled and bars that carried a load for some time lie in one list, in any order and any number. Two statements are
needed. Evidence against a part never raises the careful end, and it is a cap on it. The first alone would also be true of a rule
that overlooks such evidence, and that is what went wrong with a bar that broke just when the asked time was over
-/

namespace Strength

/-- Bars under a load that stayed, until they broke or the test ended -/
structure Test extends Bars where
  stress : Rat
  hours : Rat
  broke : Bool

/-- It carried the load for at least so long, and nothing keeps it from standing for the part. For a load of a moment nothing has to -/
def Test.carriedIt (t : Test) (q : Question) (asked : Rat) : Bool := !t.broke && t.gaps q = [] && asked ≤ t.hours

/-- It broke by then. Bars that broke later say nothing about this time. How warm the test was does not matter, see `Bars.againstAnyWarmth` -/
def Test.brokeBy (t : Test) (q : Question) (asked : Rat) : Bool := t.broke && t.againstAnyWarmth q && t.hours ≤ asked

def Test.cap (t : Test) : Rat := t.stress / (3 / 2)

inductive Record where
  | pulled (m : Measurement)
  | stayed (t : Test)

/-- Whether it can carry an answer about strength -/
def Record.fits (q : Question) : Record → Bool
  | .pulled m => m.gaps q = []
  | .stayed _ => false

/-- The only records that can ever raise a careful end -/
def Record.held (q : Question) (asked : Rat) : Record → Bool
  | .pulled _ => false
  | .stayed t => t.carriedIt q asked

/-- Whether it speaks against the part, for a load that stays for so many hours, or for none -/
def Record.against (q : Question) (asked : Rat) : Record → Bool
  | .pulled m => m.toBars.against q
  | .stayed t => t.brokeBy q asked

def Record.cap : Record → Rat
  | .pulled m => m.values.cap
  | .stayed t => t.cap

/-- The careful end that a record gives where it carries the answer -/
def Record.careful : Record → Option Rat
  | .pulled m => m.ends.careful
  | .stayed _ => none

/-- The careful end of the limit. Something has to carry the answer, all that does needs a careful end, and for a load that stays a
test has to have lasted. After that the lowest number counts -/
def lowestEnd (e : List Record) (q : Question) (asked : Option Rat) : Option Rat :=
  let fits := e.filter (·.fits q)
  let held := asked.map fun h => ((e.filter (·.held q h)).map (·.cap)).max?
  if fits ≠ [] ∧ (∀ r ∈ fits, r.careful.isSome) ∧ held ≠ some none then
    (fits.filterMap (·.careful) ++ (held.bind id).toList ++ (e.filter (·.against q (asked.getD 0))).map (·.cap)).min?
  else none

/-- What it means that a stress lies below the careful end, without any order or count of the records -/
structure Allowed (e : List Record) (q : Question) (asked : Option Rat) (stress : Rat) : Prop where
  carried : ∃ r ∈ e, r.fits q = true
  careful : ∀ r ∈ e, r.fits q = true → ∃ c, r.careful = some c ∧ stress < c
  lasted : ∀ h, asked = some h → ∃ r ∈ e, r.held q h = true ∧ stress < r.cap
  capped : ∀ r ∈ e, r.against q (asked.getD 0) = true → stress < r.cap

theorem max?_lt (l : List Rat) (s m : Rat) (h : l.max? = some m) : s < m ↔ ∃ x ∈ l, s < x := by
  have := List.max?_eq_some_iff.mp h
  constructor
  · intro lt; exact ⟨m, this.1, lt⟩
  · rintro ⟨x, hx, lt⟩; have := this.2 x hx; grind

theorem min?_lt (l : List Rat) (s : Rat) : (∃ c, l.min? = some c ∧ s < c) ↔ l ≠ [] ∧ ∀ x ∈ l, s < x := by
  cases h : l.min? with
  | none => simp [List.min?_eq_none_iff.mp h]
  | some m =>
    have := List.min?_eq_some_iff.mp h
    constructor
    · rintro ⟨c, e, lt⟩
      cases e
      exact ⟨by intro n; simp [n] at h, fun x hx => by have := this.2 x hx; grind⟩
    · rintro ⟨_, all⟩; exact ⟨m, rfl, all m this.1⟩

/-- The careful end is what this says, so all that follows can speak of `Allowed` -/
theorem below_lowestEnd (e : List Record) (q : Question) (asked : Option Rat) (s : Rat) :
    (∃ c, lowestEnd e q asked = some c ∧ s < c) ↔ Allowed e q asked s := by
  constructor
  · rintro ⟨c, h, lt⟩
    unfold lowestEnd at h
    simp only at h
    split at h
    · next ok =>
      obtain ⟨some, careful, lasts⟩ := ok
      have all := ((min?_lt _ s).mp ⟨c, h, lt⟩).2
      simp only [List.mem_append, List.mem_filterMap, List.mem_filter, List.mem_map] at all
      refine ⟨?_, ?_, ?_, ?_⟩
      · obtain ⟨r, hr⟩ := List.exists_mem_of_ne_nil _ some
        rw [List.mem_filter] at hr; exact ⟨r, hr⟩
      · intro r hr fr
        obtain ⟨c, hc⟩ := Option.isSome_iff_exists.mp (careful r (by simp [hr, fr]))
        exact ⟨c, hc, all c (.inl (.inl ⟨r, ⟨hr, fr⟩, hc⟩))⟩
      · intro time ha
        subst ha
        cases m : ((e.filter (·.held q time)).map (·.cap)).max? with
        | none => simp [m] at lasts
        | some m' =>
          have lt := all m' (.inl (.inr (by simp [m])))
          obtain ⟨x, hx, lt⟩ := (max?_lt _ s m' m).mp lt
          simp only [List.mem_map, List.mem_filter] at hx
          obtain ⟨r, ⟨hr, h⟩, rfl⟩ := hx
          exact ⟨r, hr, h, lt⟩
      · intro r hr ha; exact all _ (.inr ⟨r, ⟨hr, ha⟩, rfl⟩)
    · cases h
  · rintro ⟨⟨r, hr, fr⟩, careful, lasted, capped⟩
    unfold lowestEnd
    simp only
    have ok : e.filter (·.fits q) ≠ [] ∧ (∀ r ∈ e.filter (·.fits q), r.careful.isSome)
        ∧ (asked.map fun h => ((e.filter (·.held q h)).map (·.cap)).max?) ≠ some none := by
      refine ⟨?_, ?_, ?_⟩
      · intro n; have : r ∈ e.filter (·.fits q) := by simp [hr, fr]
        rw [n] at this; cases this
      · intro r hr; rw [List.mem_filter] at hr
        obtain ⟨c, hc, _⟩ := careful r hr.1 hr.2; simp [hc]
      · cases asked with
        | none => simp
        | some h =>
          obtain ⟨r, hr, hh, _⟩ := lasted h rfl
          intro n
          simp only [Option.map_some, Option.some.injEq, List.max?_eq_none_iff, List.map_eq_nil_iff, List.filter_eq_nil_iff] at n
          exact n r hr hh
    rw [ite_eq_left_of_eq_true _ _ (eq_true ok), min?_lt]
    obtain ⟨c, hc, lt⟩ := careful r hr fr
    refine ⟨?_, ?_⟩
    · intro n
      have : c ∈ (e.filter (·.fits q)).filterMap (·.careful) := by
        rw [List.mem_filterMap]; exact ⟨r, by simp [hr, fr], hc⟩
      simp only [List.append_eq_nil_iff] at n
      rw [n.1.1] at this; cases this
    · intro x hx
      simp only [List.mem_append, List.mem_filterMap, List.mem_filter, List.mem_map] at hx
      rcases hx with (⟨r, ⟨hr, fr⟩, hx⟩ | hx) | ⟨r, ⟨hr, ha⟩, rfl⟩
      · obtain ⟨c, hc, lt⟩ := careful r hr fr
        rw [hc] at hx; cases hx; exact lt
      · cases asked with
        | none => simp at hx
        | some h =>
          obtain ⟨r, hr, hh, lt⟩ := lasted h rfl
          simp only [Option.map_some, Option.bind_some, id, Option.mem_toList] at hx
          exact (max?_lt _ s x hx).mpr ⟨r.cap, by rw [List.mem_map]; exact ⟨r, by simp [hr, hh], rfl⟩, lt⟩
      · exact capped r hr ha

/-- When every stress that is allowed with more records is allowed with fewer, more records never raise the careful end -/
theorem lowestEnd_mono (e more : List Record) (q : Question) (asked : Option Rat) (moves : ∀ s, Allowed more q asked s → Allowed e q asked s)
    (d : Rat) (h : lowestEnd more q asked = some d) : ∃ c, lowestEnd e q asked = some c ∧ d ≤ c := by
  -- a stress a little below `d` is allowed, and so is every one between `c` and `d` if `c` were lower
  obtain ⟨c, hc, _⟩ := (below_lowestEnd e q asked (d - 1)).mpr (moves _ ((below_lowestEnd more q asked _).mp ⟨d, h, by grind⟩))
  refine ⟨c, hc, ?_⟩
  apply Classical.byContradiction
  intro no
  obtain ⟨c', hc', lt⟩ := (below_lowestEnd e q asked c).mpr (moves _ ((below_lowestEnd more q asked c).mp ⟨d, h, by grind⟩))
  rw [hc] at hc'; cases hc'; grind

/-- **Only a test that fits in every respect, lasted long enough and held can raise a careful end.** Whatever else is added, in any
number and at any place in the list, leaves it where it was or lowers it, once there is something that carries the answer -/
theorem only_held_raises (e more : List Record) (q : Question) (asked : Option Rat) (d : Rat)
    (keeps : ∀ r ∈ e, r ∈ more) (added : ∀ r ∈ more, r ∈ e ∨ ∀ h, asked = some h → r.held q h = false)
    (carried : ∃ r ∈ e, r.fits q = true) (h : lowestEnd more q asked = some d) : ∃ c, lowestEnd e q asked = some c ∧ d ≤ c := by
  refine lowestEnd_mono e more q asked ?_ d h
  intro s a
  refine ⟨carried, fun r hr => a.careful r (keeps r hr), ?_, fun r hr => a.capped r (keeps r hr)⟩
  intro h ha
  obtain ⟨r, hr, hh, lt⟩ := a.lasted h ha
  rcases added r hr with old | new
  · exact ⟨r, old, hh, lt⟩
  · rw [new h ha] at hh; cases hh

/-- What speaks against the part is never such a test -/
theorem against_never_held (r : Record) (q : Question) (h : Rat) (a : r.against q h = true) : r.held q h = false := by
  cases r <;> simp_all [Record.against, Record.held, Test.brokeBy, Test.carriedIt]

/-- **Evidence against the part never raises the careful end** -/
theorem against_never_raises (e : List Record) (r : Record) (q : Question) (asked : Option Rat) (d : Rat)
    (a : r.against q (asked.getD 0) = true) (carried : ∃ r ∈ e, r.fits q = true) (h : lowestEnd (r :: e) q asked = some d) :
    ∃ c, lowestEnd e q asked = some c ∧ d ≤ c := by
  refine only_held_raises e (r :: e) q asked d (fun _ => List.mem_cons_of_mem _) ?_ carried h
  intro k hk
  rcases List.mem_cons.mp hk with rfl | old
  · right; intro time e; subst e; exact against_never_held _ q time a
  · exact .inl old

/-- **And each of them is a cap**, so none is overlooked. This is what a bar broke that failed just at the asked time -/
theorem against_caps (e : List Record) (r : Record) (q : Question) (asked : Option Rat) (c : Rat) (hr : r ∈ e)
    (a : r.against q (asked.getD 0) = true) (h : lowestEnd e q asked = some c) : c ≤ r.cap := by
  apply Classical.byContradiction
  intro no
  have := ((below_lowestEnd e q asked r.cap).mp ⟨c, h, by grind⟩).capped r hr a
  grind

/-- **Held and broken bars of one kind count alike**: where a test that held would carry the answer, the same one broken by then is a cap -/
theorem broken_counts_like_held (t : Test) (q : Question) (asked : Rat) (soon : t.hours ≤ asked) (fits : t.gaps q = []) (broke : t.broke = true) :
    (Record.stayed t).against q asked = true := by
  simp [Record.against, Test.brokeBy, broke, soon, Bars.fits_against _ _ fits]

/-- A bar that broke does not even need that something carried the answer before: **it never turns another answer into `Holds`** -/
theorem broken_never_holds (e : List Record) (t : Test) (q : Question) (asked : Option Rat) (upper : Option Rat) (broke : t.broke = true)
    (h : decideEnds q.range ⟨lowestEnd (.stayed t :: e) q asked, upper⟩ q.safety = .holds) :
    decideEnds q.range ⟨lowestEnd e q asked, upper⟩ q.safety = .holds := by
  rw [decideEnds_holds] at h ⊢
  have a := (below_lowestEnd _ q asked _).mp h
  refine (below_lowestEnd _ q asked _).mpr ⟨?_, fun r hr => a.careful r (List.mem_cons_of_mem _ hr), ?_, fun r hr => a.capped r (List.mem_cons_of_mem _ hr)⟩
  · obtain ⟨r, hr, f⟩ := a.carried
    rcases List.mem_cons.mp hr with rfl | old
    · cases f
    · exact ⟨r, old, f⟩
  · intro h ha
    obtain ⟨r, hr, hh, lt⟩ := a.lasted h ha
    rcases List.mem_cons.mp hr with rfl | old
    · simp [Record.held, Test.carriedIt, broke] at hh
    · exact ⟨r, old, hh, lt⟩

/-- For bars that were pulled it takes one other that carries the answer. Without any, a bar that fits is the evidence itself -/
theorem against_never_holds (e : List Record) (r : Record) (q : Question) (asked : Option Rat) (upper : Option Rat)
    (a : r.against q (asked.getD 0) = true) (carried : ∃ r ∈ e, r.fits q = true)
    (h : decideEnds q.range ⟨lowestEnd (r :: e) q asked, upper⟩ q.safety = .holds) :
    decideEnds q.range ⟨lowestEnd e q asked, upper⟩ q.safety = .holds := by
  rw [decideEnds_holds] at h ⊢
  obtain ⟨d, hd, lt⟩ := h
  obtain ⟨c, hc, le⟩ := against_never_raises e r q asked d a carried hd
  exact ⟨c, hc, by grind⟩

/-- **Not one hour longer than tested**: without a test that fits, lasted and held there is no careful end for a load that stays -/
theorem staying_needs_a_test (e : List Record) (q : Question) (h c : Rat) (s : lowestEnd e q (some h) = some c) :
    ∃ r ∈ e, r.held q h = true := by
  obtain ⟨r, hr, hh, _⟩ := ((below_lowestEnd e q (some h) (c - 1)).mp ⟨c, s, by grind⟩).lasted h rfl
  exact ⟨r, hr, hh⟩

/-- For a load of a moment this is the rule of `answer`, which judges one measurement after the other -/
theorem answer_is_lowestEnd (e : List Measurement) (q : Question) :
    answer e q = .holds ↔ ∃ c, lowestEnd (e.map .pulled) q none = some c ∧ q.range.high * q.safety.times < c := by
  rw [below_lowestEnd]
  constructor
  · intro h
    obtain ⟨_, fit, caps⟩ := answer_holds e q h
    have own := h
    simp only [answer] at own
    split at own
    · cases own
    rw [verdictOf_holds] at own
    obtain ⟨m, hm⟩ := List.exists_mem_of_ne_nil _ (fun n => own.1 (by rw [n]; rfl) : e.filter (·.gaps q = []) ≠ [])
    simp only [List.mem_filter, decide_eq_true_eq] at hm
    refine ⟨⟨.pulled m, List.mem_map.mpr ⟨m, hm.1, rfl⟩, by simp [Record.fits, hm.2]⟩, ?_, ?_, ?_⟩
    · intro r hr f
      obtain ⟨m, hm, rfl⟩ := List.mem_map.mp hr
      exact fit m hm (by simpa [Record.fits] using f)
    · intro h n; cases n
    · intro r hr a
      obtain ⟨m, hm, rfl⟩ := List.mem_map.mp hr
      exact caps m hm a
  · rintro ⟨⟨r, hr, f⟩, careful, _, capped⟩
    obtain ⟨m, hm, rfl⟩ := List.mem_map.mp hr
    have g : m.gaps q = [] := by simpa [Record.fits] using f
    have own : verdictOf ((e.filter (·.gaps q = [])).map fun m => decideEnds q.range m.ends q.safety) = .holds := by
      rw [verdictOf_holds]
      refine ⟨?_, ?_⟩
      · intro n
        have : m ∈ e.filter (·.gaps q = []) := by simp [hm, g]
        rw [List.map_eq_nil_iff] at n; rw [n] at this; cases this
      · intro v hv
        obtain ⟨k, hk, rfl⟩ := List.mem_map.mp hv
        simp only [List.mem_filter, decide_eq_true_eq] at hk
        exact (decideEnds_holds _ _ _).mpr (careful (.pulled k) (List.mem_map.mpr ⟨k, hk.1, rfl⟩) (by simp [Record.fits, hk.2]))
    have all : e.all (fun m => !m.against q || q.range.high * q.safety.times < m.values.cap) = true := by
      rw [List.all_eq_true]; intro k hk
      cases a : k.against q
      · simp
      · simpa [Record.cap] using capped (.pulled k) (List.mem_map.mpr ⟨k, hk, rfl⟩) (by simpa [Record.against] using a)
    simp [answer, own, all]

/-! ### An example that meets the conditions: 45 MPa for a moment, 9 MPa held for 200 h, and a bar that broke under 3 MPa at 100 h -/

def somebody : Bars where
  product := ⟨"maker", "line", .unsaid, .unsaid⟩
  tested := .line
  direction := .said .acrossLayers
  specimen := .printed (.said 100)
  warmth := .said 23
  treatment := .said none
  water := .unsaid
  confirmed := true
  way := .unsaid

def asks : Question where
  product := ⟨"maker", "line", .unsaid, .unsaid⟩
  variant := .color "black"
  direction := .acrossLayers
  warmest := 23
  treatment := none
  damp := false
  range := ⟨1, 1, by decide, by decide⟩
  safety := ⟨2, by decide⟩

def before : List Record := [.pulled ⟨somebody, .bars [45, 45, 45]⟩, .stayed ⟨somebody, 9, 200, false⟩]
def broken : Record := .stayed ⟨somebody, 3, 100, true⟩

theorem broke_at_that_very_time : lowestEnd before asks (some 100) = some 6 ∧ broken.against asks 100 = true
    ∧ lowestEnd (broken :: before) asks (some 100) = some 2 ∧ lowestEnd (broken :: before) asks (some 99) = some 6
    ∧ lowestEnd before asks none = some 30 := by decide +kernel

def upright45 : Record := .pulled ⟨somebody, .bars [45, 45, 45]⟩

/-- **To overlook it satisfies the first statement and not the second**, so both are needed -/
theorem never_raising_is_not_enough : ∃ rule : List Record → Option Rat,
    (∀ e, rule (broken :: e) = rule e) ∧ ∃ c, rule (broken :: before) = some c ∧ broken.cap < c := by
  refine ⟨fun e => lowestEnd (e.filter fun r => !(match r with | .stayed t => t.broke | _ => false)) asks (some 100), ?_, 6, ?_, ?_⟩
  · intro e; simp [broken]
  · decide +kernel
  · decide +kernel

end Strength
