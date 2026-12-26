import Strength.StandIn

/-!
Values of which nobody says how the bars were pulled, and values that nobody could confirm

Neither ever carries an answer. Each caps the careful end, in the layers and across them, and nothing fails by it. All that such a value
can do is to turn a `Holds` into `NotClear`
-/

namespace Strength

def Bars.doubtful (m : Bars) : Prop := m.direction = .unsaid ∨ m.confirmed = false

theorem doubtful_never_carries (m : Bars) (q : Question) (d : m.doubtful) : m.gaps q ≠ [] := by
  intro n
  have c := m.carries_of_no_gap q n
  rcases d with d | d
  · rw [c.direction] at d; cases d
  · rw [c.confirmed] at d; cases d

/-- **A pull that nobody describes counts whatever direction is asked about**, unless its bars are known to be warmer -/
theorem unsaid_counts_everywhere (m : Bars) (q : Question) (maker : m.product.maker = q.product.maker) (line : m.product.line = q.product.line)
    (d : m.direction = .unsaid) (warm : ∀ t, m.warmth.celsius = some t → t ≤ q.warmest) : m.against q = true := by
  apply Classical.byContradiction
  intro n
  rcases (m.set_aside q maker line (by simpa using n)).2 with ⟨_, h, _⟩ | ⟨t, h, lt⟩
  · rw [d] at h; cases h
  · have := warm t h; grind

/-- **A value that nobody could confirm always counts**, whatever it says about itself -/
theorem unconfirmed_counts_everywhere (m : Bars) (q : Question) (maker : m.product.maker = q.product.maker) (line : m.product.line = q.product.line)
    (c : m.confirmed = false) : m.against q = true := by
  apply Classical.byContradiction
  intro n
  have := (m.set_aside q maker line (by simpa using n)).1
  rw [c] at this; cases this

/-- What does not carry the answer leaves it as it is, or turns `Holds` into `NotClear` -/
theorem answer_with_gap (e : List Measurement) (m : Measurement) (q : Question) (g : m.gaps q ≠ []) :
    answer (m :: e) q = answer e q ∨ (answer e q = .holds ∧ answer (m :: e) q = .notClear) := by
  have same : (m :: e).filter (·.gaps q = []) = e.filter (·.gaps q = []) := by simp [g]
  simp only [answer, same, List.all_cons]
  generalize verdictOf _ = own
  cases (!m.against q || Decidable.decide (q.range.high * q.safety.times < m.values.cap)) <;>
    cases (e.all fun m => !m.against q || Decidable.decide (q.range.high * q.safety.times < m.values.cap)) <;> cases own <;> simp

/-- **Nothing fails by a doubtful value, and nothing holds by it** -/
theorem doubtful_never_decides (e : List Measurement) (m : Measurement) (q : Question) (d : m.doubtful) :
    (answer (m :: e) q = .fails ↔ answer e q = .fails) ∧ (answer (m :: e) q = .holds → answer e q = .holds) := by
  rcases answer_with_gap e m q (doubtful_never_carries _ q d) with h | ⟨h, k⟩
  · rw [h]; exact ⟨Iff.rfl, id⟩
  · rw [h, k]; simp

/-- A pulled bar that does not fit only ever lowers the careful end, whatever else is there -/
theorem gap_only_lowers (e : List Record) (m : Measurement) (q : Question) (asked : Option Rat) (g : m.gaps q ≠ []) (d : Rat)
    (h : lowestEnd (.pulled m :: e) q asked = some d) : ∃ c, lowestEnd e q asked = some c ∧ d ≤ c := by
  refine lowestEnd_mono e _ q asked (fun s a => ?_) d h
  refine ⟨?_, fun r hr => a.careful r (List.mem_cons_of_mem _ hr), fun t ht => ?_, fun r hr => a.capped r (List.mem_cons_of_mem _ hr)⟩
  · obtain ⟨r, hr, f⟩ := a.carried
    rcases List.mem_cons.mp hr with rfl | old
    · simp [Record.fits, g] at f
    · exact ⟨r, old, f⟩
  · obtain ⟨r, hr, hh, lt⟩ := a.lasted t ht
    rcases List.mem_cons.mp hr with rfl | old
    · cases hh
    · exact ⟨r, old, hh, lt⟩

theorem limitEnd_gap_only_lowers (e : List Record) (m : Measurement) (q : Question) (asked : Option Rat) (way : Option Way) (g : m.gaps q ≠ [])
    (d : Rat) (h : limitEnd (.pulled m :: e) q asked way = some d) : ∃ c, limitEnd e q asked way = some c ∧ d ≤ c := by
  have kept : ∀ t w, ofWay (.pulled m :: e) q t w = .pulled m :: ofWay e q t w := by intro t w; simp [ofWay, Record.held]
  cases asked with
  | none => exact gap_only_lowers e m q none g d h
  | some t => cases way with
    | some w =>
      simp only [limitEnd, named, kept] at h ⊢
      rw [List.filter_cons_of_pos (by simp [Record.ruledOut])] at h
      exact gap_only_lowers _ m q _ g d h
    | none =>
      simp only [limitEnd, unnamed] at h ⊢
      -- every way of the shorter list is one of the longer, and gives at least as much there
      have more : ∀ w ∈ ways e q t, w ∈ ways (.pulled m :: e) q t := by
        intro w hw
        simp only [ways, List.mem_map, List.mem_filter, List.mem_cons] at hw ⊢
        obtain ⟨r, ⟨hr, k⟩, rfl⟩ := hw
        refine ⟨r, ⟨.inr hr, ?_⟩, rfl⟩
        cases r with
        | stayed s => exact k
        | pulled p => simpa [Record.opens, Record.held] using k
      have each := ((lowestOf_some _ d).mp h).2
      have own : ∀ w ∈ ways e q t, ∃ c, lowestEnd (ofWay e q t w) q (some t) = some c ∧ d ≤ c := by
        intro w hw
        obtain ⟨x, hx, le⟩ := each _ (List.mem_map.mpr ⟨w, more w hw, rfl⟩)
        rw [kept] at hx
        obtain ⟨c, hc, le'⟩ := gap_only_lowers _ m q _ g x hx
        exact ⟨c, hc, by grind⟩
      -- and there is one, as a test that held is behind the longer list
      obtain ⟨w, _, hw⟩ := List.mem_map.mp ((lowestOf_some _ d).mp h).1
      obtain ⟨r, hr, held⟩ := staying_needs_a_test _ q t d hw
      have old : r ∈ e := by
        rcases List.mem_cons.mp (List.mem_filter.mp hr).1 with rfl | old
        · cases held
        · exact old
      have some_way : r.bars.way ∈ ways e q t := List.mem_map.mpr ⟨r, List.mem_filter.mpr ⟨old, by simp [held]⟩, rfl⟩
      have lowest : ∀ l : List Way, l ≠ [] → (∀ w ∈ l, w ∈ ways e q t) →
          ∃ c, lowestOf (l.map fun w => lowestEnd (ofWay e q t w) q (some t)) = some c ∧ d ≤ c := by
        intro l
        induction l with
        | nil => intro n; exact absurd rfl n
        | cons a rest ih =>
          intro _ sub
          obtain ⟨x, hx, lx⟩ := own a (sub a (by simp))
          cases rest with
          | nil => exact ⟨x, by simp [lowestOf, hx], lx⟩
          | cons b more =>
            obtain ⟨y, hy, ly⟩ := ih (by simp) (fun w hw => sub w (List.mem_cons_of_mem _ hw))
            simp only [List.map_cons] at hy ⊢
            exact ⟨min x y, by simp only [lowestOf, hx, hy], by grind⟩
      exact lowest _ (List.ne_nil_of_mem some_way) (fun _ => id)

/-- **A doubtful value never raises the end that an answer rests on**, with any ways of printing and with lines that nobody names -/
theorem doubtful_only_lowers (e : List Record) (m : Measurement) (q : Question) (asked : Option Rat) (way : Option Way) (d : m.doubtful) (x : Rat)
    (h : finalEnd (.pulled m :: e) q asked way = some x) : ∃ c, finalEnd e q asked way = some c ∧ x ≤ c := by
  have g := doubtful_never_carries _ q d
  have ga := doubtful_never_carries _ q.across d
  have far : (Record.pulled m).nearly q = false := by
    rcases d with d | d
    · simp [Record.nearly, d]
    · have : Gap.unconfirmed ∈ m.gaps q := by simp [Bars.gaps, d]
      simp only [Record.nearly, Bool.and_eq_false_iff, decide_eq_false_iff_not]
      left; intro n; rw [n] at this; simp at this
  have none_fits : (Record.pulled m).fits q = false := by simp [Record.fits, g]
  unfold finalEnd at h ⊢
  simp only [List.any_cons, none_fits, Bool.false_or] at h
  split at h
  · next y => simp only [y, ite_true]; exact limitEnd_gap_only_lowers e m q asked way g x h
  · next y =>
    simp only [y]
    unfold standIn at h ⊢
    rw [List.filter_cons_of_neg (by simp [far])] at h
    simp only at h ⊢
    split at h
    · next ok =>
      rw [Option.map_eq_some_iff] at h
      obtain ⟨a, ha, rfl⟩ := h
      obtain ⟨c, hc, le⟩ := limitEnd_gap_only_lowers e m q.across asked way ga a ha
      refine ⟨(((e.filter (·.nearly q)).filterMap (·.careful)).foldl min c), by rw [ite_eq_left_of_eq_true _ _ (eq_true ok), hc]; rfl, ?_⟩
      have mono : ∀ (l : List Rat) (x y : Rat), x ≤ y → l.foldl min x ≤ l.foldl min y := by
        intro l; induction l with
        | nil => intro x y h; exact h
        | cons b l ih => intro x y h; exact ih _ _ (by grind)
      exact mono _ a c le
    · cases h

/-- **Every pulled bar that counts against the part is a cap on that end**, so also every doubtful one -/
theorem finalEnd_capped (e : List Record) (m : Measurement) (q : Question) (asked : Option Rat) (way : Option Way) (hm : .pulled m ∈ e)
    (a : m.against q = true) (c : Rat) (h : finalEnd e q asked way = some c) : c ≤ m.values.cap := by
  unfold finalEnd at h
  split at h
  · obtain ⟨l, b, hb, le, _, all⟩ := limitEnd_from e q asked way c h
    have : b ≤ m.values.cap := against_caps l (.pulled m) q asked b (all _ hm a fun _ _ => rfl) a hb
    grind
  · exact standIn_capped e q asked way c h (.pulled m) hm a fun _ _ => rfl

/-! ### What the reason of such an answer may say -/

/-- What the bar would be if its source named the direction -/
def Measurement.pulledIn (m : Measurement) (d : Direction) : Measurement := { m with direction := .said d }

/-- In the layers, to learn that the bars were pulled across them settles it: the value is then set aside -/
theorem naming_settles_in_layers (e : List Measurement) (m : Measurement) (q : Question) (inLayers : q.direction ≠ .acrossLayers)
    (confirmed : m.confirmed = true) : answer (m.pulledIn .acrossLayers :: e) q = answer e q := by
  have g : (m.pulledIn .acrossLayers).gaps q ≠ [] := by
    intro n
    have := (Bars.carries_of_no_gap _ q n).direction
    simp only [Measurement.pulledIn, Pulled.said.injEq] at this
    exact inLayers this.symm
  have aside : (m.pulledIn .acrossLayers).against q = false := by
    simp only [Bars.against, Measurement.pulledIn, confirmed]
    cases h : q.direction <;> simp_all [Direction.rank]
  simp [answer, g, aside]

/-- **Across the layers no direction does.** That is the weakest one, so whatever the source would name, the value counts against the part.
A reason that promises more is wrong there -/
theorem naming_never_settles_across (e : List Measurement) (m : Measurement) (q : Question) (across : q.direction = .acrossLayers)
    (a : m.against q = true) (low : m.values.cap ≤ q.range.high * q.safety.times) (d : Direction) : answer (m.pulledIn d :: e) q ≠ .holds := by
  intro h
  have still : (m.pulledIn d).against q = true := by
    simp only [Bars.against, Measurement.pulledIn, across, Bool.and_eq_true, Bool.or_eq_true] at a ⊢
    refine ⟨a.1, a.2.imp id fun k => ⟨?_, k.2⟩⟩
    cases d <;> simp [Direction.rank]
  have := (answer_holds _ q h).2.2 _ (by simp) still
  simp only [Measurement.pulledIn] at this
  grind

/-! ### Examples: bars across the layers with 45 MPa, and 30 of which nobody says how they were pulled -/

/-- 30 MPa across the layers become 20, and what nobody confirmed counts although it says to be from a warm test -/
theorem doubtful_caps :
    let unsaid : Record := .pulled ⟨{ somebody with direction := .unsaid }, .average 30⟩
    let unread : Record := .pulled ⟨{ somebody with confirmed := false, warmth := .said 80 }, .average 30⟩
    finalEnd [upright45] asks none none = some 30 ∧ finalEnd [unsaid, upright45] asks none none = some 20
      ∧ finalEnd [unread, upright45] asks none none = some 20 ∧ finalEnd [unsaid] asks none none = none
      ∧ finalEnd [unsaid, flat, upright45] crossed none none = some 20 := by decide +kernel

/-- The same part that holds without such a value, is not clear with it, and does not fail -/
theorem doubtful_is_not_clear :
    let good : Measurement := ⟨somebody, .bars [45, 45, 45]⟩
    let unsaid : Measurement := ⟨{ somebody with direction := .unsaid }, .average 1⟩
    answer [good] asks = .holds ∧ answer [unsaid, good] asks = .notClear ∧ answer [unsaid] asks = .notSupported := by decide +kernel

end Strength
