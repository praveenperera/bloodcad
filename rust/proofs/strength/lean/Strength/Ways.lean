import Strength.Against

/-!
Loads that stay, and bars that were printed in several ways

Within one way of printing the best test that held counts. Across the ways the lowest of these does, and a way without a test that lasted
is a gap. Who names the way of the part gets the tests of that way only. The two rules cannot be played against each other: a test never
helps another way, and to name none gives no more than to name the worst one that is known
-/

namespace Strength

def Record.bars : Record → Bars
  | .pulled m => m.toBars
  | .stayed t => t.toBars

/-- What counts for one way: of the tests that held only its own, and everything else as before -/
def ofWay (e : List Record) (q : Question) (h : Rat) (w : Way) : List Record := e.filter fun r => !r.held q h || r.bars.way = w

/-- And if the user has named it, without bars that broke in a way that is ruled out by that. Those are shown and do not count -/
def Record.ruledOut (w : Way) : Record → Bool
  | .pulled _ => false
  | .stayed t => t.broke && t.way.clashes w

def named (e : List Record) (q : Question) (h : Rat) (w : Way) : Option Rat :=
  lowestEnd ((ofWay e q h w).filter (!·.ruledOut w)) q (some h)

/-- Whether nobody knows how long bars of this way last. For one that is known from pulls alone that is so when it is known to differ from
every way that held: a setting that one of the two does not name is no known difference -/
def Record.opens (e : List Record) (q : Question) (h : Rat) : Record → Bool
  | .pulled m => e.all fun r => !r.held q h || m.way.clashes r.bars.way
  | .stayed _ => true

/-- The ways that the sources of the product name as far as they count, and those of the tests that held -/
def ways (e : List Record) (q : Question) (h : Rat) : List Way :=
  (e.filter fun r => (r.bars.product.fits q.product && r.bars.way ≠ .unsaid && r.opens e q h) || r.held q h).map (·.bars.way)

/-- The lowest of all, or nothing if there is none or one of them is missing -/
def lowestOf : List (Option Rat) → Option Rat
  | [] => none
  | [a] => a
  | a :: rest => match a, lowestOf rest with
    | some a, some b => some (min a b)
    | _, _ => none

def unnamed (e : List Record) (q : Question) (h : Rat) : Option Rat := lowestOf ((ways e q h).map fun w => lowestEnd (ofWay e q h w) q (some h))

theorem lowestOf_some (l : List (Option Rat)) (c : Rat) : lowestOf l = some c ↔ some c ∈ l ∧ ∀ a ∈ l, ∃ x, a = some x ∧ c ≤ x := by
  induction l generalizing c with
  | nil => simp [lowestOf]
  | cons a rest ih => cases rest with
    | nil =>
      simp only [lowestOf, List.mem_singleton]
      constructor
      · rintro rfl; exact ⟨rfl, by rintro _ rfl; exact ⟨c, rfl, by grind⟩⟩
      · rintro ⟨h, _⟩; exact h.symm
    | cons b more =>
      cases a with
      | none =>
        simp only [lowestOf]
        constructor
        · intro h; cases h
        · rintro ⟨_, h⟩; obtain ⟨x, hx, _⟩ := h none (by simp); cases hx
      | some a =>
        cases r : lowestOf (b :: more) with
        | none =>
          simp only [lowestOf, r]
          constructor
          · intro h; cases h
          · rintro ⟨_, h⟩
            exfalso
            have all : ∀ (l : List (Option Rat)), l ≠ [] → (∀ a ∈ l, ∃ x, a = some x) → ∃ d, lowestOf l = some d := by
              intro l
              induction l with
              | nil => intro n; exact absurd rfl n
              | cons a t it => intro _ g; cases t with
                | nil => obtain ⟨x, hx⟩ := g a (by simp); exact ⟨x, by simp [lowestOf, hx]⟩
                | cons b t =>
                  obtain ⟨x, hx⟩ := g a (by simp)
                  obtain ⟨d, hd⟩ := it (by simp) (fun a ha => g a (List.mem_cons_of_mem _ ha))
                  exact ⟨min x d, by simp only [lowestOf, hx, hd]⟩
            obtain ⟨d, hd⟩ := all (b :: more) (by simp) (fun a ha => by obtain ⟨x, hx, _⟩ := h a (List.mem_cons_of_mem _ ha); exact ⟨x, hx⟩)
            rw [r] at hd; cases hd
        | some d =>
          have rest := (ih d).mp r
          simp only [lowestOf, r, Option.some.injEq]
          constructor
          · rintro rfl
            refine ⟨?_, ?_⟩
            · by_cases h : a ≤ d
              · have : min a d = a := by grind
                rw [this]; simp
              · have : min a d = d := by grind
                rw [this]; exact List.mem_cons_of_mem _ rest.1
            · intro x hx
              rcases List.mem_cons.mp hx with rfl | hx
              · exact ⟨a, rfl, by grind⟩
              · obtain ⟨y, hy, le⟩ := rest.2 x hx; exact ⟨y, hy, by grind⟩
          · rintro ⟨mem, all⟩
            obtain ⟨x, hx, le⟩ := all (some a) (by simp); cases hx
            obtain ⟨y, hy, le'⟩ := all (some d) (List.mem_cons_of_mem _ rest.1); cases hy
            rcases List.mem_cons.mp mem with h | h
            · cases h; grind
            · obtain ⟨z, hz, le''⟩ := rest.2 _ h; cases hz; grind

theorem unnamed_below (e : List Record) (q : Question) (h c : Rat) (u : unnamed e q h = some c) (w : Way) (hw : w ∈ ways e q h) :
    ∃ d, lowestEnd (ofWay e q h w) q (some h) = some d ∧ c ≤ d :=
  ((lowestOf_some _ c).mp u).2 _ (List.mem_map.mpr ⟨w, hw, rfl⟩)

/-- **To name no way never gives more than to name any of those that are known**, so also not more than the worst one, and where one
of them has no answer there is none without a name either -/
theorem unnamed_is_no_better (e : List Record) (q : Question) (h c : Rat) (u : unnamed e q h = some c) (w : Way) (hw : w ∈ ways e q h) :
    ∃ d, named e q h w = some d ∧ c ≤ d := by
  obtain ⟨d, hd, le⟩ := unnamed_below e q h c u w hw
  have sub : ∀ s, Allowed (ofWay e q h w) q (some h) s → Allowed ((ofWay e q h w).filter (!·.ruledOut w)) q (some h) s := by
    intro s a
    refine ⟨?_, fun r hr => a.careful r (List.mem_filter.mp hr).1, ?_, fun r hr => a.capped r (List.mem_filter.mp hr).1⟩
    · obtain ⟨r, hr, f⟩ := a.carried
      refine ⟨r, List.mem_filter.mpr ⟨hr, ?_⟩, f⟩
      cases r with
      | pulled m => rfl
      | stayed t => cases f
    · intro h' ha
      obtain ⟨r, hr, hh, lt⟩ := a.lasted h' ha
      refine ⟨r, List.mem_filter.mpr ⟨hr, ?_⟩, hh, lt⟩
      cases r with
      | pulled m => rfl
      | stayed t => simp_all [Record.held, Test.carriedIt, Record.ruledOut]
  obtain ⟨x, hx, le'⟩ := lowestEnd_mono _ _ q (some h) sub d hd
  exact ⟨x, hx, by grind⟩

/-- **A named way needs its own test**: one of just that way that fits, lasted long enough and held -/
theorem named_has_its_own (e : List Record) (q : Question) (h c : Rat) (w : Way) (n : named e q h w = some c) :
    ∃ r ∈ e, r.held q h = true ∧ r.bars.way = w := by
  obtain ⟨r, hr, hh⟩ := staying_needs_a_test _ q h c n
  have := (List.mem_filter.mp (List.mem_filter.mp hr).1)
  exact ⟨r, this.1, hh, by simpa [hh] using this.2⟩

/-- **And without a name, every way that is known needs one** -/
theorem unnamed_has_all (e : List Record) (q : Question) (h c : Rat) (u : unnamed e q h = some c) :
    ∀ w ∈ ways e q h, ∃ r ∈ e, r.held q h = true ∧ r.bars.way = w := by
  intro w hw
  obtain ⟨d, hd, _⟩ := unnamed_is_no_better e q h c u w hw
  exact named_has_its_own e q h d w hd

/-- A test of another way, or one that did not hold, adds nothing that helps this one -/
theorem ofWay_cons (e : List Record) (t : Test) (q : Question) (h : Rat) (w : Way) (other : t.way ≠ w ∨ t.carriedIt q h = false) (s : Rat) :
    Allowed (ofWay (.stayed t :: e) q h w) q (some h) s → Allowed (ofWay e q h w) q (some h) s := by
  intro a
  have keeps : ∀ r ∈ ofWay e q h w, r ∈ ofWay (.stayed t :: e) q h w := by
    intro r hr; simp only [ofWay, List.mem_filter] at hr ⊢; exact ⟨List.mem_cons_of_mem _ hr.1, hr.2⟩
  have back : ∀ r ∈ ofWay (.stayed t :: e) q h w, r = .stayed t ∨ r ∈ ofWay e q h w := by
    intro r hr; simp only [ofWay, List.mem_filter, List.mem_cons] at hr ⊢
    rcases hr.1 with rfl | old
    · exact .inl rfl
    · exact .inr ⟨old, hr.2⟩
  refine ⟨?_, fun r hr => a.careful r (keeps r hr), ?_, fun r hr => a.capped r (keeps r hr)⟩
  · obtain ⟨r, hr, f⟩ := a.carried
    rcases back r hr with rfl | old
    · cases f
    · exact ⟨r, old, f⟩
  · intro h' ha
    cases ha
    obtain ⟨r, hr, hh, lt⟩ := a.lasted h rfl
    rcases back r hr with rfl | old
    · exfalso
      simp only [ofWay, List.mem_filter] at hr
      have hw := hr.2
      simp only [Record.held] at hh
      rcases other with o | o
      · simp [Record.held, hh, Record.bars, o] at hw
      · rw [o] at hh; cases hh
    · exact ⟨r, old, hh, lt⟩

/-- **A test never helps another way.** For a named one it raises nothing, and where there was a gap there still is one -/
theorem test_helps_no_other_way (e : List Record) (t : Test) (q : Question) (h d : Rat) (w : Way) (other : t.way ≠ w)
    (n : named (.stayed t :: e) q h w = some d) : ∃ c, named e q h w = some c ∧ d ≤ c := by
  refine lowestEnd_mono _ _ q (some h) ?_ d n
  intro s a
  -- both filters keep what they kept, and the test itself is of another way
  have keeps : ∀ r ∈ (ofWay e q h w).filter (!·.ruledOut w), r ∈ (ofWay (.stayed t :: e) q h w).filter (!·.ruledOut w) := by
    intro r hr; simp only [ofWay, List.mem_filter] at hr ⊢; exact ⟨⟨List.mem_cons_of_mem _ hr.1.1, hr.1.2⟩, hr.2⟩
  have back : ∀ r ∈ (ofWay (.stayed t :: e) q h w).filter (!·.ruledOut w), r = .stayed t ∨ r ∈ (ofWay e q h w).filter (!·.ruledOut w) := by
    intro r hr; simp only [ofWay, List.mem_filter, List.mem_cons] at hr ⊢
    rcases hr.1.1 with rfl | old
    · exact .inl rfl
    · exact .inr ⟨⟨old, hr.1.2⟩, hr.2⟩
  refine ⟨?_, fun r hr => a.careful r (keeps r hr), ?_, fun r hr => a.capped r (keeps r hr)⟩
  · obtain ⟨r, hr, f⟩ := a.carried
    rcases back r hr with rfl | old
    · cases f
    · exact ⟨r, old, f⟩
  · intro h' ha
    cases ha
    obtain ⟨r, hr, hh, lt⟩ := a.lasted h rfl
    rcases back r hr with rfl | old
    · exfalso
      simp only [ofWay, List.mem_filter] at hr
      have hw := hr.1.2
      simp only [Record.held] at hh
      simp [Record.held, hh, Record.bars, other] at hw
    · exact ⟨r, old, hh, lt⟩

/-- **Without a name, a test of a way that was not known never helps**: it raises nothing and fills no gap of the others, as long as the
ways that are known are known to differ from it -/
theorem new_way_never_helps (e : List Record) (t : Test) (q : Question) (h d : Rat) (new : t.way ∉ ways e q h) (some_way : ways e q h ≠ [])
    (differ : ∀ w ∈ ways e q h, w.clashes t.way = true)
    (u : unnamed (.stayed t :: e) q h = some d) : ∃ c, unnamed e q h = some c ∧ d ≤ c := by
  have each : ∀ w ∈ ways e q h, ∃ c, lowestEnd (ofWay e q h w) q (some h) = some c ∧ d ≤ c := by
    intro w hw
    have hw' : w ∈ ways (.stayed t :: e) q h := by
      have apart := differ w hw
      simp only [ways, List.mem_map, List.mem_filter] at hw ⊢
      obtain ⟨r, ⟨hr, hp⟩, rfl⟩ := hw
      refine ⟨r, ⟨List.mem_cons_of_mem _ hr, ?_⟩, rfl⟩
      cases r with
      | stayed s => exact hp
      | pulled m =>
        simp only [Record.opens, List.all_cons, Bool.or_eq_true, Bool.and_eq_true] at hp ⊢
        exact hp.imp (fun k => ⟨k.1, .inr apart, k.2⟩) id
    obtain ⟨x, hx, le⟩ := unnamed_below _ q h d u w hw'
    have other : t.way ≠ w := by intro eq; rw [eq] at new; exact new hw
    obtain ⟨c, hc, le'⟩ := lowestEnd_mono _ _ q (some h) (ofWay_cons e t q h w (.inl other)) x hx
    exact ⟨c, hc, by grind⟩
  have lowest : ∀ l : List (Option Rat), l ≠ [] → (∀ a ∈ l, ∃ x, a = some x ∧ d ≤ x) → ∃ c, lowestOf l = some c ∧ d ≤ c := by
    intro l
    induction l with
    | nil => intro n; exact absurd rfl n
    | cons a rest ih => intro _ g; cases rest with
      | nil => obtain ⟨x, hx, le⟩ := g a (by simp); exact ⟨x, by simp [lowestOf, hx], le⟩
      | cons b more =>
        obtain ⟨x, hx, le⟩ := g a (by simp)
        obtain ⟨y, hy, le'⟩ := ih (by simp) (fun a ha => g a (List.mem_cons_of_mem _ ha))
        exact ⟨min x y, by simp only [lowestOf, hx, hy], by grind⟩
  refine lowest _ (by simpa using some_way) ?_
  intro a ha
  obtain ⟨w, hw, rfl⟩ := List.mem_map.mp ha
  exact each w hw

theorem ends_in_order (m : Measurement) (c u : Rat) (hc : m.ends.careful = some c) (hu : m.ends.upper = some u) : c ≤ u := by
  have v : m.values.ends.careful = some c ∧ m.values.ends.upper = some u := by
    unfold Measurement.ends at hc hu; split at hc <;> simp_all
  cases e : m.values with
  | bars all =>
    rw [e] at v
    have := bars_careful all c v.1
    have h := v.2; simp only [Values.ends, Option.some.injEq] at h; grind
  | spread a s =>
    rw [e] at v
    have := spread_careful a s c v.1
    have h := v.2; simp only [Values.ends, Option.some.injEq] at h; grind
  | average a => rw [e] at v; exact absurd v.1 (by simp [Values.ends])

/-- **What fails never holds, whatever is added**: once a pulled bar that fits puts the part above its upper end, no list with that bar in
it allows the demand. This needs no word on ways, as pulled bars count for all of them -/
theorem failure_never_holds (e : List Record) (m : Measurement) (q : Question) (asked : Option Rat) (u demand : Rat)
    (hm : .pulled m ∈ e) (fit : m.gaps q = []) (hu : m.ends.upper = some u) (fails : u ≤ demand) : ¬ Allowed e q asked demand := by
  intro a
  obtain ⟨c, hc, lt⟩ := a.careful _ hm (by simp [Record.fits, fit])
  have := ends_in_order m c u hc hu
  grind

/-- So a verdict is not turned either, with a way named or without -/
theorem failing_stays (e : List Record) (m : Measurement) (q : Question) (h u : Rat) (w : Way) (up : Option Rat) (hm : .pulled m ∈ e)
    (fit : m.gaps q = []) (hu : m.ends.upper = some u) (fails : u ≤ q.range.high * q.safety.times) :
    decideEnds q.range ⟨named e q h w, up⟩ q.safety ≠ .holds ∧ decideEnds q.range ⟨unnamed e q h, up⟩ q.safety ≠ .holds := by
  have never : ∀ w, ¬ ∃ c, named e q h w = some c ∧ q.range.high * q.safety.times < c := by
    intro w hold
    refine failure_never_holds _ m q (some h) u _ ?_ fit hu fails ((below_lowestEnd _ _ _ _).mp hold)
    simp [ofWay, Record.held, Record.ruledOut, hm]
  refine ⟨fun d => never w ((decideEnds_holds _ _ _).mp d), fun d => ?_⟩
  obtain ⟨c, hc, lt⟩ := (decideEnds_holds _ _ _).mp d
  simp only at hc
  have some_way : ways e q h ≠ [] := by intro n; simp [unnamed, n, lowestOf] at hc
  obtain ⟨w, hw⟩ := List.exists_mem_of_ne_nil _ some_way
  obtain ⟨x, hx, le⟩ := unnamed_is_no_better e q h c hc w hw
  exact never w ⟨x, hx, by grind⟩

/-! ### Examples: slow prints that held 9 MPa for 200 h, and fast ones that held 3 -/

def slow : Way := { Way.unsaid with speed := .said 30 }
def fast : Way := { Way.unsaid with speed := .said 200 }
def test (w : Way) (stress hours : Rat) (broke : Bool) : Record := .stayed ⟨{ somebody with way := w }, stress, hours, broke⟩

theorem slow_and_fast :
    let e := [upright45, test slow 9 200 false, test fast 3 200 false]
    unnamed e asks 100 = some 2 ∧ named e asks 100 slow = some 6 ∧ named e asks 100 fast = some 2
      ∧ named e asks 100 .unsaid = none := by decide +kernel

/-- Within one way the best test counts, and a way without one that lasted is a gap for who names none, or that one -/
theorem best_within_and_gap :
    let e := [upright45, test slow 9 200 false, test slow 6 500 false, test fast 12 50 false]
    named e asks 100 slow = some 6 ∧ unnamed e asks 100 = none ∧ named e asks 100 fast = none := by decide +kernel

/-- A bar that broke counts against every way, unless the named one rules it out. One that does not say its speed is not ruled out -/
theorem broken_in_another_way :
    let e := [upright45, test slow 9 200 false, test fast 3 200 false, test fast 1.5 50 true]
    let doubt := [upright45, test slow 9 200 false, test .unsaid 1.5 50 true]
    unnamed e asks 100 = some 1 ∧ named e asks 100 slow = some 6 ∧ named doubt asks 100 slow = some 1 := by decide +kernel

/-- **A way that is known from pulls alone** is a gap when it is known to differ from every way that held. One that may be the tested way,
as far as anybody says, is none -/
theorem ways_of_pulls :
    let pulls (w : Way) : Record := .pulled ⟨{ somebody with way := w }, .bars [45, 45, 45]⟩
    let warmNozzle : Way := { Way.unsaid with nozzle := .said 230 }
    unnamed [pulls fast, test slow 9 200 false] asks 100 = none ∧ named [pulls fast, test slow 9 200 false] asks 100 slow = some 6
      ∧ unnamed [pulls warmNozzle, test slow 9 200 false] asks 100 = some 6 := by decide +kernel

/-- A bar that broke in a test that was warmer than the part gets counts, as one that held there would -/
theorem broken_in_the_warmth :
    let warm (stress hours : Rat) (broke : Bool) : Record := .stayed ⟨{ somebody with warmth := .said 40 }, stress, hours, broke⟩
    unnamed [upright45, warm 9 200 false] asks 100 = some 6 ∧ unnamed [upright45, warm 9 200 false, warm 3 50 true] asks 100 = some 2 := by
  decide +kernel

/-- **What stays open**: a way that no source knows is a gap when it is named, and nothing shows it when it is not. So an answer without
a name has to say for which ways of printing it is -/
theorem unknown_way_has_to_be_named :
    let e := [upright45, test slow 9 200 false]
    unnamed e asks 100 = some 6 ∧ named e asks 100 fast = none := by decide +kernel

/-- **Any source of the product that names a clashing print way is a gap**: whether that source is unconfirmed,
treated, damp, dry, or only pulled, if its named way clashes with every way that held long enough, `unnamed` returns `none`.
Note: production `limit.rs::carried_by` checks every line measurement with `!settings.is_other_way(&service.way)` even when
`service.way` is partially specified or grade/revision differs, which is strictly more conservative for `Holds` than this model -/
theorem any_source_way_is_a_gap (e : List Record) (q : Question) (h : Rat) (r : Record) (hr : r ∈ e)
    (prod : r.bars.product.fits q.product = true) (said : r.bars.way ≠ .unsaid)
    (clashes : ∀ s ∈ e, s.held q h = true → r.bars.way.clashes s.bars.way = true) :
    unnamed e q h = none := by
  cases u : unnamed e q h with
  | none => rfl
  | some c =>
    exfalso
    have open_r : r.opens e q h = true := by
      cases r with
      | stayed _ => rfl
      | pulled m =>
        simp only [Record.opens, List.all_eq_true, Bool.or_eq_true, Bool.not_eq_true']
        intro s hs
        by_cases hh : s.held q h = true
        · exact .inr (clashes s hs hh)
        · exact .inl (by cases hs' : s.held q h <;> simp_all)
    have hw : r.bars.way ∈ ways e q h := by
      simp only [ways, List.mem_map, List.mem_filter]
      exact ⟨r, ⟨hr, by simp [prod, said, open_r]⟩, rfl⟩
    obtain ⟨s, hs, hh, same⟩ := unnamed_has_all e q h c u r.bars.way hw
    have cl := clashes s hs hh
    rw [same] at cl
    have no_self : ∀ w : Way, w.clashes w = false := by
      intro w
      cases w with
      | mk sp nz ht ln st =>
        unfold Way.clashes
        have ns : ∀ {α : Type} [DecidableEq α] (x : Said α), x.clashes x = false := by
          intro α _ x; cases x <;> simp [Said.clashes]
        simp [ns]
    rw [no_self] at cl
    cases cl

/-- Worked examples: unconfirmed, treated, or damp sources naming `fast` each block `unnamed`, while naming
`slow` still gives 6 and a silent setting causes no gap -/
theorem ways_of_weak_sources :
    let unconfirmed : Record := .pulled ⟨{ somebody with confirmed := false, way := fast }, .bars [45, 45, 45]⟩
    let treated : Record := .pulled ⟨{ somebody with treatment := .said "annealed", way := fast }, .bars [45, 45, 45]⟩
    let damp : Record := .pulled ⟨{ somebody with water := .said .damp, way := fast }, .bars [45, 45, 45]⟩
    let silentNozzle : Record := .pulled ⟨{ somebody with confirmed := false, way := { Way.unsaid with nozzle := .said 230 } }, .bars [45, 45, 45]⟩
    let base := [upright45, test slow 9 200 false]
    unnamed (unconfirmed :: base) asks 100 = none ∧ named (unconfirmed :: base) asks 100 slow = some 6
      ∧ unnamed (treated :: base) asks 100 = none ∧ named (treated :: base) asks 100 slow = some 6
      ∧ unnamed (damp :: base) asks 100 = none ∧ named (damp :: base) asks 100 slow = some 6
      ∧ unnamed (silentNozzle :: base) asks 100 = some 6 := by decide +kernel

end Strength
