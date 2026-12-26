import Strength.Together

/-!
Which evidence may carry an answer, and which speaks against it

A measurement carries an answer only when it is known to be about the product, the direction, a printed bar, the same treatment, a
temperature at least as high and a time at least as long. For evidence against a part it is the other way round: it counts unless
it is known to come from harsher conditions than the part will see
-/

namespace Strength

/-- What a source says about something, or that it does not say it -/
inductive Said (α : Type) where
  | said (a : α)
  | unsaid
deriving DecidableEq, Repr

/-! ### Products -/

/-- Grade and revision belong to the match wherever one side names them. So one that only one side names does not fit -/
def Said.agrees [DecidableEq α] : Said α → Said α → Bool
  | .said a, .said b => a = b
  | .unsaid, .unsaid => true
  | _, _ => false

theorem Said.agrees_iff [DecidableEq α] (a b : Said α) : a.agrees b = true ↔ a = b := by
  cases a <;> cases b <;> simp [Said.agrees]

structure Product where
  maker : String
  line : String
  grade : Said String
  revision : Said String
deriving DecidableEq, Repr

def Product.fits (p q : Product) : Bool :=
  p.maker = q.maker && p.line = q.line && p.grade.agrees q.grade && p.revision.agrees q.revision

/-- **One product is never taken for another**: what fits is the same in every name, also in those that are not given -/
theorem Product.fits_iff (p q : Product) : p.fits q = true ↔ p = q := by
  cases p; cases q; simp [Product.fits, Said.agrees_iff, and_assoc]

/-- What prints. A variant is changed when something else is in it, such as glow, fibers or metal, and also when nobody says
whether a name such as copper is a color or a filling -/
inductive Variant where
  | color (name : String)
  | changed (name : String)
  | unsaid
deriving DecidableEq, Repr

/-- What was tested: the line as its maker publishes it, one variant, or something that the source does not name -/
inductive Tested where
  | line
  | variant (name : String)
  | unsaid
deriving DecidableEq, Repr

/-- Values of the line stand for its plain colors, and those of one variant only for that one -/
def Tested.carries : Tested → Variant → Bool
  | .line, .color _ => true
  | .variant a, .color b | .variant a, .changed b => a = b
  | _, _ => false

/-- Whether the answer has to say `measured on the line, not on this color` -/
def Tested.isOfLine : Tested → Bool
  | .line => true
  | _ => false

theorem Tested.carries_cases (t : Tested) (v : Variant) (h : t.carries v = true) :
    (t = .line ∧ ∃ c, v = .color c) ∨ ∃ n, t = .variant n ∧ (v = .color n ∨ v = .changed n) := by
  cases t <;> cases v <;> simp_all [Tested.carries]

/-- **Values of a line never carry a variant with something else in it**, nor one that nobody names -/
theorem line_never_carries_changed (n : String) : Tested.line.carries (.changed n) = false ∧ Tested.line.carries .unsaid = false := ⟨rfl, rfl⟩
/-- **One color never stands for another** -/
theorem color_is_no_other (a b : String) (h : a ≠ b) : (Tested.variant a).carries (.color b) = false := by simp [Tested.carries, h]

/-! ### What the numbers of a source give -/

inductive Values where
  /-- Every bar -/
  | bars (all : List Rat)
  /-- An average with what stands behind `±` -/
  | spread (average deviation : Rat)
  /-- An average alone -/
  | average (average : Rat)
deriving DecidableEq, Repr

/-- The two ends of a limit, each as far as it is known. Without a careful end nothing holds, and without the upper one nothing fails -/
structure Ends where
  careful : Option Rat
  upper : Option Rat
deriving DecidableEq, Repr

/-- An end that is zero or below is none -/
def positive (q : Rat) : Option Rat := if 0 < q then some q else none

def mean (l : List Rat) : Rat := l.sum / l.length

/-- What every value gives as a cap, whether or not it is good enough to carry an answer -/
def Values.cap : Values → Rat
  | .bars all => all.foldl min (mean all / (3 / 2))
  | .spread a d => min (a / (3 / 2)) (a - 3 * d)
  | .average a => a / (3 / 2)

def Values.ends : Values → Ends
  | .bars all => ⟨if 3 ≤ all.length then positive (Values.bars all).cap else none, some (mean all)⟩
  | .spread a d => ⟨if 0 ≤ d then positive (Values.spread a d).cap else none, some a⟩
  | .average a => ⟨none, some a⟩

/-- **An average alone, or fewer than three bars, never carry a `Holds`** -/
theorem average_alone_is_no_careful_end (a : Rat) : (Values.average a).ends.careful = none := rfl
theorem two_bars_are_no_careful_end (all : List Rat) (h : all.length < 3) : (Values.bars all).ends.careful = none := by
  have : ¬ 3 ≤ all.length := by omega
  simp [Values.ends, this]

theorem positive_some (q c : Rat) (h : positive q = some c) : c = q ∧ 0 < c := by unfold positive at h; grind

theorem foldl_min_le (l : List Rat) (s : Rat) : l.foldl min s ≤ s ∧ ∀ x ∈ l, l.foldl min s ≤ x := by
  induction l generalizing s with
  | nil => simp
  | cons a l ih =>
    have := ih (min s a)
    simp only [List.foldl_cons, List.mem_cons]
    refine ⟨by grind, ?_⟩
    rintro x (rfl | hx)
    · grind
    · exact this.2 x hx

/-- The careful end of single bars is not above any of them, nor above two thirds of their mean -/
theorem bars_careful (all : List Rat) (c : Rat) (h : (Values.bars all).ends.careful = some c) :
    3 ≤ all.length ∧ 0 < c ∧ c ≤ mean all / (3 / 2) ∧ ∀ b ∈ all, c ≤ b := by
  by_cases n : 3 ≤ all.length
  · simp only [Values.ends, n, ite_true] at h
    obtain ⟨rfl, p⟩ := positive_some _ _ h
    exact ⟨n, p, (foldl_min_le all _).1, (foldl_min_le all _).2⟩
  · simp [Values.ends, n] at h

/-- That of an average with a spread is not above two thirds of it, and at least three times the spread below it -/
theorem spread_careful (a d c : Rat) (h : (Values.spread a d).ends.careful = some c) : 0 ≤ d ∧ 0 < c ∧ c ≤ a / (3 / 2) ∧ c ≤ a - 3 * d := by
  by_cases n : 0 ≤ d
  · simp only [Values.ends, n, ite_true] at h
    obtain ⟨rfl, p⟩ := positive_some _ _ h
    simp only [Values.cap] at p ⊢
    exact ⟨n, p, by grind, by grind⟩
  · simp [Values.ends, n] at h

/-! ### Measurements -/

/-- How the lines lie to the pull, the strongest first -/
inductive Direction where
  | alongLines | crossedLines | acrossLayers
deriving DecidableEq, Repr

/-- A larger one is weaker -/
def Direction.rank : Direction → Nat
  | .alongLines => 0 | .crossedLines => 1 | .acrossLayers => 2

/-- How the bars of a source were pulled, as far as it says that -/
inductive Pulled where
  | said (d : Direction)
  /-- Along the layers, and nobody says how the lines ran -/
  | inLayers
  | unsaid
deriving DecidableEq, Repr

inductive Water where
  | dry | damp
deriving DecidableEq, Repr

/-- Whether a part counts as damp: when its plastic gets weaker with water, as nylon does, unless the user says that it stays dry -/
def countsAsDamp (weakerWhenDamp staysDry : Bool) : Bool := weakerWhenDamp && !staysDry

inductive Specimen where
  /-- With the share of plastic inside, in percent -/
  | printed (filled : Said Nat)
  | bulk
  | unsaid
deriving DecidableEq, Repr

/-- How warm a test was, as the source says it, or as the standard that it names for this row fixes it -/
inductive Warmth where
  | said (celsius : Rat)
  | byStandard
  | unsaid
deriving DecidableEq, Repr

def Warmth.celsius : Warmth → Option Rat
  | .said t => some t
  | .byStandard => some 23
  | .unsaid => none

/-- A way of printing: the settings that a source gives for its bars. Two are the same only if they agree in all of them, also in those
that are not said -/
structure Way where
  speed : Said Rat
  nozzle : Said Rat
  height : Said Rat
  lines : Said String
  state : Said String
deriving DecidableEq, Repr

/-- For bars of which nobody says anything -/
def Way.unsaid : Way := ⟨.unsaid, .unsaid, .unsaid, .unsaid, .unsaid⟩

/-- Both say something and it differs. A setting that one of them does not name rules nothing out -/
def Said.clashes [DecidableEq α] : Said α → Said α → Bool
  | .said a, .said b => a ≠ b
  | _, _ => false

def Way.clashes (a b : Way) : Bool :=
  a.speed.clashes b.speed || a.nozzle.clashes b.nozzle || a.height.clashes b.height || a.lines.clashes b.lines || a.state.clashes b.state

/-- What is known about the bars of a test, whatever was done with them -/
structure Bars where
  product : Product
  tested : Tested
  direction : Pulled
  specimen : Specimen
  warmth : Warmth
  /-- Annealed, for example. Drying and resting in the air of the laboratory are none -/
  treatment : Said (Option String)
  water : Said Water
  /-- Whether somebody read the value in the document that it is said to be from -/
  confirmed : Bool
  way : Way

/-- Bars that were pulled until they broke -/
structure Measurement extends Bars where
  values : Values

structure Question where
  product : Product
  variant : Variant
  direction : Direction
  warmest : Rat
  treatment : Option String
  damp : Bool
  range : Range
  safety : Safety

/-- What keeps a measurement from carrying an answer -/
inductive Gap where
  | product | variant | direction | specimen | warmth | treatment | water | unconfirmed
deriving DecidableEq, Repr

def Bars.gaps (m : Bars) (q : Question) : List Gap :=
  (if m.product.fits q.product then [] else [.product])
  ++ (if m.tested.carries q.variant then [] else [.variant])
  ++ (if m.direction = .said q.direction then [] else [.direction])
  ++ (match m.specimen with | .printed _ => [] | _ => [.specimen])
  ++ (match m.warmth.celsius with | some t => if q.warmest ≤ t then [] else [.warmth] | none => [.warmth])
  ++ (if m.treatment = .said q.treatment then [] else [.treatment])
  ++ (if q.damp = true ∧ m.water ≠ .said .damp then [.water] else [])
  ++ (if m.confirmed then [] else [.unconfirmed])

/-- Everything that has to be known of a measurement before it carries an answer -/
structure Bars.Carries (m : Bars) (q : Question) : Prop where
  product : m.product = q.product
  variant : m.tested.carries q.variant = true
  direction : m.direction = .said q.direction
  printed : ∃ f, m.specimen = .printed f
  warmth : ∃ t, m.warmth.celsius = some t ∧ q.warmest ≤ t
  treatment : m.treatment = .said q.treatment
  water : q.damp = true → m.water = .said .damp
  confirmed : m.confirmed = true

theorem Bars.carries_of_no_gap (m : Bars) (q : Question) (h : m.gaps q = []) : m.Carries q := by
  simp only [Bars.gaps, List.append_eq_nil_iff] at h
  obtain ⟨⟨⟨⟨⟨⟨⟨a, b⟩, c⟩, d⟩, e⟩, f⟩, g⟩, k⟩ := h
  refine ⟨(m.product.fits_iff q.product).mp (by grind), by grind, by grind, ?_, ?_, by grind, by grind, by grind⟩
  · revert d; cases m.specimen <;> simp
  · revert e; cases m.warmth.celsius <;> grind

/-- The ends that it gives. A bar with hollows, or of which nobody says that it had none, took less than solid plastic would: its
careful end counts, and its average is no upper end -/
def Measurement.ends (m : Measurement) : Ends :=
  match m.specimen with
  | .printed (.said 100) => m.values.ends
  | _ => { m.values.ends with upper := none }

/-- **Evidence against a part is only set aside when it is known to come from harsher conditions**: warmer, or pulled in a weaker
direction. It has to be of the line. Another variant, molded bars, bars that nobody describes, dry ones and a temperature that nobody names
all count. A value that nobody could confirm always does, as its harsher conditions are not confirmed either.
Model-vs-production note (`limit.rs::compare_heat`):
- On `upper` (`Fails` / stiffness ceiling): `Measurement.ends` in this model ignores temperature (keeping `upper` for any carrying warmth),
  whereas production `compare_heat` keeps `is_ceiling = true` only within `asked ≤ heat ≤ asked + HEAT_OFF` (`HEAT_OFF = 2.0` °C) and drops
  the upper end (`Worth::WORSE`, `is_ceiling = false`) when `heat > asked + HEAT_OFF`.
- On `against`: this model sets aside any confirmed test warmer than `q.warmest` (`q.warmest < t`), whereas production keeps `is_against = true`
  through `asked + HEAT_OFF` and also retains warmer tests up to the warmest carrying test via `admit_heat`. -/
def Bars.against (m : Bars) (q : Question) : Bool :=
  m.product.maker = q.product.maker && m.product.line = q.product.line
  && (!m.confirmed || ((match m.direction with | .said d => d.rank ≤ q.direction.rank | _ => true)
    && (match m.warmth.celsius with | some t => t ≤ q.warmest | none => true)))

/-- The same without a word on warmth, for a bar that broke under a load that stayed. Such a bar counts also when its test was warmer than
the part gets, as one that held there would carry the answer. Nobody may take the bars that held and set aside those that broke beside them -/
def Bars.againstAnyWarmth (m : Bars) (q : Question) : Bool :=
  m.product.maker = q.product.maker && m.product.line = q.product.line
  && (!m.confirmed || (match m.direction with | .said d => d.rank ≤ q.direction.rank | _ => true))

theorem Bars.against_anyWarmth (m : Bars) (q : Question) (a : m.against q = true) : m.againstAnyWarmth q = true := by
  simp only [Bars.against, Bars.againstAnyWarmth, Bool.and_eq_true, Bool.or_eq_true] at a ⊢
  exact ⟨a.1, a.2.imp id fun k => k.1⟩

/-- **What is good enough to carry an answer is good enough to count against it** -/
theorem Bars.fits_against (m : Bars) (q : Question) (g : m.gaps q = []) : m.againstAnyWarmth q = true := by
  have c := m.carries_of_no_gap q g
  simp [Bars.againstAnyWarmth, c.product, c.direction]

/-- What is set aside of a product is known to come from harsher conditions. What nobody says never helps the part -/
theorem Bars.set_aside (m : Bars) (q : Question) (maker : m.product.maker = q.product.maker) (line : m.product.line = q.product.line)
    (n : m.against q = false) : m.confirmed = true ∧ ((∃ d, m.direction = .said d ∧ q.direction.rank < d.rank)
      ∨ ∃ t, m.warmth.celsius = some t ∧ q.warmest < t) := by
  simp only [Bars.against, maker, line] at n
  revert n
  cases m.confirmed <;> cases m.direction <;> cases m.warmth.celsius <;> simp <;> grind

/-! ### The answer -/

/-- Whether a demand is known to be below, or known to be no lower than what a bar takes -/
def Ends.holdsAt (e : Ends) (demand : Rat) : Bool := match e.careful with
  | some c => (demand < c : Bool)
  | none => false
def Ends.failsAt (e : Ends) (demand : Rat) : Bool := match e.upper with
  | some u => (u ≤ demand : Bool)
  | none => false

theorem Ends.holdsAt_iff (e : Ends) (d : Rat) : e.holdsAt d = true ↔ ∃ c, e.careful = some c ∧ d < c := by
  unfold Ends.holdsAt; cases e.careful <;> simp
theorem Ends.failsAt_iff (e : Ends) (d : Rat) : e.failsAt d = true ↔ ∃ u, e.upper = some u ∧ u ≤ d := by
  unfold Ends.failsAt; cases e.upper <;> simp

/-- The verdict for ends that may be missing -/
def decideEnds (r : Range) (e : Ends) (s : Safety) : Verdict :=
  if e.holdsAt (r.high * s.times) then .holds else if e.failsAt (r.low * s.times) then .fails else .notClear

theorem decideEnds_holds (r : Range) (e : Ends) (s : Safety) :
    decideEnds r e s = .holds ↔ ∃ c, e.careful = some c ∧ r.high * s.times < c := by
  rw [← Ends.holdsAt_iff]; unfold decideEnds; grind
theorem decideEnds_fails (r : Range) (e : Ends) (s : Safety) (h : decideEnds r e s = .fails) :
    ∃ u, e.upper = some u ∧ u ≤ r.low * s.times := by
  rw [← Ends.failsAt_iff]; unfold decideEnds at h; grind

/-- A world that these ends allow. An end that is missing allows everything on its side -/
def World.InEnds (w : World) (r : Range) (e : Ends) : Prop :=
  r.low ≤ w.asked ∧ w.asked ≤ r.high ∧ (∀ c, e.careful = some c → c ≤ w.takes) ∧ ∀ u, e.upper = some u → w.takes ≤ u

/-- **With an end missing, the rule still says only what is right in every case that is left** -/
theorem decideEnds_right (r : Range) (e : Ends) (s : Safety) :
    (decideEnds r e s = .holds → ∀ w : World, w.InEnds r e → w.Holds s)
    ∧ (decideEnds r e s = .fails → ∀ w : World, w.InEnds r e → ¬ w.Holds s)
    ∧ (e.careful = none → decideEnds r e s ≠ .holds) ∧ (e.upper = none → decideEnds r e s ≠ .fails) := by
  have hs := Rat.le_of_lt s.pos
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro h w ⟨_, high, hc, _⟩
    obtain ⟨c, e, lt⟩ := (decideEnds_holds r e s).mp h
    have := times_mono high hs; have := hc c e
    simp only [World.Holds]; grind
  · intro h w ⟨low, _, _, hu⟩
    obtain ⟨u, e, le⟩ := decideEnds_fails r e s h
    have := times_mono low hs; have := hu u e
    simp only [World.Holds]; grind
  · intro n h; obtain ⟨c, e, _⟩ := (decideEnds_holds r e s).mp h; simp [n] at e
  · intro n h; obtain ⟨u, e, _⟩ := decideEnds_fails r e s h; simp [n] at e

/-- What the measurements say about one question. Each one that carries it is judged, and a cap that speaks against the part and is
not above the demand takes `Holds` back -/
def answer (evidence : List Measurement) (q : Question) : Verdict :=
  let own := verdictOf ((evidence.filter (·.gaps q = [])).map fun m => decideEnds q.range m.ends q.safety)
  if own = .holds ∧ ¬ evidence.all (fun m => !m.against q || q.range.high * q.safety.times < m.values.cap) then .notClear else own

/-- **Missing evidence never becomes `Holds`.** Behind it there is a measurement that is known to fit in every respect and has a
careful end, and the whole range times the safety lies below that of every one that fits, and below the cap of every one that speaks
against the part -/
theorem answer_holds (evidence : List Measurement) (q : Question) (h : answer evidence q = .holds) :
    (∃ m ∈ evidence, m.Carries q)
    ∧ (∀ m ∈ evidence, m.gaps q = [] → ∃ c, m.ends.careful = some c ∧ q.range.high * q.safety.times < c)
    ∧ ∀ m ∈ evidence, m.against q = true → q.range.high * q.safety.times < m.values.cap := by
  simp only [answer] at h
  split at h
  · cases h
  · next n =>
    have caps : evidence.all (fun m => !m.against q || q.range.high * q.safety.times < m.values.cap) = true := by
      apply Classical.byContradiction; intro no; exact n ⟨h, no⟩
    rw [verdictOf_holds] at h
    obtain ⟨some, all⟩ := h
    refine ⟨?_, ?_, ?_⟩
    · have : evidence.filter (·.gaps q = []) ≠ [] := by intro e; simp [e] at some
      obtain ⟨m, hm⟩ := List.exists_mem_of_ne_nil _ this
      simp only [List.mem_filter, decide_eq_true_eq] at hm
      exact ⟨m, hm.1, m.carries_of_no_gap q hm.2⟩
    · intro m hm hg
      exact (decideEnds_holds _ _ _).mp (all _ (List.mem_map.mpr ⟨m, by simp [hm, hg], rfl⟩))
    · intro m hm ha
      have := List.all_eq_true.mp caps m hm
      simp [ha] at this; exact this

theorem no_evidence (q : Question) : answer [] q = .notSupported := rfl

/-- **Evidence that is added never makes an answer hold that did not**, unless it is the first that carries it -/
theorem evidence_only_adds_care (evidence : List Measurement) (m : Measurement) (q : Question)
    (h : answer (m :: evidence) q = .holds) (other : ∃ n ∈ evidence, n.gaps q = []) : answer evidence q = .holds := by
  obtain ⟨_, fit, caps⟩ := answer_holds _ _ h
  have own : verdictOf ((evidence.filter (·.gaps q = [])).map fun m => decideEnds q.range m.ends q.safety) = .holds := by
    rw [verdictOf_holds]
    obtain ⟨n, hn, gn⟩ := other
    refine ⟨?_, ?_⟩
    · intro e
      have : n ∈ evidence.filter (·.gaps q = []) := by simp [hn, gn]
      rw [List.map_eq_nil_iff] at e; simp [e] at this
    · intro v hv
      rw [List.mem_map] at hv
      obtain ⟨k, hk, rfl⟩ := hv
      simp only [List.mem_filter, decide_eq_true_eq] at hk
      exact (decideEnds_holds _ _ _).mpr (fit k (List.mem_cons_of_mem _ hk.1) hk.2)
  have all : evidence.all (fun m => !m.against q || q.range.high * q.safety.times < m.values.cap) = true := by
    rw [List.all_eq_true]; intro k hk
    cases a : k.against q
    · simp
    · simpa using caps k (List.mem_cons_of_mem _ hk) a
  simp [answer, own, all]

end Strength
