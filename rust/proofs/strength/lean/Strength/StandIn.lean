import Strength.Ways

/-!
A value along the layers of which nobody says how the lines ran

Bars with all lines along the pull are the strongest, so such a value does not stand for crossed lines. The lower of it and the strength
across the layers does, as long as layers hold together no better than crossed lines do. That is a claim about plastic and stays a
condition here. Where a product breaks it, its own crossed bars are the lower ones, and they count as they are

This is also where everything about the careful end comes together: `limitEnd` knows the ways of printing, `standIn` the lines that nobody
names, and `finalEnd` is the one that an answer rests on
-/

namespace Strength

/-- The careful end for one direction. For a load of a moment the lowest pulled bars count, whatever way they were printed in -/
def limitEnd (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) : Option Rat :=
  match asked, way with
  | none, _ => lowestEnd e q none
  | some h, some w => named e q h w
  | some h, none => unnamed e q h

/-- Behind every one of them there is a list that was judged as a whole, with the same pulled bars, and only broken ones that a named way
rules out are not in it -/
theorem limitEnd_from (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) (a : Rat) (h : limitEnd e q asked way = some a) :
    ∃ l b, lowestEnd l q asked = some b ∧ a ≤ b ∧ (∀ r ∈ l, r ∈ e)
      ∧ ∀ r ∈ e, r.against q (asked.getD 0) = true → (∀ w, way = some w → r.ruledOut w = false) → r ∈ l := by
  cases asked with
  | none => exact ⟨e, a, h, by grind, fun _ hr => hr, fun _ hr _ _ => hr⟩
  | some t =>
    have sub : ∀ w, ∀ r ∈ e, r.against q t = true → r ∈ ofWay e q t w := by
      intro w r hr ag; simp [ofWay, hr, against_never_held r q t ag]
    cases way with
    | some w =>
      refine ⟨_, a, h, by grind, fun r hr => (List.mem_filter.mp (List.mem_filter.mp hr).1).1, fun r hr ag no => ?_⟩
      exact List.mem_filter.mpr ⟨sub w r hr ag, by simp [no w rfl]⟩
    | none =>
      have some_way : ways e q t ≠ [] := by intro n; simp [limitEnd, unnamed, n, lowestOf] at h
      obtain ⟨w, hw⟩ := List.exists_mem_of_ne_nil _ some_way
      obtain ⟨b, hb, le⟩ := unnamed_below e q t a h w hw
      exact ⟨_, b, hb, le, fun r hr => (List.mem_filter.mp hr).1, fun r hr ag _ => sub w r hr ag⟩

/-- **To name no way gives no more**, here too -/
theorem limitEnd_unnamed (e : List Record) (q : Question) (asked : Option Rat) (w : Way) (known : ∀ h, asked = some h → w ∈ ways e q h) (c : Rat)
    (u : limitEnd e q asked none = some c) : ∃ d, limitEnd e q asked (some w) = some d ∧ c ≤ d := by
  cases asked with
  | none => exact ⟨c, u, by grind⟩
  | some h => exact unnamed_is_no_better e q h c u w (known h rfl)

def Question.across (q : Question) : Question := { q with direction := .acrossLayers }

/-- Nothing is missing but the way of the lines, which is not said, or was the best one -/
def Record.nearly (q : Question) : Record → Bool
  | .pulled m => m.gaps q = [.direction] && (m.direction = .inLayers || m.direction = .said .alongLines)
  | .stayed _ => false

/-- The careful end for crossed lines, from such values and the strength across the layers. Both are needed -/
def standIn (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) : Option Rat :=
  let near := e.filter (·.nearly q)
  if q.direction = .crossedLines ∧ near ≠ [] ∧ ∀ r ∈ near, r.careful.isSome then
    (limitEnd e q.across asked way).map fun a => (near.filterMap (·.careful)).foldl min a
  else none

/-- **It is no higher than the strength across the layers, nor than any of the values that it stands in for** -/
theorem standIn_lowest (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) (c : Rat) (h : standIn e q asked way = some c) :
    (∃ a, limitEnd e q.across asked way = some a ∧ c ≤ a) ∧ ∀ r ∈ e, r.nearly q = true → ∃ d, r.careful = some d ∧ c ≤ d := by
  unfold standIn at h
  simp only at h
  split at h
  · next ok =>
    rw [Option.map_eq_some_iff] at h
    obtain ⟨a, ha, rfl⟩ := h
    refine ⟨⟨a, ha, (foldl_min_le _ a).1⟩, ?_⟩
    intro r hr n
    have hr' : r ∈ e.filter (·.nearly q) := by simp [hr, n]
    obtain ⟨d, hd⟩ := Option.isSome_iff_exists.mp (ok.2.2 r hr')
    exact ⟨d, hd, (foldl_min_le _ a).2 d (List.mem_filterMap.mpr ⟨r, hr', hd⟩)⟩
  · cases h

/-- **Without a printed value across the layers there is none**, however strong the bars along them were -/
theorem standIn_needs_across (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) (none_fits : ∀ r ∈ e, r.fits q.across = false) :
    standIn e q asked way = none := by
  cases h : standIn e q asked way with
  | none => rfl
  | some c =>
    obtain ⟨⟨a, ha, _⟩, _⟩ := standIn_lowest e q asked way c h
    obtain ⟨l, b, hb, _, sub, _⟩ := limitEnd_from e q.across asked way a ha
    obtain ⟨r, hr, f⟩ := ((below_lowestEnd l q.across asked (b - 1)).mp ⟨b, hb, by grind⟩).carried
    rw [none_fits r (sub r hr)] at f; cases f

/-- What speaks against crossed lines speaks against layers too, so it is a cap here as well -/
theorem standIn_capped (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) (c : Rat) (h : standIn e q asked way = some c)
    (r : Record) (hr : r ∈ e) (a : r.against q (asked.getD 0) = true)
    (counts : ∀ w, way = some w → r.ruledOut w = false) : c ≤ r.cap := by
  obtain ⟨⟨b, hb, le⟩, _⟩ := standIn_lowest e q asked way c h
  have weaker : ∀ m : Bars, m.against q = true → m.against q.across = true := by
    intro m hm
    simp only [Bars.against, Question.across, Bool.and_eq_true, Bool.or_eq_true] at hm ⊢
    refine ⟨hm.1, hm.2.imp id fun k => ⟨?_, k.2⟩⟩
    cases m.direction with
    | said d => cases d <;> simp [Direction.rank]
    | _ => rfl
  have weakerAny : ∀ m : Bars, m.againstAnyWarmth q = true → m.againstAnyWarmth q.across = true := by
    intro m hm
    simp only [Bars.againstAnyWarmth, Question.across, Bool.and_eq_true, Bool.or_eq_true] at hm ⊢
    refine ⟨hm.1, hm.2.imp id fun _ => ?_⟩
    cases m.direction with
    | said d => cases d <;> simp [Direction.rank]
    | _ => rfl
  have : r.against q.across (asked.getD 0) = true := by
    cases r with
    | pulled m => exact weaker _ a
    | stayed t =>
      simp only [Record.against, Test.brokeBy, Bool.and_eq_true] at a ⊢
      exact ⟨⟨a.1.1, weakerAny _ a.1.2⟩, a.2⟩
  obtain ⟨l, x, hx, le', _, all⟩ := limitEnd_from e q.across asked way b hb
  have := against_caps l r q.across asked x (all r hr this counts) this hx
  grind

/-- **It is right wherever crossed lines take at least what layers take**, which is the condition on the plastic -/
theorem standIn_right (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) (c crossed layers : Rat) (h : standIn e q asked way = some c)
    (plastic : layers ≤ crossed) (known : ∀ a, limitEnd e q.across asked way = some a → a ≤ layers) : c ≤ crossed := by
  obtain ⟨⟨a, ha, le⟩, _⟩ := standIn_lowest e q asked way c h
  have := known a ha; grind

/-- It has no upper end, so **nothing fails by it** -/
theorem standIn_never_fails (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) :
    decideEnds q.range ⟨standIn e q asked way, none⟩ q.safety ≠ .fails := (decideEnds_right _ _ _).2.2.2 rfl

/-- Bars with crossed lines count where there are any, as bars along them are caps then, and otherwise what stands in for them -/
def finalEnd (e : List Record) (q : Question) (asked : Option Rat) (way : Option Way) : Option Rat :=
  if e.any (·.fits q) then limitEnd e q asked way else standIn e q asked way

/-- **Both rules together: to name no way never gives more than to name any that is known**, for the direction asked about and across the
layers. A value with lines that nobody names cannot be used to get around the ways, nor the other way round -/
theorem finalEnd_unnamed (e : List Record) (q : Question) (asked : Option Rat) (w : Way)
    (known : ∀ h, asked = some h → w ∈ ways e q h ∧ w ∈ ways e q.across h) (c : Rat) (u : finalEnd e q asked none = some c) :
    ∃ d, finalEnd e q asked (some w) = some d ∧ c ≤ d := by
  unfold finalEnd at u ⊢
  split at u
  · next f => simp only [f, ite_true]; exact limitEnd_unnamed e q asked w (fun h ha => (known h ha).1) c u
  · next f =>
    simp only [f]
    unfold standIn at u ⊢
    simp only at u ⊢
    split at u
    · next ok =>
      rw [Option.map_eq_some_iff] at u
      obtain ⟨a, ha, rfl⟩ := u
      obtain ⟨d, hd, le⟩ := limitEnd_unnamed e q.across asked w (fun h ha => (known h ha).2) a ha
      refine ⟨(((e.filter (·.nearly q)).filterMap (·.careful)).foldl min d), by rw [ite_eq_left_of_eq_true _ _ (eq_true ok), hd]; rfl, ?_⟩
      have mono : ∀ (l : List Rat) (x y : Rat), x ≤ y → l.foldl min x ≤ l.foldl min y := by
        intro l; induction l with
        | nil => intro x y h; exact h
        | cons b l ih => intro x y h; exact ih _ _ (by grind)
      exact mono _ a d le
    · cases u

/-- **Every load that stays rests on a test that held**, in the direction asked about or across the layers -/
theorem finalEnd_has_a_test (e : List Record) (q : Question) (h : Rat) (way : Option Way) (c : Rat) (f : finalEnd e q (some h) way = some c) :
    ∃ r ∈ e, (r.held q h = true ∨ r.held q.across h = true) ∧ ∀ w, way = some w → r.bars.way = w := by
  have one : ∀ (q : Question) (a : Rat), limitEnd e q (some h) way = some a → ∃ r ∈ e, r.held q h = true ∧ ∀ w, way = some w → r.bars.way = w := by
    intro q a l
    cases way with
    | some w =>
      obtain ⟨r, hr, hh, hw⟩ := named_has_its_own e q h a w l
      exact ⟨r, hr, hh, by rintro _ ⟨⟩; exact hw⟩
    | none =>
      obtain ⟨l, b, hb, _, sub, _⟩ := limitEnd_from e q (some h) none a l
      obtain ⟨r, hr, hh⟩ := staying_needs_a_test l q h b hb
      exact ⟨r, sub r hr, hh, by intro w n; cases n⟩
  unfold finalEnd at f
  split at f
  · obtain ⟨r, hr, hh, hw⟩ := one q c f; exact ⟨r, hr, .inl hh, hw⟩
  · obtain ⟨⟨a, ha, _⟩, _⟩ := standIn_lowest e q (some h) way c f
    obtain ⟨r, hr, hh, hw⟩ := one q.across a ha; exact ⟨r, hr, .inr hh, hw⟩

/-- What an answer has to say where nobody named the way: the ways that its number was judged for. For a load of a moment those are the
ways of the pulled bars. One that no source describes is in the list as such -/
def covered (e : List Record) (q : Question) (asked : Option Rat) : List Way :=
  let of := if e.any (·.fits q) then q else q.across
  match asked with
  | none => (e.filter (·.fits of)).map (·.bars.way)
  | some h => ways e of h

/-- **An answer without a named way always has ways to say** -/
theorem covered_never_empty (e : List Record) (q : Question) (asked : Option Rat) (c : Rat) (f : finalEnd e q asked none = some c) :
    covered e q asked ≠ [] := by
  have one : ∀ (q : Question) (a : Rat), limitEnd e q asked none = some a →
      (match asked with | none => (e.filter (·.fits q)).map (·.bars.way) | some h => ways e q h) ≠ [] := by
    intro q a l
    cases asked with
    | none =>
      obtain ⟨r, hr, f⟩ := ((below_lowestEnd e q none (a - 1)).mp ⟨a, l, by grind⟩).carried
      intro n
      have : r ∈ e.filter (·.fits q) := by simp [hr, f]
      simp only [List.map_eq_nil_iff] at n; rw [n] at this; cases this
    | some h => intro n; simp only at n; simp [limitEnd, unnamed, n, lowestOf] at l
  unfold finalEnd at f
  unfold covered
  split at f
  · next y => simp only [y, ite_true]; exact one q c f
  · next y =>
    obtain ⟨⟨a, ha, _⟩, _⟩ := standIn_lowest e q asked none c f
    simp only [y]; exact one q.across a ha

/-! ### Examples: 110 MPa along the layers with lines that nobody describes, and 45 across them -/

def crossed : Question := { asks with direction := .crossedLines }
def flat : Record := .pulled ⟨{ somebody with direction := .inLayers }, .bars [110, 110, 110]⟩

/-- Alone it carries nothing, and with the bars across the layers their 30 MPa count and not its own 73 -/
theorem lines_not_said : lowestEnd [flat] crossed none = none ∧ standIn [flat] crossed none none = none
    ∧ standIn [upright45] crossed none none = none ∧ standIn [flat, upright45] crossed none none = some 30 := by decide +kernel

/-- Both rules at once, for a load that stays 100 h: slow bars across the layers held 9 MPa and fast ones 3. The flat bars say neither their
speed nor their lines -/
theorem both_rules :
    let e := [flat, upright45, test slow 9 200 false, test fast 3 200 false]
    finalEnd e crossed (some 100) none = some 2 ∧ finalEnd e crossed (some 100) (some slow) = some 6
      ∧ covered e crossed (some 100) = [slow, fast] ∧ finalEnd [flat, test slow 9 200 false] crossed (some 100) (some slow) = none := by decide +kernel

/-- Crossed bars that are weaker than the layers, against the claim: they count against a pull across the layers too, so the lowest value
of the product is the one that counts -/
theorem crossed_weaker_than_layers :
    let weak : Record := .pulled ⟨{ somebody with direction := .said .crossedLines }, .bars [15, 15, 15]⟩
    lowestEnd [weak, upright45] crossed none = some 10 ∧ lowestEnd [weak, upright45] asks none = some 10 := by decide +kernel

/-- **Two values for conditions that nobody names**, such as a fast and a slow print: the lowest counts, not the mean and not the best -/
theorem lowest_condition_counts :
    lowestEnd [upright45, .pulled ⟨somebody, .bars [27, 27, 27]⟩] asks none = some 18 := by decide +kernel

/-- **Dry bars carry nothing for a damp part, and still count against it**. So do those of which nobody says how damp they were -/
theorem dry_bars_for_a_damp_part :
    let nylon : Question := { asks with damp := countsAsDamp true false }
    let damp : Record := .pulled ⟨{ somebody with water := .said .damp }, .bars [45, 45, 45]⟩
    let dry : Record := .pulled ⟨{ somebody with water := .said .dry }, .bars [30, 30, 30]⟩
    lowestEnd [dry] nylon none = none ∧ lowestEnd [upright45] nylon none = none ∧ lowestEnd [damp] nylon none = some 30
      ∧ lowestEnd [damp, dry] nylon none = some 20 := by decide +kernel

/-- **Bars of which nobody says whether they were annealed carry nothing**, neither for a part that is not treated nor for one that is, and
still count against both -/
theorem treatment_not_said :
    let silent : Record := .pulled ⟨{ somebody with treatment := .unsaid }, .bars [30, 30, 30]⟩
    let annealed : Question := { asks with treatment := some "annealed" }
    lowestEnd [silent] asks none = none ∧ lowestEnd [silent] annealed none = none ∧ lowestEnd [upright45, silent] asks none = some 20
      ∧ silent.against annealed 0 = true := by decide +kernel

/-- **Molded bars carry nothing, and count against a part**: a print takes no more than they do -/
theorem molded_counts :
    let molded : Record := .pulled ⟨{ somebody with specimen := .bulk }, .bars [30, 30, 30]⟩
    lowestEnd [molded] asks none = none ∧ lowestEnd [upright45, molded] asks none = some 20 := by decide +kernel

/-- **A value that nobody could confirm carries nothing, and still counts against a part** -/
theorem unconfirmed_value :
    let doubtful : Record := .pulled ⟨{ somebody with confirmed := false }, .bars [30, 30, 30]⟩
    lowestEnd [doubtful] asks none = none ∧ lowestEnd [upright45, doubtful] asks none = some 20 := by decide +kernel

end Strength
